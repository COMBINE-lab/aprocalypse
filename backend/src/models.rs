use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Repository {
    pub id: String,
    pub owner: String,
    pub name: String,
    pub full_name: String,
    pub description: String,
    pub source: String, // "github" | "demo"
    pub default_branch: String,
    pub local_path: Option<String>,
    pub contributing_md: String,
    pub rules_config_yaml: String,
    #[serde(default)]
    pub rules_lock_json: String,
    pub synced_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrFileDiff {
    pub path: String,
    pub status: String, // "added" | "modified" | "removed" | "renamed"
    pub additions: i64,
    pub deletions: i64,
    pub patch: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrComment {
    pub id: String,
    pub author: String,
    #[serde(default)]
    pub author_association: String,
    pub body: String,
    pub created_at: String,
    #[serde(default)]
    pub html_url: String,
    #[serde(default)]
    pub is_review_comment: bool,
    #[serde(default)]
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StaticFlag {
    pub code: String,
    pub title: String,
    pub severity: String, // "blocker" | "warn" | "info"
    pub category: String, // "tolerance_weakening" | "coordinate_hazard" | "silent_default" | "claim_mismatch" | "ai_disclosure" | "scope_sprawl" | "parser_panic"
    pub file: Option<String>,
    pub line: Option<i64>,
    pub evidence: String,
    pub rule_hint: Option<String>,
    #[serde(default = "default_analysis_source")]
    pub analysis_source: String, // "ast:rust" | "ast:python" | "ast:c" | "ast:cpp" | "ast:r" | "heuristic"
}

fn default_analysis_source() -> String {
    "heuristic".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProvenanceSignal {
    pub code: String,
    pub label: String,
    pub level: String, // "positive" | "neutral" | "caution"
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProvenancePrSample {
    pub repo_full_name: String,
    pub number: i64,
    pub title: String,
    pub state: String, // "open" | "merged" | "closed"
    pub merged: bool,
    pub created_at: String,
    #[serde(default)]
    pub closed_at: Option<String>,
    #[serde(default)]
    pub comments: i64,
    pub html_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AuthorProvenance {
    #[serde(default)]
    pub login: String,
    #[serde(default)]
    pub association: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub html_url: Option<String>,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub bio: Option<String>,
    #[serde(default)]
    pub company: Option<String>,
    #[serde(default)]
    pub blog: Option<String>,
    #[serde(default)]
    pub public_repos: Option<i64>,
    #[serde(default)]
    pub followers: Option<i64>,
    #[serde(default)]
    pub target_repo: Option<String>,
    #[serde(default)]
    pub repo_merged_prs: i64,
    #[serde(default)]
    pub repo_closed_unmerged_prs: i64,
    #[serde(default)]
    pub org_merged_prs: i64,
    #[serde(default)]
    pub account_age_days: Option<i64>,
    #[serde(default)]
    pub participated_in_linked_issue: bool,
    #[serde(default)]
    pub recent_cross_repo_prs_7d: Option<i64>,
    #[serde(default)]
    pub recent_prs_30d: Option<i64>,
    #[serde(default)]
    pub recent_prs_90d: Option<i64>,
    #[serde(default)]
    pub distinct_repos_7d: Option<i64>,
    #[serde(default)]
    pub distinct_repos_30d: Option<i64>,
    #[serde(default)]
    pub distinct_repos_90d: Option<i64>,
    #[serde(default)]
    pub merged_prs_90d: i64,
    #[serde(default)]
    pub open_prs_90d: i64,
    #[serde(default)]
    pub closed_unmerged_prs_90d: i64,
    #[serde(default)]
    pub cross_repo_merge_rate: Option<f64>,
    #[serde(default)]
    pub median_close_hours_unmerged: Option<f64>,
    #[serde(default)]
    pub burst_prs_24h: Option<i64>,
    #[serde(default)]
    pub discussion_engagement_rate: Option<f64>,
    #[serde(default)]
    pub recent_prs: Vec<ProvenancePrSample>,
    #[serde(default)]
    pub fetched_at: Option<String>,
    #[serde(default)]
    pub signals: Vec<ProvenanceSignal>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PullRequest {
    pub id: String,
    pub repo_id: String,
    pub number: i64,
    pub title: String,
    pub body: String,
    pub author: String,
    pub author_association: String,
    pub author_merged_prs: i64,
    #[serde(default)]
    pub author_provenance: AuthorProvenance,
    pub state: String, // "open" | "merged" | "closed"
    pub is_draft: bool,
    pub head_sha: String,
    pub head_ref: String,
    pub base_branch: String,
    pub ci_status: String, // "passing" | "failing" | "pending" | "unknown"
    pub additions: i64,
    pub deletions: i64,
    pub changed_files_count: i64,
    pub files: Vec<PrFileDiff>,
    pub linked_issues: Vec<i64>,
    pub labels: Vec<String>,
    pub commits_count: i64,
    pub comments_count: i64,
    #[serde(default)]
    pub comments: Vec<PrComment>,
    pub html_url: String,
    pub static_flags: Vec<StaticFlag>,
    #[serde(default)]
    pub github_check_status: Option<String>, // "success" | "pending" | "failure"
    #[serde(default)]
    pub github_check_url: Option<String>,
    #[serde(default)]
    pub synced_labels: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TriageCategory {
    FastTrackSafe,
    LikelyGoodNeedsValidation,
    BehavioralAlgorithmicChange,
    LargeFeature,
    DuplicateCompeting,
    PolicyViolation,
}

impl TriageCategory {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::FastTrackSafe => "fast_track_safe",
            Self::LikelyGoodNeedsValidation => "likely_good_needs_validation",
            Self::BehavioralAlgorithmicChange => "behavioral_algorithmic_change",
            Self::LargeFeature => "large_feature",
            Self::DuplicateCompeting => "duplicate_competing",
            Self::PolicyViolation => "policy_violation",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "fast_track_safe" => Self::FastTrackSafe,
            "likely_good_needs_validation" => Self::LikelyGoodNeedsValidation,
            "behavioral_algorithmic_change" => Self::BehavioralAlgorithmicChange,
            "large_feature" => Self::LargeFeature,
            "duplicate_competing" => Self::DuplicateCompeting,
            "policy_violation" => Self::PolicyViolation,
            _ => Self::LikelyGoodNeedsValidation,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleEvaluation {
    pub rule_id: String,
    pub rule_title: String,
    pub severity: String, // "blocker" | "warn" | "info"
    pub status: String,   // "pass" | "warn" | "fail" | "not_applicable"
    pub evidence: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TriageRun {
    pub id: String,
    pub pr_id: String,
    pub head_sha: String,
    pub provider_id: String,
    pub provider_kind: String,
    pub model_or_cli: String,
    pub category: String,
    pub confidence: f64,
    pub risk_score: i64,
    pub summary: String,
    pub key_concerns: Vec<String>,
    pub scientific_flags: Vec<StaticFlag>,
    pub rule_evaluations: Vec<RuleEvaluation>,
    pub suggested_questions: Vec<String>,
    pub suggested_gate_profiles: Vec<String>,
    pub delta_summary: Option<String>,
    #[serde(default)]
    pub used_worktree: bool,
    pub raw_output: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrRelationship {
    pub id: String,
    pub repo_id: String,
    pub source_pr_id: String,
    pub target_pr_id: String,
    pub kind: String, // "same_issue" | "file_collision" | "duplicate_intent" | "supersedes"
    pub score: f64,
    pub shared_files: Vec<String>,
    pub shared_issues: Vec<i64>,
    pub explanation: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollisionCluster {
    pub id: String,
    pub label: String,
    pub primary_reason: String,
    pub pr_ids: Vec<String>,
    pub shared_files: Vec<String>,
    pub shared_issues: Vec<i64>,
    pub recommended_pr_id: Option<String>,
    pub recommendation_reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationProfile {
    pub id: String,
    pub profile_key: String,
    pub name: String,
    pub domain: String,
    pub gate_type: String,
    pub description: String,
    pub default_dataset_name: String,
    pub default_dataset_uri: String,
    pub default_acceptance_criteria: String,
    pub is_builtin: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ValidationMetrics {
    #[serde(default)]
    pub runtime_sec: Option<f64>,
    #[serde(default)]
    pub peak_rss_mb: Option<f64>,
    #[serde(default)]
    pub spearman_rho: Option<f64>,
    #[serde(default)]
    pub f1_score: Option<f64>,
    #[serde(default)]
    pub exit_code: Option<i64>,
    #[serde(default)]
    pub custom: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationGate {
    pub id: String,
    pub pr_id: String,
    pub profile_key: Option<String>,
    pub title: String,
    pub gate_type: String, // "reference_dataset" | "numerical_equivalence" | "benchmark_perf" | "edge_case_suite" | "domain_signoff"
    pub status: String,    // "required" | "in_progress" | "passed" | "waived"
    pub dataset_name: String,
    pub dataset_uri: String,
    pub dataset_checksum: String,
    pub acceptance_criteria: String,
    pub assignee: String,
    pub evidence_note: String,
    pub synced_to_github: bool,
    #[serde(default = "default_runner_none")]
    pub runner_kind: String, // "none" | "local_command" | "github_workflow"
    #[serde(default)]
    pub runner_command: String,
    #[serde(default)]
    pub runner_workflow: String,
    #[serde(default)]
    pub last_run_at: Option<String>,
    #[serde(default)]
    pub last_run_exit_code: Option<i64>,
    #[serde(default)]
    pub last_run_output: String,
    #[serde(default)]
    pub metrics: ValidationMetrics,
    pub created_at: String,
    pub updated_at: String,
}

fn default_runner_none() -> String {
    "none".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplyDraft {
    pub id: String,
    pub pr_id: String,
    pub intent: String,
    pub body_markdown: String,
    pub cited_rule_keys: Vec<String>,
    pub included_gate_ids: Vec<String>,
    pub posted_at: Option<String>,
    pub github_comment_url: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub model: String,
    pub command_override: Option<String>,
    pub base_url: Option<String>,
    pub api_key_env: Option<String>,
    pub role: String,
    pub enabled: bool,
    pub is_default: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CliDetectionStatus {
    pub tool: String,
    pub kind: String,
    pub installed: bool,
    pub path: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GithubAuthStatus {
    pub authenticated: bool,
    pub source: String,
    pub login: Option<String>,
    pub note: String,
}

// ---------- Composable Rule Packs, Lockfiles & Conflict Detection ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleDefinition {
    pub id: String,
    pub title: String,
    pub description: String,
    pub severity: String,
    pub category: String,
    pub check_type: String,
    #[serde(default)]
    pub path_globs: Vec<String>,
    #[serde(default)]
    pub exclude_paths: Vec<String>,
    #[serde(default)]
    pub policy_slot: Option<String>,
    #[serde(default)]
    pub policy_value: Option<String>,
    #[serde(default)]
    pub params: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    pub suggested_gate_profile: Option<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RulePack {
    pub pack_ref: String,
    pub name: String,
    pub version: String,
    pub description: String,
    #[serde(default)]
    pub domain: String,
    #[serde(default)]
    pub default_exclude_paths: Vec<String>,
    #[serde(default)]
    pub rules: Vec<RuleDefinition>,
    #[serde(default)]
    pub is_builtin: bool,
    #[serde(default)]
    pub content_hash: String,
    #[serde(default)]
    pub resolved_commit: Option<String>,
    #[serde(default)]
    pub source_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RuleOverride {
    #[serde(default)]
    pub severity: Option<String>,
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub policy_value: Option<String>,
    #[serde(default)]
    pub path_globs: Option<Vec<String>>,
    #[serde(default)]
    pub params: Option<BTreeMap<String, serde_json::Value>>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RepoRulesConfig {
    #[serde(default = "default_schema_version")]
    pub version: String,
    #[serde(default)]
    pub extends: Vec<String>,
    #[serde(default)]
    pub exclude_paths: Vec<String>,
    #[serde(default)]
    pub overrides: BTreeMap<String, RuleOverride>,
    #[serde(default)]
    pub disable: Vec<String>,
    #[serde(default)]
    pub rules: Vec<RuleDefinition>,
}

fn default_schema_version() -> String {
    "1".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedRule {
    pub rule: RuleDefinition,
    pub source_pack: String,
    pub overridden_by: Option<String>,
    pub effective_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleConflict {
    pub id: String,
    pub layer: String,
    pub severity: String,
    pub title: String,
    pub detail: String,
    pub rule_ids: Vec<String>,
    pub pack_refs: Vec<String>,
    pub policy_slot: Option<String>,
    pub suggested_resolution: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LockedPackEntry {
    pub pack_ref: String,
    pub source_kind: String, // "builtin" | "github" | "url" | "local"
    pub version: String,
    pub resolved_commit: Option<String>,
    pub source_url: Option<String>,
    pub sha256: String,
    pub rule_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RulesLockfile {
    pub schema_version: String,
    pub generated_at: String,
    pub ruleset_hash: String,
    pub packs: Vec<LockedPackEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedRuleset {
    pub config: RepoRulesConfig,
    pub active_packs: Vec<RulePackSummary>,
    pub rules: Vec<ResolvedRule>,
    pub conflicts: Vec<RuleConflict>,
    pub lock_hash: String,
    pub lockfile: RulesLockfile,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RulePackSummary {
    pub pack_ref: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub domain: String,
    pub rule_count: usize,
    pub is_builtin: bool,
    pub content_hash: String,
    #[serde(default)]
    pub resolved_commit: Option<String>,
}

// ---------- Enriched API Response Shapes ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MergeCheck {
    pub key: String,
    pub label: String,
    pub passed: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MergePreflight {
    pub safe_to_merge: bool,
    pub checks: Vec<MergeCheck>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrDashboardItem {
    pub pr: PullRequest,
    #[serde(default)]
    pub repo_full_name: String,
    #[serde(default)]
    pub repo_source: String,
    pub latest_triage: Option<TriageRun>,
    pub needs_retriage: bool,
    pub collision_count: usize,
    pub gates_total: usize,
    pub gates_passed: usize,
    pub gates_required: usize,
    pub merge_preflight: MergePreflight,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrDetailResponse {
    pub pr: PullRequest,
    pub latest_triage: Option<TriageRun>,
    pub triage_history: Vec<TriageRun>,
    pub needs_retriage: bool,
    pub relationships: Vec<PrRelationship>,
    pub related_prs: Vec<PullRequest>,
    pub validation_gates: Vec<ValidationGate>,
    pub reply_drafts: Vec<ReplyDraft>,
    pub merge_preflight: MergePreflight,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TriageProgressEvent {
    pub job_id: String,
    pub pr_id: String,
    pub pr_number: i64,
    pub stage: String,
    pub message: String,
    pub progress_pct: u8,
}
