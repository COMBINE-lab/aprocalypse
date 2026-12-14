use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{
        IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
    routing::{delete, get, post, put},
};
use futures::stream::Stream;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::SqlitePool;
use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::sync::Arc;
use tokio::sync::broadcast;
use tokio_stream::{StreamExt, wrappers::BroadcastStream};

use crate::collisions;
use crate::db;
use crate::demo_seed;
use crate::github;
use crate::models::{
    MergeCheck, MergePreflight, PrComment, PrDashboardItem, PrDetailResponse, PrRelationship,
    ProviderConfig, PullRequest, ReplyDraft, RulePack, TriageProgressEvent, TriageRun,
    ValidationGate, ValidationMetrics, ValidationProfile,
};
use crate::providers::{self, TriageContext};
use crate::rule_packs;
use crate::scanner;
use crate::validation_runner;

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub progress_tx: broadcast::Sender<TriageProgressEvent>,
}

#[derive(Debug)]
pub struct ApiError(pub StatusCode, pub String);

impl ApiError {
    pub fn bad_request(msg: impl Into<String>) -> Self {
        Self(StatusCode::BAD_REQUEST, msg.into())
    }
    pub fn not_found(msg: impl Into<String>) -> Self {
        Self(StatusCode::NOT_FOUND, msg.into())
    }
    pub fn internal(err: impl std::fmt::Display) -> Self {
        Self(StatusCode::INTERNAL_SERVER_ERROR, err.to_string())
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(err: anyhow::Error) -> Self {
        Self(StatusCode::INTERNAL_SERVER_ERROR, err.to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

type ApiResult<T> = Result<Json<T>, ApiError>;

pub fn api_router(state: Arc<AppState>) -> Router {
    Router::new()
        // Health & system
        .route("/api/health", get(health))
        .route("/api/system/clis", get(detect_clis))
        .route("/api/system/github-auth", get(github_auth_status))
        .route("/api/system/github-token", post(save_github_token))
        .route("/api/provenance/{login}", get(lookup_provenance))
        // SSE progress
        .route("/api/events/triage", get(triage_events_sse))
        // Repositories
        .route("/api/repos", get(list_repos))
        .route("/api/repos/sync", post(sync_repo))
        .route("/api/repos/demo/reset", post(reset_demo))
        .route("/api/repos/{repo_id}/local-path", put(set_repo_local_path))
        // PRs & triage
        .route("/api/prs/all", get(list_all_prs))
        .route("/api/repos/{repo_id}/prs", get(list_repo_prs))
        .route("/api/repos/{repo_id}/triage-batch", post(triage_batch))
        .route("/api/prs/{pr_id}", get(get_pr_detail))
        .route(
            "/api/prs/{pr_id}/refresh-comments",
            post(refresh_pr_comments),
        )
        .route("/api/prs/{pr_id}/triage", post(triage_single_pr))
        .route("/api/prs/{pr_id}/merge", post(merge_pr))
        .route("/api/prs/{pr_id}/close", post(close_pr))
        .route(
            "/api/prs/{pr_id}/sync-github-status",
            post(sync_pr_github_status),
        )
        // Collisions
        .route("/api/repos/{repo_id}/collisions", get(get_collisions))
        .route(
            "/api/repos/{repo_id}/collisions/recompute",
            post(recompute_collisions),
        )
        // Composable rule packs, remote resolution, lockfiles & conflict detection
        .route("/api/rule-packs", get(list_rule_packs))
        .route("/api/rule-packs/import", post(import_rule_pack))
        .route("/api/repos/{repo_id}/rules", get(get_repo_rules))
        .route("/api/repos/{repo_id}/rules", put(update_repo_rules))
        .route(
            "/api/repos/{repo_id}/rules/sync-remote",
            post(sync_remote_rule_packs),
        )
        .route(
            "/api/repos/{repo_id}/rules/lockfile",
            get(get_repo_rules_lockfile),
        )
        .route("/api/repos/{repo_id}/rules/lint", post(lint_repo_rules))
        // Validation profiles, gates & automated runner hooks
        .route("/api/validation-profiles", get(list_validation_profiles))
        .route("/api/validation-profiles", post(create_validation_profile))
        .route("/api/prs/{pr_id}/gates", post(create_gate))
        .route("/api/gates/{gate_id}", put(update_gate))
        .route("/api/gates/{gate_id}", delete(delete_gate))
        .route("/api/gates/{gate_id}/run", post(run_gate_hook))
        .route("/api/prs/{pr_id}/gates/markdown", get(render_gates_markdown))
        // Reply drafts
        .route("/api/prs/{pr_id}/drafts/generate", post(generate_draft))
        .route("/api/drafts/{draft_id}", put(update_draft))
        .route("/api/drafts/{draft_id}/post", post(post_draft))
        // Providers
        .route("/api/providers", get(list_providers))
        .route("/api/providers", post(upsert_provider))
        .route("/api/providers/{id}", delete(delete_provider))
        .route("/api/providers/{id}/test", post(test_provider_route))
        .with_state(state)
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok", "service": "aPRocalypse", "version": "0.1.0" }))
}

async fn detect_clis() -> ApiResult<serde_json::Value> {
    let clis = providers::cli_runner::detect_local_clis().await;
    Ok(Json(json!({ "clis": clis })))
}

async fn github_auth_status(State(state): State<Arc<AppState>>) -> ApiResult<serde_json::Value> {
    let status = github::check_github_auth(&state.pool).await;
    Ok(Json(json!(status)))
}

#[derive(Deserialize)]
struct SaveTokenReq {
    token: String,
}

async fn save_github_token(
    State(state): State<Arc<AppState>>,
    Json(req): Json<SaveTokenReq>,
) -> ApiResult<serde_json::Value> {
    db::set_setting(&state.pool, "github_token", req.token.trim()).await?;
    let status = github::check_github_auth(&state.pool).await;
    Ok(Json(json!(status)))
}

async fn triage_events_sse(
    State(state): State<Arc<AppState>>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = state.progress_tx.subscribe();
    let stream = BroadcastStream::new(rx).filter_map(|msg| match msg {
        Ok(ev) => serde_json::to_string(&ev)
            .ok()
            .map(|data| Ok(Event::default().event("triage_progress").data(data))),
        Err(_) => None,
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

#[derive(Deserialize, Default)]
struct LookupProvenanceQuery {
    repo: Option<String>,
    #[serde(default)]
    refresh: bool,
}

async fn lookup_provenance(
    State(state): State<Arc<AppState>>,
    Path(login): Path<String>,
    Query(q): Query<LookupProvenanceQuery>,
) -> ApiResult<serde_json::Value> {
    let cleaned = login.trim().trim_start_matches('@');
    if cleaned.is_empty() {
        return Err(ApiError::bad_request("GitHub username is required."));
    }

    // If querying a demo sandbox repo/author without forced refresh, return cached demo provenance
    if !q.refresh {
        let is_demo_repo = q
            .repo
            .as_deref()
            .is_some_and(|r| r.eq_ignore_ascii_case("bioflow-rs/kmerkit"));
        if is_demo_repo
            && let Ok(demo_prs) = db::list_pull_requests(&state.pool, demo_seed::DEMO_REPO_ID, true).await
            && let Some(pr) = demo_prs
                .into_iter()
                .find(|p| p.author.eq_ignore_ascii_case(cleaned))
        {
            return Ok(Json(json!({ "provenance": pr.author_provenance })));
        }
    }

    let target_pair: Option<(String, String)> = q.repo.as_deref().and_then(|r| {
        let trimmed = r
            .trim()
            .trim_start_matches("https://github.com/")
            .trim_start_matches("http://github.com/")
            .trim_matches('/');
        trimmed
            .split_once('/')
            .map(|(o, n)| (o.to_string(), n.to_string()))
    });
    let target_ref = target_pair
        .as_ref()
        .map(|(o, n)| (o.as_str(), n.as_str()));

    let prov = github::lookup_contributor_provenance(&state.pool, cleaned, target_ref)
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    Ok(Json(json!({ "provenance": prov })))
}

async fn list_repos(State(state): State<Arc<AppState>>) -> ApiResult<serde_json::Value> {
    let repos = db::list_repositories(&state.pool).await?;
    Ok(Json(json!({ "repositories": repos })))
}

#[derive(Deserialize)]
struct SyncRepoReq {
    owner: String,
    name: String,
    #[serde(default = "default_max_prs")]
    max_prs: usize,
    local_path: Option<String>,
}
fn default_max_prs() -> usize {
    30
}

async fn sync_repo(
    State(state): State<Arc<AppState>>,
    Json(req): Json<SyncRepoReq>,
) -> ApiResult<serde_json::Value> {
    let owner = req.owner.trim();
    let name = req.name.trim();
    if owner.is_empty() || name.is_empty() {
        return Err(ApiError::bad_request("Both `owner` and `name` are required."));
    }
    let lp = req
        .local_path
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let (repo, synced_count) =
        github::sync_github_repository(&state.pool, owner, name, req.max_prs, lp)
            .await
            .map_err(|e| ApiError::bad_request(e.to_string()))?;
    Ok(Json(json!({
        "repository": repo,
        "synced_prs": synced_count
    })))
}

#[derive(Deserialize)]
struct SetLocalPathReq {
    local_path: Option<String>,
}

async fn set_repo_local_path(
    State(state): State<Arc<AppState>>,
    Path(repo_id): Path<String>,
    Json(req): Json<SetLocalPathReq>,
) -> ApiResult<serde_json::Value> {
    let cleaned = req
        .local_path
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    db::update_repo_local_path(&state.pool, &repo_id, cleaned.as_deref()).await?;
    let repo = db::get_repository(&state.pool, &repo_id)
        .await?
        .ok_or_else(|| ApiError::not_found("Repository not found"))?;
    Ok(Json(json!({ "repository": repo })))
}

async fn reset_demo(State(state): State<Arc<AppState>>) -> ApiResult<serde_json::Value> {
    sqlx::query("DELETE FROM repositories WHERE id = ?")
        .bind(demo_seed::DEMO_REPO_ID)
        .execute(&state.pool)
        .await
        .map_err(ApiError::internal)?;
    demo_seed::seed_bioinformatics_demo(&state.pool).await?;
    Ok(Json(json!({ "status": "reset", "repo_id": demo_seed::DEMO_REPO_ID })))
}

fn compute_merge_preflight(
    pr: &PullRequest,
    latest_triage: Option<&TriageRun>,
    rels: &[PrRelationship],
    gates: &[ValidationGate],
) -> MergePreflight {
    let ci_ok = pr.ci_status == "passing";
    let not_draft = !pr.is_draft && pr.state == "open";

    let static_blockers = pr
        .static_flags
        .iter()
        .filter(|f| f.severity == "blocker")
        .count();

    let rule_blockers = latest_triage
        .map(|t| {
            t.rule_evaluations
                .iter()
                .filter(|e| e.severity == "blocker" && e.status == "fail")
                .count()
        })
        .unwrap_or(0);

    let open_gates = gates
        .iter()
        .filter(|g| g.status != "passed" && g.status != "waived")
        .count();

    let competing_collisions = rels
        .iter()
        .filter(|r| r.kind == "same_issue" || r.kind == "duplicate_intent" || r.kind == "file_collision")
        .count();

    let triage_fresh = latest_triage
        .map(|t| t.head_sha == pr.head_sha)
        .unwrap_or(false);

    let low_risk = latest_triage
        .map(|t| t.category == "fast_track_safe" || t.risk_score <= 25)
        .unwrap_or(false);

    let checks = vec![
        MergeCheck {
            key: "ci".into(),
            label: "CI Checks Passing".into(),
            passed: ci_ok,
            detail: format!("CI status is `{}`.", pr.ci_status),
        },
        MergeCheck {
            key: "rule_blockers".into(),
            label: "Zero Blocking Scientific/Policy Violations".into(),
            passed: static_blockers == 0 && rule_blockers == 0,
            detail: format!("{static_blockers} static blocker(s), {rule_blockers} failed blocker rule(s)."),
        },
        MergeCheck {
            key: "validation_gates".into(),
            label: "All Validation Gates Satisfied".into(),
            passed: open_gates == 0,
            detail: if open_gates == 0 {
                "No open validation gates.".into()
            } else {
                format!("{open_gates} validation gate(s) still required.")
            },
        },
        MergeCheck {
            key: "collisions".into(),
            label: "Zero File Collisions or Competing PRs".into(),
            passed: competing_collisions == 0,
            detail: if competing_collisions == 0 {
                "No overlapping open PRs.".into()
            } else {
                format!("Overlaps with {competing_collisions} other open PR(s).")
            },
        },
        MergeCheck {
            key: "triage_fresh".into(),
            label: "Fresh Agent Triage & Low Risk".into(),
            passed: triage_fresh && low_risk && not_draft,
            detail: match latest_triage {
                Some(t) if t.head_sha != pr.head_sha => "New commits pushed since last triage (needs delta re-triage).".into(),
                Some(t) => format!("Category `{}` (risk {}/100).", t.category, t.risk_score),
                None => "Not yet triaged.".into(),
            },
        },
    ];

    let safe_to_merge = checks.iter().all(|c| c.passed);
    MergePreflight {
        safe_to_merge,
        checks,
    }
}

#[derive(Deserialize)]
struct ListPrsQuery {
    #[serde(default)]
    include_closed: bool,
}

async fn build_dashboard_items(
    pool: &SqlitePool,
    prs: Vec<PullRequest>,
    repo_lookup: &HashMap<String, (String, String)>,
    rels_by_repo: &HashMap<String, Vec<PrRelationship>>,
) -> Result<Vec<PrDashboardItem>, ApiError> {
    let mut items = Vec::with_capacity(prs.len());
    for pr in prs {
        let latest = db::latest_triage_for_pr(pool, &pr.id).await?;
        let pr_rels: Vec<PrRelationship> = rels_by_repo
            .get(&pr.repo_id)
            .map(|rels| {
                rels.iter()
                    .filter(|r| r.source_pr_id == pr.id || r.target_pr_id == pr.id)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let gates = db::list_validation_gates_for_pr(pool, &pr.id).await?;
        let gates_passed = gates
            .iter()
            .filter(|g| g.status == "passed" || g.status == "waived")
            .count();
        let gates_required = gates.len() - gates_passed;
        let needs_retriage = latest
            .as_ref()
            .map(|t| t.head_sha != pr.head_sha)
            .unwrap_or(false);
        let preflight = compute_merge_preflight(&pr, latest.as_ref(), &pr_rels, &gates);
        let (repo_full_name, repo_source) = repo_lookup
            .get(&pr.repo_id)
            .cloned()
            .unwrap_or_default();

        items.push(PrDashboardItem {
            pr,
            repo_full_name,
            repo_source,
            latest_triage: latest,
            needs_retriage,
            collision_count: pr_rels.len(),
            gates_total: gates.len(),
            gates_passed,
            gates_required,
            merge_preflight: preflight,
        });
    }
    Ok(items)
}

async fn list_repo_prs(
    State(state): State<Arc<AppState>>,
    Path(repo_id): Path<String>,
    Query(q): Query<ListPrsQuery>,
) -> ApiResult<serde_json::Value> {
    let repo = db::get_repository(&state.pool, &repo_id)
        .await?
        .ok_or_else(|| ApiError::not_found("Repository not found"))?;
    let prs = db::list_pull_requests(&state.pool, &repo_id, q.include_closed).await?;
    let rels = db::list_relationships(&state.pool, &repo_id).await?;
    let mut repo_lookup = HashMap::new();
    repo_lookup.insert(repo.id.clone(), (repo.full_name, repo.source));
    let mut rels_by_repo = HashMap::new();
    rels_by_repo.insert(repo.id, rels);
    let items = build_dashboard_items(&state.pool, prs, &repo_lookup, &rels_by_repo).await?;
    Ok(Json(json!({ "items": items })))
}

async fn list_all_prs(
    State(state): State<Arc<AppState>>,
    Query(q): Query<ListPrsQuery>,
) -> ApiResult<serde_json::Value> {
    let repos = db::list_repositories(&state.pool).await?;
    let mut repo_lookup = HashMap::new();
    let mut rels_by_repo = HashMap::new();
    for r in repos {
        let rels = db::list_relationships(&state.pool, &r.id).await?;
        rels_by_repo.insert(r.id.clone(), rels);
        repo_lookup.insert(r.id, (r.full_name, r.source));
    }
    let prs = db::list_all_pull_requests(&state.pool, q.include_closed).await?;
    let items = build_dashboard_items(&state.pool, prs, &repo_lookup, &rels_by_repo).await?;
    Ok(Json(json!({ "items": items })))
}

async fn refresh_pr_comments(
    State(state): State<Arc<AppState>>,
    Path(pr_id): Path<String>,
) -> ApiResult<serde_json::Value> {
    let pr = db::get_pull_request(&state.pool, &pr_id)
        .await?
        .ok_or_else(|| ApiError::not_found("PR not found"))?;
    let repo = db::get_repository(&state.pool, &pr.repo_id)
        .await?
        .ok_or_else(|| ApiError::not_found("Repository not found"))?;
    let comments = github::refresh_comments_for_pr(&state.pool, &repo, &pr)
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    Ok(Json(json!({ "comments": comments })))
}

async fn get_pr_detail(
    State(state): State<Arc<AppState>>,
    Path(pr_id): Path<String>,
) -> ApiResult<PrDetailResponse> {
    let pr = db::get_pull_request(&state.pool, &pr_id)
        .await?
        .ok_or_else(|| ApiError::not_found("Pull request not found"))?;
    let triage_history = db::list_triage_runs_for_pr(&state.pool, &pr_id).await?;
    let latest_triage = triage_history.first().cloned();
    let needs_retriage = latest_triage
        .as_ref()
        .map(|t| t.head_sha != pr.head_sha)
        .unwrap_or(false);
    let relationships = db::list_relationships_for_pr(&state.pool, &pr_id).await?;

    let mut related_ids: HashSet<String> = HashSet::new();
    for r in &relationships {
        if r.source_pr_id != pr_id {
            related_ids.insert(r.source_pr_id.clone());
        }
        if r.target_pr_id != pr_id {
            related_ids.insert(r.target_pr_id.clone());
        }
    }
    let mut related_prs = Vec::new();
    for rid in related_ids {
        if let Some(rp) = db::get_pull_request(&state.pool, &rid).await? {
            related_prs.push(rp);
        }
    }
    related_prs.sort_by_key(|p| p.number);

    let validation_gates = db::list_validation_gates_for_pr(&state.pool, &pr_id).await?;
    let reply_drafts = db::list_reply_drafts_for_pr(&state.pool, &pr_id).await?;
    let merge_preflight =
        compute_merge_preflight(&pr, latest_triage.as_ref(), &relationships, &validation_gates);

    Ok(Json(PrDetailResponse {
        pr,
        latest_triage,
        triage_history,
        needs_retriage,
        relationships,
        related_prs,
        validation_gates,
        reply_drafts,
        merge_preflight,
    }))
}

async fn load_custom_packs(pool: &SqlitePool) -> Result<Vec<RulePack>, ApiError> {
    let rows = db::list_custom_rule_packs(pool).await?;
    let mut packs = Vec::new();
    for stored in rows {
        if let Ok(mut p) = serde_yaml::from_str::<RulePack>(&stored.yaml_content) {
            p.pack_ref = stored.pack_ref;
            p.content_hash = stored.content_hash;
            p.resolved_commit = stored.resolved_commit;
            p.source_url = stored.source_url;
            p.is_builtin = false;
            packs.push(p);
        }
    }
    Ok(packs)
}

async fn select_provider(
    pool: &SqlitePool,
    provider_id: Option<&str>,
) -> Result<ProviderConfig, ApiError> {
    if let Some(pid) = provider_id
        && let Some(p) = db::get_provider(pool, pid).await?
    {
        return Ok(p);
    }
    let all = db::list_providers(pool).await?;
    all.into_iter()
        .find(|p| p.is_default && p.enabled)
        .ok_or_else(|| ApiError::bad_request("No enabled default AI provider configured."))
}

async fn execute_triage_for_pr(
    state: &AppState,
    pr_id: &str,
    provider: &ProviderConfig,
    job_id: &str,
) -> Result<TriageRun, ApiError> {
    let mut pr = db::get_pull_request(&state.pool, pr_id)
        .await?
        .ok_or_else(|| ApiError::not_found("PR not found"))?;
    let repo = db::get_repository(&state.pool, &pr.repo_id)
        .await?
        .ok_or_else(|| ApiError::not_found("Repository not found"))?;

    let _ = state.progress_tx.send(TriageProgressEvent {
        job_id: job_id.into(),
        pr_id: pr.id.clone(),
        pr_number: pr.number,
        stage: "scanning".into(),
        message: format!("Scanning PR #{} diffs for scientific & bioinformatics signals...", pr.number),
        progress_pct: 25,
    });

    // Re-run deterministic scanner
    pr.static_flags = scanner::scan_pr(&pr);
    db::update_pr_static_flags(&state.pool, &pr.id, &pr.static_flags).await?;

    let custom_packs = load_custom_packs(&state.pool).await?;
    let resolved_rules = rule_packs::resolve_ruleset(&repo.rules_config_yaml, &custom_packs)
        .map_err(|e| ApiError::bad_request(e.to_string()))?;

    let relationships = db::list_relationships_for_pr(&state.pool, &pr.id).await?;
    let existing_gates = db::list_validation_gates_for_pr(&state.pool, &pr.id).await?;
    let previous_triage = db::latest_triage_for_pr(&state.pool, &pr.id).await?;

    let _ = state.progress_tx.send(TriageProgressEvent {
        job_id: job_id.into(),
        pr_id: pr.id.clone(),
        pr_number: pr.number,
        stage: "running_ai".into(),
        message: format!("Running {} on PR #{}...", provider.name, pr.number),
        progress_pct: 60,
    });

    let ctx = TriageContext {
        repo,
        pr: pr.clone(),
        resolved_rules,
        relationships,
        existing_gates,
        previous_triage,
    };

    let run = match providers::run_triage(provider, &ctx).await {
        Ok(r) => r,
        Err(err) => {
            let _ = state.progress_tx.send(TriageProgressEvent {
                job_id: job_id.into(),
                pr_id: pr.id.clone(),
                pr_number: pr.number,
                stage: "failed".into(),
                message: format!("Triage failed on PR #{}: {err}", pr.number),
                progress_pct: 100,
            });
            return Err(ApiError::bad_request(err.to_string()));
        }
    };

    db::insert_triage_run(&state.pool, &run).await?;

    let _ = state.progress_tx.send(TriageProgressEvent {
        job_id: job_id.into(),
        pr_id: pr.id.clone(),
        pr_number: pr.number,
        stage: "completed".into(),
        message: format!("PR #{} triaged → {} (risk {}/100)", pr.number, run.category, run.risk_score),
        progress_pct: 100,
    });

    Ok(run)
}

#[derive(Deserialize, Default)]
struct TriageReq {
    provider_id: Option<String>,
}

async fn triage_single_pr(
    State(state): State<Arc<AppState>>,
    Path(pr_id): Path<String>,
    body: Option<Json<TriageReq>>,
) -> ApiResult<TriageRun> {
    let req = body.map(|b| b.0).unwrap_or_default();
    let provider = select_provider(&state.pool, req.provider_id.as_deref()).await?;
    let job_id = uuid::Uuid::new_v4().to_string();
    let run = execute_triage_for_pr(&state, &pr_id, &provider, &job_id).await?;
    Ok(Json(run))
}

#[derive(Deserialize)]
struct BatchTriageReq {
    pr_ids: Vec<String>,
    provider_id: Option<String>,
}

async fn triage_batch(
    State(state): State<Arc<AppState>>,
    Path(repo_id): Path<String>,
    Json(req): Json<BatchTriageReq>,
) -> ApiResult<serde_json::Value> {
    let provider = select_provider(&state.pool, req.provider_id.as_deref()).await?;
    let pr_ids = if req.pr_ids.is_empty() {
        db::list_pull_requests(&state.pool, &repo_id, false)
            .await?
            .into_iter()
            .map(|p| p.id)
            .collect()
    } else {
        req.pr_ids
    };

    let job_id = uuid::Uuid::new_v4().to_string();
    let mut completed = 0usize;
    let mut errors: Vec<String> = Vec::new();
    for pid in &pr_ids {
        match execute_triage_for_pr(&state, pid, &provider, &job_id).await {
            Ok(_) => completed += 1,
            Err(e) => errors.push(format!("{pid}: {}", e.1)),
        }
    }

    Ok(Json(json!({
        "job_id": job_id,
        "requested": pr_ids.len(),
        "completed": completed,
        "errors": errors
    })))
}

#[derive(Deserialize)]
struct MergePrReq {
    #[serde(default = "default_squash")]
    merge_method: String,
    #[serde(default)]
    force: bool,
}
fn default_squash() -> String {
    "squash".into()
}

async fn merge_pr(
    State(state): State<Arc<AppState>>,
    Path(pr_id): Path<String>,
    Json(req): Json<MergePrReq>,
) -> ApiResult<serde_json::Value> {
    let pr = db::get_pull_request(&state.pool, &pr_id)
        .await?
        .ok_or_else(|| ApiError::not_found("PR not found"))?;
    let repo = db::get_repository(&state.pool, &pr.repo_id)
        .await?
        .ok_or_else(|| ApiError::not_found("Repo not found"))?;
    let latest = db::latest_triage_for_pr(&state.pool, &pr.id).await?;
    let rels = db::list_relationships_for_pr(&state.pool, &pr.id).await?;
    let gates = db::list_validation_gates_for_pr(&state.pool, &pr.id).await?;

    let preflight = compute_merge_preflight(&pr, latest.as_ref(), &rels, &gates);
    if !preflight.safe_to_merge && !req.force {
        return Err(ApiError::bad_request(
            "Pre-merge safety guardrails did not all pass. Resolve open checks or explicitly override with force=true.",
        ));
    }

    let message = github::merge_github_pr(&state.pool, &repo, &pr, &req.merge_method)
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?;

    // Recompute collisions after merge removes PR from open queue
    let open_prs = db::list_pull_requests(&state.pool, &repo.id, false).await?;
    let new_rels = collisions::compute_relationships(&repo.id, &open_prs);
    db::replace_relationships(&state.pool, &repo.id, &new_rels).await?;

    Ok(Json(json!({ "status": "merged", "message": message })))
}

#[derive(Deserialize, Default)]
struct ClosePrReq {
    comment: Option<String>,
}

async fn close_pr(
    State(state): State<Arc<AppState>>,
    Path(pr_id): Path<String>,
    body: Option<Json<ClosePrReq>>,
) -> ApiResult<serde_json::Value> {
    let pr = db::get_pull_request(&state.pool, &pr_id)
        .await?
        .ok_or_else(|| ApiError::not_found("PR not found"))?;
    let repo = db::get_repository(&state.pool, &pr.repo_id)
        .await?
        .ok_or_else(|| ApiError::not_found("Repo not found"))?;

    if let Some(comment) = body.and_then(|b| b.0.comment).filter(|c| !c.trim().is_empty()) {
        let _ = github::post_pr_comment(&state.pool, &repo, &pr, &comment).await?;
    }

    let message = github::close_github_pr(&state.pool, &repo, &pr)
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?;

    let open_prs = db::list_pull_requests(&state.pool, &repo.id, false).await?;
    let new_rels = collisions::compute_relationships(&repo.id, &open_prs);
    db::replace_relationships(&state.pool, &repo.id, &new_rels).await?;

    Ok(Json(json!({ "status": "closed", "message": message })))
}

#[derive(Deserialize)]
struct SyncPrGithubStatusReq {
    #[serde(default = "default_true")]
    sync_status: bool,
    #[serde(default = "default_true")]
    sync_labels: bool,
}

async fn sync_pr_github_status(
    State(state): State<Arc<AppState>>,
    Path(pr_id): Path<String>,
    body: Option<Json<SyncPrGithubStatusReq>>,
) -> ApiResult<serde_json::Value> {
    let req = body
        .map(|b| b.0)
        .unwrap_or(SyncPrGithubStatusReq {
            sync_status: true,
            sync_labels: true,
        });
    let pr = db::get_pull_request(&state.pool, &pr_id)
        .await?
        .ok_or_else(|| ApiError::not_found("PR not found"))?;
    let repo = db::get_repository(&state.pool, &pr.repo_id)
        .await?
        .ok_or_else(|| ApiError::not_found("Repo not found"))?;
    let latest = db::latest_triage_for_pr(&state.pool, &pr.id).await?;
    let gates = db::list_validation_gates_for_pr(&state.pool, &pr.id).await?;
    let rels = db::list_relationships_for_pr(&state.pool, &pr.id).await?;

    let (check_status, check_url, synced_labels) = github::sync_pr_status_and_labels(
        &state.pool,
        &repo,
        &pr,
        latest.as_ref(),
        &gates,
        rels.len(),
        req.sync_status,
        req.sync_labels,
    )
    .await
    .map_err(|e| ApiError::bad_request(e.to_string()))?;

    Ok(Json(json!({
        "check_status": check_status,
        "check_url": check_url,
        "synced_labels": synced_labels,
        "simulated": repo.source == "demo"
    })))
}

async fn get_collisions(
    State(state): State<Arc<AppState>>,
    Path(repo_id): Path<String>,
) -> ApiResult<serde_json::Value> {
    let prs = db::list_pull_requests(&state.pool, &repo_id, false).await?;
    let rels = db::list_relationships(&state.pool, &repo_id).await?;
    let mut latest_map = HashMap::new();
    for pr in &prs {
        if let Some(t) = db::latest_triage_for_pr(&state.pool, &pr.id).await? {
            latest_map.insert(pr.id.clone(), t);
        }
    }
    let clusters = collisions::build_clusters(&prs, &rels, &latest_map);
    Ok(Json(json!({
        "relationships": rels,
        "clusters": clusters,
        "prs": prs,
        "triages": latest_map
    })))
}

async fn recompute_collisions(
    State(state): State<Arc<AppState>>,
    Path(repo_id): Path<String>,
) -> ApiResult<serde_json::Value> {
    let prs = db::list_pull_requests(&state.pool, &repo_id, false).await?;
    let rels = collisions::compute_relationships(&repo_id, &prs);
    db::replace_relationships(&state.pool, &repo_id, &rels).await?;
    get_collisions(State(state), Path(repo_id)).await
}

async fn list_rule_packs(State(state): State<Arc<AppState>>) -> ApiResult<serde_json::Value> {
    let mut packs = rule_packs::builtin_packs();
    packs.extend(load_custom_packs(&state.pool).await?);
    Ok(Json(json!({ "packs": packs })))
}

#[derive(Deserialize)]
struct ImportPackReq {
    yaml_content: String,
    #[serde(default = "default_local")]
    source_kind: String,
}
fn default_local() -> String {
    "local".into()
}

async fn import_rule_pack(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ImportPackReq>,
) -> ApiResult<RulePack> {
    let mut pack: RulePack = serde_yaml::from_str(&req.yaml_content)
        .map_err(|e| ApiError::bad_request(format!("Invalid rule pack YAML: {e}")))?;
    if pack.pack_ref.trim().is_empty() {
        return Err(ApiError::bad_request("Rule pack must declare `pack_ref`."));
    }
    let hash = rule_packs::hash_yaml(&req.yaml_content);
    pack.content_hash = hash.clone();
    pack.is_builtin = false;
    db::upsert_custom_rule_pack(
        &state.pool,
        &pack.pack_ref,
        &pack.name,
        &pack.description,
        &pack.version,
        &req.source_kind,
        &hash,
        &req.yaml_content,
        pack.resolved_commit.as_deref(),
        pack.source_url.as_deref(),
    )
    .await?;
    Ok(Json(pack))
}

async fn get_repo_rules(
    State(state): State<Arc<AppState>>,
    Path(repo_id): Path<String>,
) -> ApiResult<serde_json::Value> {
    let repo = db::get_repository(&state.pool, &repo_id)
        .await?
        .ok_or_else(|| ApiError::not_found("Repository not found"))?;
    let custom_packs = load_custom_packs(&state.pool).await?;
    let resolved = rule_packs::resolve_ruleset(&repo.rules_config_yaml, &custom_packs)
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    let lockfile_json = serde_json::to_string_pretty(&resolved.lockfile).unwrap_or_default();
    Ok(Json(json!({
        "resolved": resolved,
        "yaml": repo.rules_config_yaml,
        "lockfile_json": lockfile_json,
        "contributing_md": repo.contributing_md
    })))
}

#[derive(Deserialize)]
struct UpdateRulesReq {
    yaml: String,
}

async fn update_repo_rules(
    State(state): State<Arc<AppState>>,
    Path(repo_id): Path<String>,
    Json(req): Json<UpdateRulesReq>,
) -> ApiResult<serde_json::Value> {
    let repo = db::get_repository(&state.pool, &repo_id)
        .await?
        .ok_or_else(|| ApiError::not_found("Repository not found"))?;
    let custom_packs = load_custom_packs(&state.pool).await?;
    let resolved = rule_packs::resolve_ruleset(&req.yaml, &custom_packs)
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    let lockfile_json = serde_json::to_string_pretty(&resolved.lockfile).unwrap_or_default();
    db::update_repo_rules_yaml(&state.pool, &repo.id, &req.yaml, &lockfile_json).await?;
    Ok(Json(json!({
        "resolved": resolved,
        "yaml": req.yaml,
        "lockfile_json": lockfile_json,
        "contributing_md": repo.contributing_md
    })))
}

#[derive(Deserialize, Default)]
struct SyncRemotePacksReq {
    pack_ref: Option<String>,
}

async fn sync_remote_rule_packs(
    State(state): State<Arc<AppState>>,
    Path(repo_id): Path<String>,
    body: Option<Json<SyncRemotePacksReq>>,
) -> ApiResult<serde_json::Value> {
    let repo = db::get_repository(&state.pool, &repo_id)
        .await?
        .ok_or_else(|| ApiError::not_found("Repository not found"))?;
    let req = body.map(|b| b.0).unwrap_or_default();

    let mut refs_to_sync: Vec<String> = Vec::new();
    if let Some(pr) = req.pack_ref.filter(|s| !s.trim().is_empty()) {
        refs_to_sync.push(pr.trim().to_string());
    } else if let Ok(cfg) = rule_packs::parse_repo_rules_config(&repo.rules_config_yaml) {
        for ext in cfg.extends {
            if rule_packs::parse_remote_pack_ref(&ext).is_some() {
                refs_to_sync.push(ext);
            }
        }
    }

    let mut synced_packs = Vec::new();
    let mut errors = Vec::new();
    for r in refs_to_sync {
        match github::resolve_remote_pack(&state.pool, &r).await {
            Ok(p) => synced_packs.push(p),
            Err(e) => errors.push(format!("{r}: {e}")),
        }
    }

    let custom_packs = load_custom_packs(&state.pool).await?;
    let resolved = rule_packs::resolve_ruleset(&repo.rules_config_yaml, &custom_packs)
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    let lockfile_json = serde_json::to_string_pretty(&resolved.lockfile).unwrap_or_default();
    db::update_repo_rules_yaml(&state.pool, &repo.id, &repo.rules_config_yaml, &lockfile_json)
        .await?;

    Ok(Json(json!({
        "synced_packs": synced_packs,
        "errors": errors,
        "resolved": resolved,
        "lockfile_json": lockfile_json
    })))
}

async fn get_repo_rules_lockfile(
    State(state): State<Arc<AppState>>,
    Path(repo_id): Path<String>,
) -> ApiResult<serde_json::Value> {
    let repo = db::get_repository(&state.pool, &repo_id)
        .await?
        .ok_or_else(|| ApiError::not_found("Repository not found"))?;
    let custom_packs = load_custom_packs(&state.pool).await?;
    let resolved = rule_packs::resolve_ruleset(&repo.rules_config_yaml, &custom_packs)
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    let lockfile_json = serde_json::to_string_pretty(&resolved.lockfile).unwrap_or_default();
    Ok(Json(json!({
        "lockfile": resolved.lockfile,
        "lockfile_json": lockfile_json
    })))
}

async fn lint_repo_rules(
    State(state): State<Arc<AppState>>,
    Path(repo_id): Path<String>,
    body: Option<Json<TriageReq>>,
) -> ApiResult<serde_json::Value> {
    let repo = db::get_repository(&state.pool, &repo_id)
        .await?
        .ok_or_else(|| ApiError::not_found("Repository not found"))?;
    let custom_packs = load_custom_packs(&state.pool).await?;
    let resolved = rule_packs::resolve_ruleset(&repo.rules_config_yaml, &custom_packs)
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    let req = body.map(|b| b.0).unwrap_or_default();
    let provider = select_provider(&state.pool, req.provider_id.as_deref()).await?;
    let semantic_conflicts = providers::semantic_lint_rules(&provider, &resolved)
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    Ok(Json(json!({
        "provider": provider.name,
        "semantic_conflicts": semantic_conflicts
    })))
}

async fn list_validation_profiles(
    State(state): State<Arc<AppState>>,
) -> ApiResult<serde_json::Value> {
    let profiles = db::list_validation_profiles(&state.pool).await?;
    Ok(Json(json!({ "profiles": profiles })))
}

#[derive(Deserialize)]
struct CreateProfileReq {
    profile_key: String,
    name: String,
    #[serde(default = "default_sci")]
    domain: String,
    gate_type: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    default_dataset_name: String,
    #[serde(default)]
    default_dataset_uri: String,
    #[serde(default)]
    default_acceptance_criteria: String,
}
fn default_sci() -> String {
    "scientific".into()
}

async fn create_validation_profile(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateProfileReq>,
) -> ApiResult<ValidationProfile> {
    let profile = ValidationProfile {
        id: format!("vp-{}", uuid::Uuid::new_v4()),
        profile_key: req.profile_key.trim().to_string(),
        name: req.name.trim().to_string(),
        domain: req.domain,
        gate_type: req.gate_type,
        description: req.description,
        default_dataset_name: req.default_dataset_name,
        default_dataset_uri: req.default_dataset_uri,
        default_acceptance_criteria: req.default_acceptance_criteria,
        is_builtin: false,
        created_at: chrono::Utc::now().to_rfc3339(),
    };
    db::upsert_validation_profile(&state.pool, &profile).await?;
    Ok(Json(profile))
}

#[derive(Deserialize)]
struct CreateGateReq {
    profile_key: Option<String>,
    title: Option<String>,
    gate_type: Option<String>,
    dataset_name: Option<String>,
    dataset_uri: Option<String>,
    dataset_checksum: Option<String>,
    acceptance_criteria: Option<String>,
    assignee: Option<String>,
    runner_kind: Option<String>,
    runner_command: Option<String>,
    runner_workflow: Option<String>,
}

async fn create_gate(
    State(state): State<Arc<AppState>>,
    Path(pr_id): Path<String>,
    Json(req): Json<CreateGateReq>,
) -> ApiResult<ValidationGate> {
    let _ = db::get_pull_request(&state.pool, &pr_id)
        .await?
        .ok_or_else(|| ApiError::not_found("PR not found"))?;
    let profiles = db::list_validation_profiles(&state.pool).await?;
    let preset = req
        .profile_key
        .as_deref()
        .and_then(|k| profiles.into_iter().find(|p| p.profile_key == k));

    let now = chrono::Utc::now().to_rfc3339();
    let gate = ValidationGate {
        id: format!("gate-{}", uuid::Uuid::new_v4()),
        pr_id,
        profile_key: req.profile_key,
        title: req
            .title
            .filter(|s| !s.trim().is_empty())
            .or_else(|| preset.as_ref().map(|p| p.name.clone()))
            .unwrap_or_else(|| "Custom Validation Gate".into()),
        gate_type: req
            .gate_type
            .or_else(|| preset.as_ref().map(|p| p.gate_type.clone()))
            .unwrap_or_else(|| "reference_dataset".into()),
        status: "required".into(),
        dataset_name: req
            .dataset_name
            .or_else(|| preset.as_ref().map(|p| p.default_dataset_name.clone()))
            .unwrap_or_default(),
        dataset_uri: req
            .dataset_uri
            .or_else(|| preset.as_ref().map(|p| p.default_dataset_uri.clone()))
            .unwrap_or_default(),
        dataset_checksum: req.dataset_checksum.unwrap_or_default(),
        acceptance_criteria: req
            .acceptance_criteria
            .or_else(|| preset.as_ref().map(|p| p.default_acceptance_criteria.clone()))
            .unwrap_or_default(),
        assignee: req.assignee.unwrap_or_default(),
        evidence_note: String::new(),
        synced_to_github: false,
        runner_kind: req.runner_kind.unwrap_or_else(|| "none".into()),
        runner_command: req.runner_command.unwrap_or_default(),
        runner_workflow: req.runner_workflow.unwrap_or_default(),
        last_run_at: None,
        last_run_exit_code: None,
        last_run_output: String::new(),
        metrics: ValidationMetrics::default(),
        created_at: now.clone(),
        updated_at: now,
    };
    db::upsert_validation_gate(&state.pool, &gate).await?;
    Ok(Json(gate))
}

#[derive(Deserialize)]
struct UpdateGateReq {
    title: Option<String>,
    status: Option<String>,
    dataset_name: Option<String>,
    dataset_uri: Option<String>,
    dataset_checksum: Option<String>,
    acceptance_criteria: Option<String>,
    assignee: Option<String>,
    evidence_note: Option<String>,
    runner_kind: Option<String>,
    runner_command: Option<String>,
    runner_workflow: Option<String>,
}

async fn update_gate(
    State(state): State<Arc<AppState>>,
    Path(gate_id): Path<String>,
    Json(req): Json<UpdateGateReq>,
) -> ApiResult<ValidationGate> {
    let mut gate = db::get_validation_gate(&state.pool, &gate_id)
        .await?
        .ok_or_else(|| ApiError::not_found("Validation gate not found"))?;

    if let Some(v) = req.title {
        gate.title = v;
    }
    if let Some(v) = req.status {
        gate.status = v;
    }
    if let Some(v) = req.dataset_name {
        gate.dataset_name = v;
    }
    if let Some(v) = req.dataset_uri {
        gate.dataset_uri = v;
    }
    if let Some(v) = req.dataset_checksum {
        gate.dataset_checksum = v;
    }
    if let Some(v) = req.acceptance_criteria {
        gate.acceptance_criteria = v;
    }
    if let Some(v) = req.assignee {
        gate.assignee = v;
    }
    if let Some(v) = req.evidence_note {
        gate.evidence_note = v;
    }
    if let Some(v) = req.runner_kind {
        gate.runner_kind = v;
    }
    if let Some(v) = req.runner_command {
        gate.runner_command = v;
    }
    if let Some(v) = req.runner_workflow {
        gate.runner_workflow = v;
    }
    gate.updated_at = chrono::Utc::now().to_rfc3339();
    db::upsert_validation_gate(&state.pool, &gate).await?;
    Ok(Json(gate))
}

async fn run_gate_hook(
    State(state): State<Arc<AppState>>,
    Path(gate_id): Path<String>,
) -> ApiResult<ValidationGate> {
    let mut gate = db::get_validation_gate(&state.pool, &gate_id)
        .await?
        .ok_or_else(|| ApiError::not_found("Validation gate not found"))?;
    let pr = db::get_pull_request(&state.pool, &gate.pr_id)
        .await?
        .ok_or_else(|| ApiError::not_found("PR not found"))?;
    let repo = db::get_repository(&state.pool, &pr.repo_id)
        .await?
        .ok_or_else(|| ApiError::not_found("Repository not found"))?;

    validation_runner::run_validation_hook(&state.pool, &repo, &pr, &mut gate)
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?;

    Ok(Json(gate))
}

async fn delete_gate(
    State(state): State<Arc<AppState>>,
    Path(gate_id): Path<String>,
) -> ApiResult<serde_json::Value> {
    db::delete_validation_gate(&state.pool, &gate_id).await?;
    Ok(Json(json!({ "deleted": gate_id })))
}

async fn render_gates_markdown(
    State(state): State<Arc<AppState>>,
    Path(pr_id): Path<String>,
) -> ApiResult<serde_json::Value> {
    let pr = db::get_pull_request(&state.pool, &pr_id)
        .await?
        .ok_or_else(|| ApiError::not_found("PR not found"))?;
    let gates = db::list_validation_gates_for_pr(&state.pool, &pr_id).await?;

    let mut md = format!(
        "### Validation Contract for PR #{} (`{}`)\n\n",
        pr.number,
        &pr.head_sha[..pr.head_sha.len().min(7)]
    );
    for g in &gates {
        let box_mark = if g.status == "passed" || g.status == "waived" {
            "x"
        } else {
            " "
        };
        md.push_str(&format!(
            "- [{}] **{}** (`{}` — _{}_)\n",
            box_mark, g.title, g.gate_type, g.status
        ));
        if !g.dataset_name.is_empty() || !g.dataset_uri.is_empty() {
            md.push_str(&format!(
                "  - Dataset: {} {}\n",
                g.dataset_name,
                if g.dataset_uri.is_empty() {
                    String::new()
                } else {
                    format!("`{}`", g.dataset_uri)
                }
            ));
        }
        if !g.acceptance_criteria.is_empty() {
            md.push_str(&format!("  - Criteria: {}\n", g.acceptance_criteria));
        }
        if !g.evidence_note.is_empty() {
            md.push_str(&format!("  - Evidence: {}\n", g.evidence_note));
        }
    }

    #[derive(Serialize)]
    struct GateSpecYaml<'a> {
        pr: i64,
        head_sha: &'a str,
        gates: &'a [ValidationGate],
    }
    let yaml_block = serde_yaml::to_string(&GateSpecYaml {
        pr: pr.number,
        head_sha: &pr.head_sha,
        gates: &gates,
    })
    .unwrap_or_default();

    md.push_str("\n<details>\n<summary>Machine-readable validation spec (for contributor agents)</summary>\n\n```yaml\n");
    md.push_str(&yaml_block);
    md.push_str("```\n</details>\n");

    Ok(Json(json!({ "markdown": md })))
}

#[derive(Deserialize)]
struct GenerateDraftReq {
    intent: String,
    provider_id: Option<String>,
    #[serde(default = "default_true")]
    include_questions: bool,
}
fn default_true() -> bool {
    true
}

async fn generate_draft(
    State(state): State<Arc<AppState>>,
    Path(pr_id): Path<String>,
    Json(req): Json<GenerateDraftReq>,
) -> ApiResult<ReplyDraft> {
    let pr = db::get_pull_request(&state.pool, &pr_id)
        .await?
        .ok_or_else(|| ApiError::not_found("PR not found"))?;
    let latest = db::latest_triage_for_pr(&state.pool, &pr_id).await?;
    let gates = db::list_validation_gates_for_pr(&state.pool, &pr_id).await?;
    let rels = db::list_relationships_for_pr(&state.pool, &pr_id).await?;
    let provider = select_provider(&state.pool, req.provider_id.as_deref()).await?;

    let (body_markdown, cited_rule_keys, included_gate_ids) = providers::generate_reply_draft(
        &provider,
        &pr,
        &req.intent,
        latest.as_ref(),
        &gates,
        &rels,
        req.include_questions,
    )
    .await
    .map_err(|e| ApiError::bad_request(e.to_string()))?;

    let now = chrono::Utc::now().to_rfc3339();
    let draft = ReplyDraft {
        id: format!("draft-{}", uuid::Uuid::new_v4()),
        pr_id,
        intent: req.intent,
        body_markdown,
        cited_rule_keys,
        included_gate_ids,
        posted_at: None,
        github_comment_url: None,
        created_at: now.clone(),
        updated_at: now,
    };
    db::upsert_reply_draft(&state.pool, &draft).await?;
    Ok(Json(draft))
}

#[derive(Deserialize)]
struct UpdateDraftReq {
    body_markdown: String,
}

async fn update_draft(
    State(state): State<Arc<AppState>>,
    Path(draft_id): Path<String>,
    Json(req): Json<UpdateDraftReq>,
) -> ApiResult<ReplyDraft> {
    let row = sqlx::query("SELECT pr_id FROM reply_drafts WHERE id = ?")
        .bind(&draft_id)
        .fetch_optional(&state.pool)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Draft not found"))?;
    let pr_id: String = sqlx::Row::get(&row, "pr_id");
    let mut draft = db::list_reply_drafts_for_pr(&state.pool, &pr_id)
        .await?
        .into_iter()
        .find(|d| d.id == draft_id)
        .ok_or_else(|| ApiError::not_found("Draft not found"))?;
    draft.body_markdown = req.body_markdown;
    draft.updated_at = chrono::Utc::now().to_rfc3339();
    db::upsert_reply_draft(&state.pool, &draft).await?;
    Ok(Json(draft))
}

async fn post_draft(
    State(state): State<Arc<AppState>>,
    Path(draft_id): Path<String>,
) -> ApiResult<ReplyDraft> {
    let row = sqlx::query("SELECT pr_id FROM reply_drafts WHERE id = ?")
        .bind(&draft_id)
        .fetch_optional(&state.pool)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Draft not found"))?;
    let pr_id: String = sqlx::Row::get(&row, "pr_id");
    let mut draft = db::list_reply_drafts_for_pr(&state.pool, &pr_id)
        .await?
        .into_iter()
        .find(|d| d.id == draft_id)
        .ok_or_else(|| ApiError::not_found("Draft not found"))?;
    let pr = db::get_pull_request(&state.pool, &pr_id)
        .await?
        .ok_or_else(|| ApiError::not_found("PR not found"))?;
    let repo = db::get_repository(&state.pool, &pr.repo_id)
        .await?
        .ok_or_else(|| ApiError::not_found("Repo not found"))?;

    let comment_url = github::post_pr_comment(&state.pool, &repo, &pr, &draft.body_markdown)
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?;

    let now = chrono::Utc::now().to_rfc3339();
    draft.posted_at = Some(now.clone());
    draft.github_comment_url = Some(comment_url.clone());
    draft.updated_at = now.clone();
    db::upsert_reply_draft(&state.pool, &draft).await?;

    // Append newly posted maintainer comment to the local PR conversation timeline
    let mut updated_comments = pr.comments.clone();
    updated_comments.push(PrComment {
        id: format!("posted-{}", draft.id),
        author: "maintainer".into(),
        author_association: "OWNER".into(),
        body: draft.body_markdown.clone(),
        created_at: now,
        html_url: comment_url,
        is_review_comment: false,
        path: None,
    });
    db::update_pr_comments(&state.pool, &pr.id, &updated_comments).await?;

    Ok(Json(draft))
}

async fn list_providers(State(state): State<Arc<AppState>>) -> ApiResult<serde_json::Value> {
    let providers = db::list_providers(&state.pool).await?;
    Ok(Json(json!({ "providers": providers })))
}

#[derive(Deserialize)]
struct UpsertProviderReq {
    id: Option<String>,
    name: String,
    kind: String,
    #[serde(default)]
    model: String,
    command_override: Option<String>,
    base_url: Option<String>,
    api_key_env: Option<String>,
    #[serde(default = "default_both")]
    role: String,
    #[serde(default = "default_true")]
    enabled: bool,
    #[serde(default)]
    is_default: bool,
}
fn default_both() -> String {
    "both".into()
}

async fn upsert_provider(
    State(state): State<Arc<AppState>>,
    Json(req): Json<UpsertProviderReq>,
) -> ApiResult<ProviderConfig> {
    let now = chrono::Utc::now().to_rfc3339();
    let id = req
        .id
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("prov-{}", uuid::Uuid::new_v4()));
    let existing = db::get_provider(&state.pool, &id).await?;
    let cfg = ProviderConfig {
        id,
        name: req.name,
        kind: req.kind,
        model: req.model,
        command_override: req.command_override,
        base_url: req.base_url,
        api_key_env: req.api_key_env,
        role: req.role,
        enabled: req.enabled,
        is_default: req.is_default,
        created_at: existing.map(|e| e.created_at).unwrap_or_else(|| now.clone()),
        updated_at: now,
    };
    db::upsert_provider(&state.pool, &cfg).await?;
    Ok(Json(cfg))
}

async fn delete_provider(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult<serde_json::Value> {
    db::delete_provider(&state.pool, &id).await?;
    Ok(Json(json!({ "deleted": id })))
}

async fn test_provider_route(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult<serde_json::Value> {
    let provider = db::get_provider(&state.pool, &id)
        .await?
        .ok_or_else(|| ApiError::not_found("Provider not found"))?;
    match providers::test_provider(&provider).await {
        Ok(msg) => Ok(Json(json!({ "ok": true, "message": msg }))),
        Err(err) => Ok(Json(json!({ "ok": false, "message": err.to_string() }))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn end_to_end_demo_seed_triage_collisions_and_rules() {
        let tmp = std::env::temp_dir().join(format!(
            "aprocalypse_test_{}.db",
            uuid::Uuid::new_v4()
        ));
        let pool = db::init_db(tmp.to_str().unwrap()).await.expect("db init");
        demo_seed::seed_defaults_if_empty(&pool)
            .await
            .expect("seed demo");

        let repos = db::list_repositories(&pool).await.unwrap();
        assert_eq!(repos.len(), 1);
        assert_eq!(repos[0].full_name, "bioflow-rs/kmerkit");

        let prs = db::list_pull_requests(&pool, &repos[0].id, false)
            .await
            .unwrap();
        assert!(prs.len() >= 14);

        // Verify PR #205 has tolerance weakening blocker
        let pr205 = prs.iter().find(|p| p.number == 205).unwrap();
        assert!(
            pr205
                .static_flags
                .iter()
                .any(|f| f.code == "TOLERANCE_RELAXED")
        );

        // Verify PR #203/#209/#210 collision cluster on issue #142
        let rels = db::list_relationships(&pool, &repos[0].id).await.unwrap();
        assert!(rels.iter().any(|r| r.kind == "same_issue" && r.shared_issues.contains(&142)));

        // Verify PR #211 needs delta re-triage initially
        let pr211 = prs.iter().find(|p| p.number == 211).unwrap();
        let t211 = db::latest_triage_for_pr(&pool, &pr211.id)
            .await
            .unwrap()
            .unwrap();
        assert_ne!(t211.head_sha, pr211.head_sha);

        // Run delta re-triage and confirm delta_summary populated
        let (tx, _) = broadcast::channel(16);
        let state = AppState {
            pool: pool.clone(),
            progress_tx: tx,
        };
        let prov = db::get_provider(&pool, "prov-demo-heuristic")
            .await
            .unwrap()
            .unwrap();
        let new_run = execute_triage_for_pr(&state, &pr211.id, &prov, "job-1")
            .await
            .expect("delta triage");
        assert_eq!(new_run.head_sha, pr211.head_sha);
        assert!(new_run.delta_summary.is_some());

        let _ = std::fs::remove_file(tmp);
    }

    #[tokio::test]
    async fn http_router_exercises_rules_conflicts_gates_drafts_and_safe_merge() {
        use axum::body::{Body, to_bytes};
        use axum::http::Request;
        use tower::ServiceExt;

        let tmp = std::env::temp_dir().join(format!(
            "aprocalypse_http_{}.db",
            uuid::Uuid::new_v4()
        ));
        let pool = db::init_db(tmp.to_str().unwrap()).await.unwrap();
        demo_seed::seed_defaults_if_empty(&pool).await.unwrap();
        let (tx, _) = broadcast::channel(16);
        let app = api_router(Arc::new(AppState {
            pool: pool.clone(),
            progress_tx: tx,
        }));

        // 1. List PRs
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/repos/demo-bioflow-kmerkit/prs")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body: serde_json::Value =
            serde_json::from_slice(&to_bytes(res.into_body(), 2_000_000).await.unwrap()).unwrap();
        assert_eq!(body["items"].as_array().unwrap().len(), 15);

        // 2. Compose conflicting packs -> verify policy_slot conflicts surfaced via HTTP
        let conflict_yaml = "version: \"1\"\nextends:\n  - builtin:core-scientific\n  - builtin:strict-ai-intake\n";
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri("/api/repos/demo-bioflow-kmerkit/rules")
                    .header("content-type", "application/json")
                    .body(Body::from(json!({ "yaml": conflict_yaml }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let rules_body: serde_json::Value =
            serde_json::from_slice(&to_bytes(res.into_body(), 1_000_000).await.unwrap()).unwrap();
        assert_eq!(rules_body["resolved"]["conflicts"].as_array().unwrap().len(), 2);

        // 3. Export contributor validation contract Markdown + YAML
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/prs/demo-pr-204/gates/markdown")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let md_body: serde_json::Value =
            serde_json::from_slice(&to_bytes(res.into_body(), 1_000_000).await.unwrap()).unwrap();
        assert!(md_body["markdown"].as_str().unwrap().contains("zenodo.10492811"));

        // 4. Generate rule-cited reply draft for tolerance-weakening PR #205
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/prs/demo-pr-205/drafts/generate")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({ "intent": "request_changes", "include_questions": true }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let draft_body: serde_json::Value =
            serde_json::from_slice(&to_bytes(res.into_body(), 1_000_000).await.unwrap()).unwrap();
        assert!(
            draft_body["body_markdown"]
                .as_str()
                .unwrap()
                .contains("sci/tolerance-integrity")
        );

        // 5. Guardrailed safe merge on Fast-Track PR #201 succeeds; blocked on PR #205
        let res_ok = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/prs/demo-pr-201/merge")
                    .header("content-type", "application/json")
                    .body(Body::from(json!({ "merge_method": "squash" }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_ok.status(), StatusCode::OK);

        let res_blocked = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/prs/demo-pr-205/merge")
                    .header("content-type", "application/json")
                    .body(Body::from(json!({ "merge_method": "squash" }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_blocked.status(), StatusCode::BAD_REQUEST);

        // 6. Execute automated validation runner hook on PR #204 benchmark gate
        let res_hook = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/gates/gate-demo-204-2/run")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_hook.status(), StatusCode::OK);
        let gate_body: serde_json::Value =
            serde_json::from_slice(&to_bytes(res_hook.into_body(), 1_000_000).await.unwrap())
                .unwrap();
        assert_eq!(gate_body["status"], "passed");
        assert!(gate_body["metrics"]["peak_rss_mb"].as_f64().is_some());

        // 7. Sync GitHub commit status + structured labels (simulated cleanly in demo mode)
        let res_sync = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/prs/demo-pr-204/sync-github-status")
                    .header("content-type", "application/json")
                    .body(Body::from(json!({ "sync_status": true, "sync_labels": true }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_sync.status(), StatusCode::OK);
        let sync_body: serde_json::Value =
            serde_json::from_slice(&to_bytes(res_sync.into_body(), 1_000_000).await.unwrap())
                .unwrap();
        assert_eq!(sync_body["check_status"], "pending");
        assert!(!sync_body["synced_labels"].as_array().unwrap().is_empty());

        // 8. Export deterministic .aprocalypse/rules.lock.json
        let res_lock = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/repos/demo-bioflow-kmerkit/rules/lockfile")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_lock.status(), StatusCode::OK);
        let lock_body: serde_json::Value =
            serde_json::from_slice(&to_bytes(res_lock.into_body(), 1_000_000).await.unwrap())
                .unwrap();
        assert!(lock_body["lockfile"]["packs"].as_array().unwrap().len() >= 2);

        // 9. Multi-repo unified inbox & PR conversation comments
        let res_all = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/prs/all")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_all.status(), StatusCode::OK);
        let all_body: serde_json::Value =
            serde_json::from_slice(&to_bytes(res_all.into_body(), 2_000_000).await.unwrap())
                .unwrap();
        assert_eq!(all_body["items"].as_array().unwrap().len(), 14);
        assert_eq!(all_body["items"][0]["repo_full_name"], "bioflow-rs/kmerkit");

        let res_comments = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/prs/demo-pr-211/refresh-comments")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_comments.status(), StatusCode::OK);
        let c_body: serde_json::Value =
            serde_json::from_slice(&to_bytes(res_comments.into_body(), 1_000_000).await.unwrap())
                .unwrap();
        assert_eq!(c_body["comments"].as_array().unwrap().len(), 2);

        // 10. Newly upserted repository appears immediately in /api/repos (including case-normalized re-upsert)
        let now = chrono::Utc::now().to_rfc3339();
        let new_repo = crate::models::Repository {
            id: "gh-test-salmon".into(),
            owner: "combine-lab".into(),
            name: "salmon".into(),
            full_name: "combine-lab/salmon".into(),
            description: "Fast transcript quantification".into(),
            source: "github".into(),
            default_branch: "develop".into(),
            local_path: None,
            contributing_md: String::new(),
            rules_config_yaml: rule_packs::default_bioinformatics_repo_rules_yaml(),
            rules_lock_json: String::new(),
            synced_at: Some(now.clone()),
            created_at: now.clone(),
        };
        db::upsert_repository(&pool, &new_repo).await.unwrap();
        let updated_repo = crate::models::Repository {
            owner: "COMBINE-lab".into(),
            full_name: "COMBINE-lab/salmon".into(),
            ..new_repo
        };
        db::upsert_repository(&pool, &updated_repo).await.unwrap();

        let res_repos = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/repos")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_repos.status(), StatusCode::OK);
        let repos_body: serde_json::Value =
            serde_json::from_slice(&to_bytes(res_repos.into_body(), 1_000_000).await.unwrap())
                .unwrap();
        let repo_arr = repos_body["repositories"].as_array().unwrap();
        assert_eq!(repo_arr.len(), 2);
        assert!(repo_arr.iter().any(|r| r["id"] == "gh-test-salmon" && r["full_name"] == "COMBINE-lab/salmon"));

        // 11. Contributor provenance lookup endpoint (demo sandbox author)
        let res_prov = app
            .oneshot(
                Request::builder()
                    .uri("/api/provenance/dr_sara_k?repo=bioflow-rs/kmerkit")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res_prov.status(), StatusCode::OK);
        let prov_body: serde_json::Value =
            serde_json::from_slice(&to_bytes(res_prov.into_body(), 1_000_000).await.unwrap())
                .unwrap();
        assert_eq!(prov_body["provenance"]["login"], "dr_sara_k");
        assert!(!prov_body["provenance"]["recent_prs"].as_array().unwrap().is_empty());

        let _ = std::fs::remove_file(tmp);
    }
}
