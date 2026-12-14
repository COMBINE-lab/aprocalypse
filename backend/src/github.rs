use anyhow::{Context, Result, bail};
use regex::Regex;
use reqwest::Client;
use serde_json::{Value, json};
use sqlx::SqlitePool;
use std::sync::OnceLock;
use std::time::Duration;
use tokio::process::Command;

use crate::db;
use crate::models::{
    AuthorProvenance, GithubAuthStatus, PrComment, PrFileDiff, ProvenancePrSample,
    ProvenanceSignal, PullRequest, Repository, RulePack, TriageRun, ValidationGate,
};
use crate::rule_packs::{self, RemotePackRef};
use crate::scanner;

pub async fn resolve_github_token(pool: &SqlitePool) -> Option<(String, String)> {
    if let Ok(Some(pat)) = db::get_setting(pool, "github_token").await
        && !pat.trim().is_empty()
    {
        return Some((pat.trim().to_string(), "saved_pat".into()));
    }
    if let Ok(tok) = std::env::var("GITHUB_TOKEN")
        && !tok.trim().is_empty()
    {
        return Some((tok.trim().to_string(), "env_token".into()));
    }
    if let Ok(Ok(out)) = tokio::time::timeout(
        Duration::from_secs(4),
        Command::new("gh").args(["auth", "token"]).output(),
    )
    .await
        && out.status.success()
    {
        let tok = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !tok.is_empty() {
            return Some((tok, "gh_cli".into()));
        }
    }
    None
}

fn gh_client() -> Result<Client> {
    Ok(Client::builder()
        .user_agent("aPRocalypse/0.2")
        .timeout(Duration::from_secs(30))
        .build()?)
}

pub async fn check_github_auth(pool: &SqlitePool) -> GithubAuthStatus {
    let Some((token, source)) = resolve_github_token(pool).await else {
        return GithubAuthStatus {
            authenticated: false,
            source: "none".into(),
            login: None,
            note: "No GitHub token detected. Run `gh auth login`, set GITHUB_TOKEN, or paste a PAT below.".into(),
        };
    };

    let Ok(client) = gh_client() else {
        return GithubAuthStatus {
            authenticated: false,
            source,
            login: None,
            note: "Failed to initialize HTTP client.".into(),
        };
    };

    match client
        .get("https://api.github.com/user")
        .bearer_auth(&token)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let v: Value = resp.json().await.unwrap_or_default();
            let login = v["login"].as_str().map(|s| s.to_string());
            GithubAuthStatus {
                authenticated: true,
                source: source.clone(),
                login: login.clone(),
                note: format!(
                    "Authenticated via {} as @{}.",
                    source,
                    login.as_deref().unwrap_or("unknown")
                ),
            }
        }
        Ok(resp) => GithubAuthStatus {
            authenticated: false,
            source,
            login: None,
            note: format!("GitHub API returned HTTP {} when validating token.", resp.status()),
        },
        Err(e) => GithubAuthStatus {
            authenticated: false,
            source: source.clone(),
            login: None,
            note: format!("Token detected ({source}), but GitHub API unreachable: {e}"),
        },
    }
}

fn parse_repo_from_api_url(url: &str) -> String {
    // e.g. "https://api.github.com/repos/COMBINE-lab/salmon" -> "COMBINE-lab/salmon"
    url.split("/repos/").nth(1).unwrap_or("").trim_matches('/').to_string()
}

fn parse_rfc3339(ts: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    chrono::DateTime::parse_from_rfc3339(ts)
        .ok()
        .map(|dt| dt.with_timezone(&chrono::Utc))
}

/// Computes dispersion, 90d outcome trajectory, burstiness, and median unmerged close time
/// from a list of recent PR samples, then builds non-blocking provenance signals.
pub fn compute_provenance_from_samples(
    mut prov: AuthorProvenance,
    mut samples: Vec<ProvenancePrSample>,
    now: chrono::DateTime<chrono::Utc>,
) -> AuthorProvenance {
    use std::collections::HashSet;

    samples.sort_by(|a, b| b.created_at.cmp(&a.created_at));

    let cutoff_7d = now - chrono::Duration::days(7);
    let cutoff_30d = now - chrono::Duration::days(30);
    let cutoff_90d = now - chrono::Duration::days(90);

    let mut prs_7d = 0i64;
    let mut prs_30d = 0i64;
    let mut prs_90d = 0i64;
    let mut repos_7d: HashSet<String> = HashSet::new();
    let mut repos_30d: HashSet<String> = HashSet::new();
    let mut repos_90d: HashSet<String> = HashSet::new();
    let mut merged_90d = 0i64;
    let mut open_90d = 0i64;
    let mut closed_unmerged_90d = 0i64;
    let mut close_hours_unmerged: Vec<f64> = Vec::new();
    let mut commented_90d = 0i64;
    let mut events_30d: Vec<(chrono::DateTime<chrono::Utc>, String)> = Vec::new();

    for s in &samples {
        let Some(created) = parse_rfc3339(&s.created_at) else {
            continue;
        };
        let repo_key = s.repo_full_name.to_lowercase();
        if created >= cutoff_7d {
            prs_7d += 1;
            if !repo_key.is_empty() {
                repos_7d.insert(repo_key.clone());
            }
        }
        if created >= cutoff_30d {
            prs_30d += 1;
            if !repo_key.is_empty() {
                repos_30d.insert(repo_key.clone());
                events_30d.push((created, repo_key.clone()));
            }
        }
        if created >= cutoff_90d {
            prs_90d += 1;
            if !repo_key.is_empty() {
                repos_90d.insert(repo_key);
            }
            if s.comments > 0 {
                commented_90d += 1;
            }
            if s.merged || s.state == "merged" {
                merged_90d += 1;
            } else if s.state == "closed" {
                closed_unmerged_90d += 1;
                if let Some(closed_dt) = s.closed_at.as_deref().and_then(parse_rfc3339) {
                    let hrs = (closed_dt - created).num_minutes().max(0) as f64 / 60.0;
                    close_hours_unmerged.push(hrs);
                }
            } else {
                open_90d += 1;
            }
        }
    }

    // Rolling 24h burst across distinct repositories over the last 30 days
    events_30d.sort_by_key(|(dt, _)| *dt);
    let mut max_burst_repos = 0usize;
    for i in 0..events_30d.len() {
        let window_end = events_30d[i].0 + chrono::Duration::hours(24);
        let mut distinct: HashSet<&str> = HashSet::new();
        for (dt, r) in &events_30d[i..] {
            if *dt <= window_end {
                distinct.insert(r.as_str());
            } else {
                break;
            }
        }
        if distinct.len() > max_burst_repos {
            max_burst_repos = distinct.len();
        }
    }

    if !samples.is_empty() || prov.recent_cross_repo_prs_7d.is_none() {
        prov.recent_cross_repo_prs_7d = Some(prs_7d);
        prov.recent_prs_30d = Some(prs_30d);
        prov.recent_prs_90d = Some(prs_90d);
        prov.distinct_repos_7d = Some(repos_7d.len() as i64);
        prov.distinct_repos_30d = Some(repos_30d.len() as i64);
        prov.distinct_repos_90d = Some(repos_90d.len() as i64);
        prov.merged_prs_90d = merged_90d;
        prov.open_prs_90d = open_90d;
        prov.closed_unmerged_prs_90d = closed_unmerged_90d;
        if merged_90d + closed_unmerged_90d > 0 {
            prov.cross_repo_merge_rate =
                Some(merged_90d as f64 / (merged_90d + closed_unmerged_90d) as f64);
        }
        if !close_hours_unmerged.is_empty() {
            close_hours_unmerged
                .sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let mid = close_hours_unmerged.len() / 2;
            let med = if close_hours_unmerged.len().is_multiple_of(2) {
                (close_hours_unmerged[mid - 1] + close_hours_unmerged[mid]) / 2.0
            } else {
                close_hours_unmerged[mid]
            };
            prov.median_close_hours_unmerged = Some((med * 10.0).round() / 10.0);
        }
        if max_burst_repos > 0 {
            prov.burst_prs_24h = Some(max_burst_repos as i64);
        }
        if prs_90d > 0 {
            prov.discussion_engagement_rate = Some(commented_90d as f64 / prs_90d as f64);
        }
    }

    prov.recent_prs = samples.into_iter().take(25).collect();
    prov.fetched_at = Some(now.to_rfc3339());
    build_provenance_signals(prov)
}

/// Builds non-blocking, informative contributor provenance signals.
/// Designed to surface observable behavioral patterns transparently without penalizing
/// first-time academic or domain contributors.
pub fn build_provenance_signals(mut prov: AuthorProvenance) -> AuthorProvenance {
    let mut signals = Vec::new();
    let author_prs_url = format!(
        "https://github.com/pulls?q=is%3Apr+author%3A{}",
        prov.login
    );
    let target_repo = prov.target_repo.clone();

    if matches!(
        prov.association.as_str(),
        "MEMBER" | "OWNER" | "COLLABORATOR"
    ) {
        signals.push(ProvenanceSignal {
            code: "CORE_MEMBER".into(),
            label: "Core / Collaborator".into(),
            level: "positive".into(),
            detail: format!(
                "@{} is a repository {}.",
                prov.login,
                prov.association.to_lowercase()
            ),
            url: prov.html_url.clone(),
        });
    } else if prov.repo_merged_prs >= 2 {
        let repo_url = target_repo.as_ref().map(|r| {
            format!("https://github.com/{r}/pulls?q=is%3Apr+is%3Amerged+author%3A{}", prov.login)
        });
        signals.push(ProvenanceSignal {
            code: "RETURNING_CONTRIBUTOR".into(),
            label: format!("{} prior merged PRs", prov.repo_merged_prs),
            level: "positive".into(),
            detail: format!(
                "@{} has {} merged PR(s) in this repository ({} closed unmerged).",
                prov.login, prov.repo_merged_prs, prov.repo_closed_unmerged_prs
            ),
            url: repo_url,
        });
    } else if prov.repo_merged_prs == 1 {
        let repo_url = target_repo.as_ref().map(|r| {
            format!("https://github.com/{r}/pulls?q=is%3Apr+is%3Amerged+author%3A{}", prov.login)
        });
        signals.push(ProvenanceSignal {
            code: "RETURNING_CONTRIBUTOR".into(),
            label: "1 prior merged PR".into(),
            level: "positive".into(),
            detail: format!(
                "@{} has 1 previously merged PR in this repository ({} closed unmerged).",
                prov.login, prov.repo_closed_unmerged_prs
            ),
            url: repo_url,
        });
    } else if target_repo.is_some() || !prov.association.is_empty() {
        signals.push(ProvenanceSignal {
            code: "FIRST_TIME_CONTRIBUTOR".into(),
            label: "First-time contributor".into(),
            level: "neutral".into(),
            detail: "No prior merged PRs in this repo. Treat warmly—many scientific OSS fixes come from domain researchers opening their first PR.".into(),
            url: None,
        });
    }

    if prov.org_merged_prs >= 1
        && prov.repo_merged_prs == 0
        && let Some(ref repo) = target_repo
        && let Some((org, _)) = repo.split_once('/')
    {
        signals.push(ProvenanceSignal {
            code: "ORG_CONTRIBUTOR".into(),
            label: format!("{} merged in {org}", prov.org_merged_prs),
            level: "positive".into(),
            detail: format!(
                "@{} has {} merged PR(s) in other `{org}` repositories.",
                prov.login, prov.org_merged_prs
            ),
            url: Some(format!(
                "https://github.com/pulls?q=org%3A{org}+is%3Apr+is%3Amerged+author%3A{}",
                prov.login
            )),
        });
    }

    if prov.participated_in_linked_issue {
        signals.push(ProvenanceSignal {
            code: "ISSUE_DISCUSSED".into(),
            label: "Discussed linked issue".into(),
            level: "positive".into(),
            detail: "Author engaged in a linked GitHub issue prior to submitting this PR.".into(),
            url: None,
        });
    }

    let resolved_90d = prov.merged_prs_90d + prov.closed_unmerged_prs_90d;
    if let Some(rate) = prov.cross_repo_merge_rate {
        let pct = (rate * 100.0).round() as i64;
        if resolved_90d >= 5 && rate >= 0.60 {
            signals.push(ProvenanceSignal {
                code: "STRONG_TRACK_RECORD".into(),
                label: format!("{pct}% merge rate ({} merged / 90d)", prov.merged_prs_90d),
                level: "positive".into(),
                detail: format!(
                    "Across public repositories in the last 90 days: {} merged, {} closed unmerged ({pct}% merge rate).",
                    prov.merged_prs_90d, prov.closed_unmerged_prs_90d
                ),
                url: Some(author_prs_url.clone()),
            });
        } else if resolved_90d >= 5 && rate < 0.25 {
            signals.push(ProvenanceSignal {
                code: "LOW_CROSS_REPO_MERGE_RATE".into(),
                label: format!("{pct}% merge rate ({}/{} merged)", prov.merged_prs_90d, resolved_90d),
                level: "caution".into(),
                detail: format!(
                    "In the last 90 days across public repos: {} merged vs {} closed unmerged ({pct}%). Consider requesting verification evidence or a brief explanation.",
                    prov.merged_prs_90d, prov.closed_unmerged_prs_90d
                ),
                url: Some(author_prs_url.clone()),
            });
        }
    }

    // Repo dispersion ("spray ratio") vs focused velocity
    let prs_7d = prov.recent_cross_repo_prs_7d.unwrap_or(0);
    let distinct_7d = prov.distinct_repos_7d.unwrap_or(0);
    let distinct_30d = prov.distinct_repos_30d.unwrap_or(0);
    if (prs_7d >= 6 && distinct_7d >= 5) || distinct_30d >= 10 {
        let label = if distinct_7d >= 5 {
            format!("{prs_7d} PRs across {distinct_7d} repos / 7d")
        } else {
            format!("{distinct_30d} distinct repos / 30d")
        };
        signals.push(ProvenanceSignal {
            code: "REPO_SPRAY_PATTERN".into(),
            label,
            level: "caution".into(),
            detail: format!(
                "Broad multi-repository PR dispersion: {prs_7d} PRs across {distinct_7d} distinct repo(s) in 7 days ({distinct_30d} distinct repos in 30 days). Check whether the PR reflects genuine context on this codebase."
            ),
            url: Some(author_prs_url.clone()),
        });
    } else if prs_7d >= 8 {
        if distinct_7d > 0 && distinct_7d <= 2 {
            signals.push(ProvenanceSignal {
                code: "HIGH_VELOCITY_FOCUSED".into(),
                label: format!("{prs_7d} PRs in {distinct_7d} repo(s) / 7d"),
                level: "neutral".into(),
                detail: format!(
                    "High recent PR velocity ({prs_7d} PRs in 7 days) concentrated in {distinct_7d} repository(ies)—looks like focused sprint work rather than cross-repo spraying."
                ),
                url: Some(author_prs_url.clone()),
            });
        } else {
            let rate_str = prov
                .cross_repo_merge_rate
                .map(|r| format!(" ({:.0}% merge rate)", r * 100.0))
                .unwrap_or_default();
            let low_rate = prov.cross_repo_merge_rate.map(|r| r < 0.25).unwrap_or(false);
            signals.push(ProvenanceSignal {
                code: "HIGH_CROSS_REPO_VELOCITY".into(),
                label: format!("{prs_7d} PRs / 7d across repos"),
                level: if low_rate { "caution" } else { "neutral" }.into(),
                detail: format!(
                    "High cross-repository PR volume: {prs_7d} PRs opened in the last 7 days{rate_str}. Consider asking a quick proof-of-understanding question."
                ),
                url: Some(author_prs_url.clone()),
            });
        }
    }

    if let Some(burst) = prov.burst_prs_24h
        && burst >= 5
    {
        signals.push(ProvenanceSignal {
            code: "BURST_SUBMISSIONS".into(),
            label: format!("{burst} repos in 24h"),
            level: "caution".into(),
            detail: format!(
                "Opened PRs across {burst} distinct repositories within a single 24-hour window in the last 30 days."
            ),
            url: Some(author_prs_url.clone()),
        });
    }

    if prov.closed_unmerged_prs_90d >= 4
        && let Some(med_h) = prov.median_close_hours_unmerged
        && med_h <= 6.0
    {
        signals.push(ProvenanceSignal {
            code: "FAST_UNMERGED_CLOSES".into(),
            label: format!("Median {:.1}h to unmerged close", med_h),
            level: "caution".into(),
            detail: format!(
                "{} recent PR(s) were closed without merge with a median lifespan of {:.1} hour(s).",
                prov.closed_unmerged_prs_90d, med_h
            ),
            url: Some(author_prs_url.clone()),
        });
    }

    if prov.repo_closed_unmerged_prs >= 3 && prov.repo_merged_prs == 0 {
        signals.push(ProvenanceSignal {
            code: "REPEATED_UNMERGED_IN_REPO".into(),
            label: format!("{} unmerged in this repo", prov.repo_closed_unmerged_prs),
            level: "caution".into(),
            detail: format!(
                "@{} has {} prior closed-unmerged PR(s) and 0 merged PRs in this repository.",
                prov.login, prov.repo_closed_unmerged_prs
            ),
            url: target_repo.as_ref().map(|r| {
                format!(
                    "https://github.com/{r}/pulls?q=is%3Apr+is%3Aunmerged+is%3Aclosed+author%3A{}",
                    prov.login
                )
            }),
        });
    }

    if let Some(days) = prov.account_age_days
        && days < 30
    {
        signals.push(ProvenanceSignal {
            code: "NEW_GITHUB_ACCOUNT".into(),
            label: format!("Account age {days}d"),
            level: "neutral".into(),
            detail: format!(
                "GitHub account was created {days} day(s) ago. New accounts are common for students and first-time open-source contributors."
            ),
            url: prov.html_url.clone(),
        });
    }

    if let Some(pub_repos) = prov.public_repos
        && pub_repos >= 10
        && signals.iter().all(|s| s.level != "caution")
    {
        signals.push(ProvenanceSignal {
            code: "ACTIVE_MAINTAINER".into(),
            label: format!("{pub_repos} public repos"),
            level: "positive".into(),
            detail: format!("@{} maintains {pub_repos} public GitHub repositories.", prov.login),
            url: prov.html_url.clone(),
        });
    }

    prov.signals = signals;
    prov
}

async fn fetch_user_profile_and_samples(
    client: &Client,
    token: Option<&str>,
    login: &str,
) -> Result<(Option<Value>, Vec<ProvenancePrSample>)> {
    let user_url = format!("https://api.github.com/users/{login}");
    let prs_q = format!(
        "https://api.github.com/search/issues?q=is:pr+author:{login}&sort=created&order=desc&per_page=50"
    );

    let mut u_req = client
        .get(&user_url)
        .header("Accept", "application/vnd.github+json");
    let mut s_req = client
        .get(&prs_q)
        .header("Accept", "application/vnd.github+json");
    if let Some(t) = token {
        u_req = u_req.bearer_auth(t);
        s_req = s_req.bearer_auth(t);
    }

    let (u_res, s_res) = tokio::join!(u_req.send(), s_req.send());

    let user_val = match u_res {
        Ok(resp) if resp.status().is_success() => resp.json::<Value>().await.ok(),
        Ok(resp) if resp.status().as_u16() == 404 => {
            bail!("GitHub user `@{login}` not found (HTTP 404).");
        }
        Ok(resp) if resp.status().as_u16() == 403 || resp.status().as_u16() == 429 => {
            bail!(
                "GitHub API rate limit hit (HTTP {}). Authenticate via `gh auth login` or add a PAT in Providers settings.",
                resp.status()
            );
        }
        _ => None,
    };

    let mut samples = Vec::new();
    if let Ok(resp) = s_res
        && resp.status().is_success()
        && let Ok(v) = resp.json::<Value>().await
        && let Some(items) = v["items"].as_array()
    {
        for it in items {
            let repo_full_name = parse_repo_from_api_url(
                it["repository_url"].as_str().unwrap_or(""),
            );
            let merged = it["pull_request"]["merged_at"].as_str().is_some();
            let raw_state = it["state"].as_str().unwrap_or("open");
            let state = if merged {
                "merged".to_string()
            } else {
                raw_state.to_string()
            };
            samples.push(ProvenancePrSample {
                repo_full_name,
                number: it["number"].as_i64().unwrap_or(0),
                title: it["title"].as_str().unwrap_or("").to_string(),
                state,
                merged,
                created_at: it["created_at"].as_str().unwrap_or("").to_string(),
                closed_at: it["closed_at"].as_str().map(String::from),
                comments: it["comments"].as_i64().unwrap_or(0),
                html_url: it["html_url"].as_str().unwrap_or("").to_string(),
            });
        }
    }

    Ok((user_val, samples))
}

fn apply_user_profile(prov: &mut AuthorProvenance, user: &Value, now: chrono::DateTime<chrono::Utc>) {
    prov.avatar_url = user["avatar_url"].as_str().map(String::from);
    prov.html_url = user["html_url"].as_str().map(String::from);
    prov.display_name = user["name"].as_str().filter(|s| !s.is_empty()).map(String::from);
    prov.bio = user["bio"].as_str().filter(|s| !s.is_empty()).map(String::from);
    prov.company = user["company"].as_str().filter(|s| !s.is_empty()).map(String::from);
    prov.blog = user["blog"].as_str().filter(|s| !s.is_empty()).map(String::from);
    prov.public_repos = user["public_repos"].as_i64();
    prov.followers = user["followers"].as_i64();
    if let Some(created_dt) = user["created_at"].as_str().and_then(parse_rfc3339) {
        prov.account_age_days = Some((now - created_dt).num_days().max(0));
    }
}

async fn check_linked_issue_participation(
    client: &Client,
    token: Option<&str>,
    owner: &str,
    repo_name: &str,
    login: &str,
    linked_issues: &[i64],
) -> bool {
    let Some(&issue_num) = linked_issues.first() else {
        return false;
    };
    let issue_url = format!("https://api.github.com/repos/{owner}/{repo_name}/issues/{issue_num}");
    let comments_url = format!(
        "https://api.github.com/repos/{owner}/{repo_name}/issues/{issue_num}/comments?per_page=30"
    );
    let mut i_req = client
        .get(&issue_url)
        .header("Accept", "application/vnd.github+json");
    let mut c_req = client
        .get(&comments_url)
        .header("Accept", "application/vnd.github+json");
    if let Some(t) = token {
        i_req = i_req.bearer_auth(t);
        c_req = c_req.bearer_auth(t);
    }
    let (i_res, c_res) = tokio::join!(i_req.send(), c_req.send());
    if let Ok(resp) = i_res
        && resp.status().is_success()
        && let Ok(v) = resp.json::<Value>().await
        && v["user"]["login"]
            .as_str()
            .is_some_and(|u| u.eq_ignore_ascii_case(login))
    {
        return true;
    }
    if let Ok(resp) = c_res
        && resp.status().is_success()
        && let Ok(items) = resp.json::<Vec<Value>>().await
        && items.iter().any(|c| {
            c["user"]["login"]
                .as_str()
                .is_some_and(|u| u.eq_ignore_ascii_case(login))
        })
    {
        return true;
    }
    false
}

/// Standalone live contributor provenance lookup for the `/api/provenance/{login}` endpoint
/// and `aprocalypse inspect-user` CLI command.
pub async fn lookup_contributor_provenance(
    pool: &SqlitePool,
    login: &str,
    target_repo: Option<(&str, &str)>,
) -> Result<AuthorProvenance> {
    let login = login.trim().trim_start_matches('@');
    if login.is_empty() {
        bail!("GitHub username is required.");
    }
    let token = resolve_github_token(pool).await.map(|(t, _)| t);
    let client = gh_client()?;
    let now = chrono::Utc::now();

    let (user_val, samples) =
        fetch_user_profile_and_samples(&client, token.as_deref(), login).await?;

    let mut prov = AuthorProvenance {
        login: login.to_string(),
        target_repo: target_repo.map(|(o, n)| format!("{o}/{n}")),
        html_url: Some(format!("https://github.com/{login}")),
        ..Default::default()
    };

    if let Some(ref u) = user_val {
        apply_user_profile(&mut prov, u, now);
    }

    if let Some((owner, repo_name)) = target_repo {
        let full = format!("{owner}/{repo_name}");
        // Count target-repo & org PRs from the fetched 50-PR sample first, then supplement with a repo search
        let repo_q = format!(
            "https://api.github.com/search/issues?q=repo:{owner}/{repo_name}+is:pr+author:{login}&per_page=30"
        );
        let mut r_req = client
            .get(&repo_q)
            .header("Accept", "application/vnd.github+json");
        if let Some(ref t) = token {
            r_req = r_req.bearer_auth(t);
        }
        if let Ok(resp) = r_req.send().await
            && resp.status().is_success()
            && let Ok(v) = resp.json::<Value>().await
            && let Some(items) = v["items"].as_array()
        {
            let mut merged = 0i64;
            let mut closed_unmerged = 0i64;
            for it in items {
                if it["pull_request"]["merged_at"].as_str().is_some() {
                    merged += 1;
                } else if it["state"].as_str() == Some("closed") {
                    closed_unmerged += 1;
                }
            }
            prov.repo_merged_prs = merged;
            prov.repo_closed_unmerged_prs = closed_unmerged;
        } else {
            prov.repo_merged_prs = samples
                .iter()
                .filter(|s| s.repo_full_name.eq_ignore_ascii_case(&full) && s.merged)
                .count() as i64;
            prov.repo_closed_unmerged_prs = samples
                .iter()
                .filter(|s| {
                    s.repo_full_name.eq_ignore_ascii_case(&full)
                        && !s.merged
                        && s.state == "closed"
                })
                .count() as i64;
        }

        // Org-level merged PRs (excluding target repo itself) from recent sample
        let org_prefix = format!("{}/", owner.to_lowercase());
        let full_lower = full.to_lowercase();
        prov.org_merged_prs = samples
            .iter()
            .filter(|s| {
                let r = s.repo_full_name.to_lowercase();
                r.starts_with(&org_prefix) && r != full_lower && s.merged
            })
            .count() as i64;
    }

    Ok(compute_provenance_from_samples(prov, samples, now))
}

async fn fetch_author_provenance(
    client: &Client,
    token: Option<&str>,
    owner: &str,
    repo_name: &str,
    login: &str,
    association: &str,
    linked_issues: &[i64],
) -> AuthorProvenance {
    let now = chrono::Utc::now();
    let full = format!("{owner}/{repo_name}");
    let mut prov = AuthorProvenance {
        login: login.to_string(),
        association: association.to_string(),
        target_repo: Some(full.clone()),
        html_url: Some(format!("https://github.com/{login}")),
        repo_merged_prs: if matches!(association, "MEMBER" | "OWNER" | "COLLABORATOR") {
            10
        } else if association == "CONTRIBUTOR" {
            2
        } else {
            0
        },
        ..Default::default()
    };

    let repo_q = format!(
        "https://api.github.com/search/issues?q=repo:{owner}/{repo_name}+is:pr+author:{login}&per_page=30"
    );
    let mut repo_req = client
        .get(&repo_q)
        .header("Accept", "application/vnd.github+json");
    if let Some(t) = token {
        repo_req = repo_req.bearer_auth(t);
    }

    let (profile_res, repo_res, discussed) = tokio::join!(
        fetch_user_profile_and_samples(client, token, login),
        repo_req.send(),
        check_linked_issue_participation(client, token, owner, repo_name, login, linked_issues),
    );
    prov.participated_in_linked_issue = discussed;

    let samples = match profile_res {
        Ok((user_opt, s)) => {
            if let Some(ref u) = user_opt {
                apply_user_profile(&mut prov, u, now);
            }
            s
        }
        Err(_) => vec![],
    };

    if let Ok(resp) = repo_res
        && resp.status().is_success()
        && let Ok(v) = resp.json::<Value>().await
        && let Some(items) = v["items"].as_array()
    {
        let mut merged = 0i64;
        let mut closed_unmerged = 0i64;
        for it in items {
            if it["pull_request"]["merged_at"].as_str().is_some() {
                merged += 1;
            } else if it["state"].as_str() == Some("closed") {
                closed_unmerged += 1;
            }
        }
        prov.repo_merged_prs = merged;
        prov.repo_closed_unmerged_prs = closed_unmerged;
    }

    let org_prefix = format!("{}/", owner.to_lowercase());
    let full_lower = full.to_lowercase();
    prov.org_merged_prs = samples
        .iter()
        .filter(|s| {
            let r = s.repo_full_name.to_lowercase();
            r.starts_with(&org_prefix) && r != full_lower && s.merged
        })
        .count() as i64;

    compute_provenance_from_samples(prov, samples, now)
}

fn extract_linked_issues(text: &str) -> Vec<i64> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"(?i)(?:fix(?:es|ed)?|close(?:s|d)?|resolve(?:s|d)?|ref(?:s)?|issue)\s*#(\d+)")
            .unwrap()
    });
    let mut ids: Vec<i64> = re
        .captures_iter(text)
        .filter_map(|c| c[1].parse::<i64>().ok())
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

async fn fetch_repo_text_file(
    client: &Client,
    token: Option<&str>,
    owner: &str,
    name: &str,
    path: &str,
) -> Option<String> {
    let url = format!("https://api.github.com/repos/{owner}/{name}/contents/{path}");
    let mut req = client
        .get(&url)
        .header("Accept", "application/vnd.github.raw+json");
    if let Some(t) = token {
        req = req.bearer_auth(t);
    }
    let resp = req.send().await.ok()?;
    if resp.status().is_success() {
        resp.text().await.ok()
    } else {
        None
    }
}

/// Resolves a remote rule pack (`github:owner/repo/path@ref` or `https://...`),
/// pins its commit SHA and SHA-256 content digest, and caches it in `custom_rule_packs`.
pub async fn resolve_remote_pack(pool: &SqlitePool, pack_ref: &str) -> Result<RulePack> {
    let parsed = rule_packs::parse_remote_pack_ref(pack_ref)
        .with_context(|| format!("`{pack_ref}` is not a valid remote pack reference (use `github:owner/repo/path.yaml@ref` or `https://...`)"))?;
    let token = resolve_github_token(pool).await.map(|(t, _)| t);
    let client = gh_client()?;

    let (yaml_content, resolved_commit, source_url, source_kind) = match parsed {
        RemotePackRef::Github {
            owner,
            repo,
            path,
            git_ref,
        } => {
            // 1. Resolve exact commit SHA for `@ref`
            let commit_url = format!("https://api.github.com/repos/{owner}/{repo}/commits/{git_ref}");
            let mut c_req = client
                .get(&commit_url)
                .header("Accept", "application/vnd.github+json");
            if let Some(ref t) = token {
                c_req = c_req.bearer_auth(t);
            }
            let resolved_sha = match c_req.send().await {
                Ok(r) if r.status().is_success() => r
                    .json::<Value>()
                    .await
                    .ok()
                    .and_then(|v| v["sha"].as_str().map(String::from)),
                _ => None,
            };
            let fetch_ref = resolved_sha.as_deref().unwrap_or(&git_ref);

            // 2. Fetch raw YAML pinned at that exact SHA/ref
            let raw_url = format!(
                "https://api.github.com/repos/{owner}/{repo}/contents/{path}?ref={fetch_ref}"
            );
            let mut f_req = client
                .get(&raw_url)
                .header("Accept", "application/vnd.github.raw+json");
            if let Some(ref t) = token {
                f_req = f_req.bearer_auth(t);
            }
            let resp = f_req
                .send()
                .await
                .with_context(|| format!("failed to fetch remote pack `{pack_ref}`"))?;
            if !resp.status().is_success() {
                bail!(
                    "GitHub returned HTTP {} when fetching `{pack_ref}`",
                    resp.status()
                );
            }
            let body = resp.text().await?;
            let html_source = format!(
                "https://github.com/{owner}/{repo}/blob/{fetch_ref}/{path}"
            );
            (body, resolved_sha, Some(html_source), "github")
        }
        RemotePackRef::Url(url) => {
            let resp = client
                .get(&url)
                .send()
                .await
                .with_context(|| format!("failed to fetch rule pack URL `{url}`"))?;
            if !resp.status().is_success() {
                bail!("HTTP {} fetching rule pack `{url}`", resp.status());
            }
            let body = resp.text().await?;
            (body, None, Some(url), "url")
        }
    };

    let mut pack: RulePack = serde_yaml::from_str(&yaml_content)
        .with_context(|| format!("remote pack `{pack_ref}` is not valid RulePack YAML"))?;
    let sha256 = rule_packs::hash_yaml(&yaml_content);
    pack.pack_ref = pack_ref.to_string();
    pack.content_hash = sha256.clone();
    pack.is_builtin = false;
    pack.resolved_commit = resolved_commit.clone();
    pack.source_url = source_url.clone();

    db::upsert_custom_rule_pack(
        pool,
        &pack.pack_ref,
        &pack.name,
        &pack.description,
        &pack.version,
        source_kind,
        &sha256,
        &yaml_content,
        resolved_commit.as_deref(),
        source_url.as_deref(),
    )
    .await?;

    Ok(pack)
}

pub async fn fetch_pr_comments(
    client: &Client,
    token: Option<&str>,
    owner: &str,
    name: &str,
    number: i64,
) -> Vec<PrComment> {
    let mut all: Vec<PrComment> = Vec::new();

    // 1 & 2. Fetch issue-level PR discussion comments and inline review comments concurrently
    let issue_url = format!(
        "https://api.github.com/repos/{owner}/{name}/issues/{number}/comments?per_page=30"
    );
    let rev_url = format!(
        "https://api.github.com/repos/{owner}/{name}/pulls/{number}/comments?per_page=30"
    );
    let mut req = client
        .get(&issue_url)
        .header("Accept", "application/vnd.github+json");
    let mut r_req = client
        .get(&rev_url)
        .header("Accept", "application/vnd.github+json");
    if let Some(t) = token {
        req = req.bearer_auth(t);
        r_req = r_req.bearer_auth(t);
    }
    let (issue_resp, rev_resp) = tokio::join!(req.send(), r_req.send());
    if let Ok(resp) = issue_resp
        && resp.status().is_success()
        && let Ok(items) = resp.json::<Vec<Value>>().await
    {
        for c in items {
            all.push(PrComment {
                id: format!("ic-{}", c["id"].as_i64().unwrap_or(0)),
                author: c["user"]["login"].as_str().unwrap_or("unknown").into(),
                author_association: c["author_association"].as_str().unwrap_or("NONE").into(),
                body: c["body"].as_str().unwrap_or("").into(),
                created_at: c["created_at"].as_str().unwrap_or("").into(),
                html_url: c["html_url"].as_str().unwrap_or("").into(),
                is_review_comment: false,
                path: None,
            });
        }
    }
    if let Ok(resp) = rev_resp
        && resp.status().is_success()
        && let Ok(items) = resp.json::<Vec<Value>>().await
    {
        for c in items {
            all.push(PrComment {
                id: format!("rc-{}", c["id"].as_i64().unwrap_or(0)),
                author: c["user"]["login"].as_str().unwrap_or("unknown").into(),
                author_association: c["author_association"].as_str().unwrap_or("NONE").into(),
                body: c["body"].as_str().unwrap_or("").into(),
                created_at: c["created_at"].as_str().unwrap_or("").into(),
                html_url: c["html_url"].as_str().unwrap_or("").into(),
                is_review_comment: true,
                path: c["path"].as_str().map(String::from),
            });
        }
    }

    all.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    all
}

pub async fn refresh_comments_for_pr(
    pool: &SqlitePool,
    repo: &Repository,
    pr: &PullRequest,
) -> Result<Vec<PrComment>> {
    if repo.source == "demo" {
        return Ok(pr.comments.clone());
    }
    let token = resolve_github_token(pool).await.map(|(t, _)| t);
    let client = gh_client()?;
    let comments = fetch_pr_comments(&client, token.as_deref(), &repo.owner, &repo.name, pr.number).await;
    db::update_pr_comments(pool, &pr.id, &comments).await?;
    Ok(comments)
}

pub async fn sync_github_repository(
    pool: &SqlitePool,
    owner: &str,
    name: &str,
    max_prs: usize,
    local_path: Option<String>,
) -> Result<(Repository, usize)> {
    let token = resolve_github_token(pool).await.map(|(t, _)| t);
    let client = gh_client()?;

    let repo_url = format!("https://api.github.com/repos/{owner}/{name}");
    let mut req = client
        .get(&repo_url)
        .header("Accept", "application/vnd.github+json");
    if let Some(ref t) = token {
        req = req.bearer_auth(t);
    }
    let resp = req.send().await.context("failed to reach GitHub API")?;
    if !resp.status().is_success() {
        let status = resp.status();
        let txt = resp.text().await.unwrap_or_default();
        bail!("GitHub repo lookup failed ({status}): {txt}");
    }
    let repo_json: Value = resp.json().await?;

    let (contributing_opt, rules_opt) = tokio::join!(
        fetch_repo_text_file(&client, token.as_deref(), owner, name, "CONTRIBUTING.md"),
        fetch_repo_text_file(
            &client,
            token.as_deref(),
            owner,
            name,
            ".aprocalypse/rules.yaml",
        ),
    );
    let contributing = contributing_opt.unwrap_or_default();
    let rules_yaml = rules_opt.unwrap_or_else(rule_packs::default_bioinformatics_repo_rules_yaml);

    let canonical_owner = repo_json["owner"]["login"].as_str().unwrap_or(owner);
    let canonical_name = repo_json["name"].as_str().unwrap_or(name);
    let full_name = repo_json["full_name"]
        .as_str()
        .map(String::from)
        .unwrap_or_else(|| format!("{canonical_owner}/{canonical_name}"));
    let now = chrono::Utc::now().to_rfc3339();

    let existing = db::list_repositories(pool)
        .await?
        .into_iter()
        .find(|r| r.full_name.eq_ignore_ascii_case(&full_name));

    let repo = Repository {
        id: existing
            .as_ref()
            .map(|r| r.id.clone())
            .unwrap_or_else(|| format!("gh-{}", uuid::Uuid::new_v4())),
        owner: canonical_owner.into(),
        name: canonical_name.into(),
        full_name: full_name.clone(),
        description: repo_json["description"]
            .as_str()
            .unwrap_or("")
            .to_string(),
        source: "github".into(),
        default_branch: repo_json["default_branch"]
            .as_str()
            .unwrap_or("main")
            .to_string(),
        local_path: local_path.or_else(|| existing.as_ref().and_then(|r| r.local_path.clone())),
        contributing_md: contributing,
        rules_config_yaml: rules_yaml,
        rules_lock_json: existing
            .as_ref()
            .map(|r| r.rules_lock_json.clone())
            .unwrap_or_default(),
        synced_at: Some(now.clone()),
        created_at: now.clone(),
    };
    db::upsert_repository(pool, &repo).await?;

    let prs_url = format!(
        "https://api.github.com/repos/{owner}/{name}/pulls?state=open&per_page={}",
        max_prs.min(50)
    );
    let mut pr_req = client
        .get(&prs_url)
        .header("Accept", "application/vnd.github+json");
    if let Some(ref t) = token {
        pr_req = pr_req.bearer_auth(t);
    }
    let prs_resp = pr_req.send().await?;
    if !prs_resp.status().is_success() {
        bail!("Failed to list GitHub PRs: HTTP {}", prs_resp.status());
    }
    let previously_open = db::list_pull_requests(pool, &repo.id, false).await?;
    let mut synced_numbers: std::collections::HashSet<i64> = std::collections::HashSet::new();

    let pr_items: Vec<Value> = prs_resp.json().await?;
    let mut synced_count = 0usize;
    let mut provenance_cache: std::collections::HashMap<String, AuthorProvenance> =
        std::collections::HashMap::new();

    for item in pr_items {
        let number = item["number"].as_i64().unwrap_or(0);
        if number == 0 {
            continue;
        }
        synced_numbers.insert(number);
        let head_sha = item["head"]["sha"].as_str().unwrap_or("").to_string();
        let title = item["title"].as_str().unwrap_or("").to_string();
        let body = item["body"].as_str().unwrap_or("").to_string();
        let linked_issues = extract_linked_issues(&format!("{title}\n{body}"));
        let author = item["user"]["login"]
            .as_str()
            .unwrap_or("unknown")
            .to_string();
        let assoc = item["author_association"]
            .as_str()
            .unwrap_or("NONE")
            .to_string();

        let files_fut = async {
            let files_url = format!(
                "https://api.github.com/repos/{owner}/{name}/pulls/{number}/files?per_page=50"
            );
            let mut f_req = client
                .get(&files_url)
                .header("Accept", "application/vnd.github+json");
            if let Some(ref t) = token {
                f_req = f_req.bearer_auth(t);
            }
            match f_req.send().await {
                Ok(r) if r.status().is_success() => r
                    .json::<Vec<Value>>()
                    .await
                    .unwrap_or_default()
                    .into_iter()
                    .map(|fv| PrFileDiff {
                        path: fv["filename"].as_str().unwrap_or("").into(),
                        status: fv["status"].as_str().unwrap_or("modified").into(),
                        additions: fv["additions"].as_i64().unwrap_or(0),
                        deletions: fv["deletions"].as_i64().unwrap_or(0),
                        patch: fv["patch"].as_str().unwrap_or("").into(),
                    })
                    .collect::<Vec<PrFileDiff>>(),
                _ => vec![],
            }
        };

        let ci_fut = async {
            if head_sha.is_empty() {
                return "unknown".to_string();
            }
            let checks_url = format!(
                "https://api.github.com/repos/{owner}/{name}/commits/{head_sha}/check-runs"
            );
            let mut c_req = client
                .get(&checks_url)
                .header("Accept", "application/vnd.github+json");
            if let Some(ref t) = token {
                c_req = c_req.bearer_auth(t);
            }
            match c_req.send().await {
                Ok(r) if r.status().is_success() => {
                    let cj: Value = r.json().await.unwrap_or_default();
                    let runs = cj["check_runs"].as_array().cloned().unwrap_or_default();
                    if runs.is_empty() {
                        "unknown".to_string()
                    } else if runs.iter().any(|cr| {
                        matches!(
                            cr["conclusion"].as_str(),
                            Some("failure") | Some("timed_out") | Some("action_required")
                        )
                    }) {
                        "failing".to_string()
                    } else if runs.iter().any(|cr| cr["status"].as_str() != Some("completed")) {
                        "pending".to_string()
                    } else {
                        "passing".to_string()
                    }
                }
                _ => "unknown".to_string(),
            }
        };

        let cached_prov = provenance_cache.get(&author).cloned();
        let prov_fut = async {
            if let Some(mut base) = cached_prov {
                base.participated_in_linked_issue = !linked_issues.is_empty();
                build_provenance_signals(base)
            } else {
                fetch_author_provenance(
                    &client,
                    token.as_deref(),
                    owner,
                    name,
                    &author,
                    &assoc,
                    &linked_issues,
                )
                .await
            }
        };

        let comments_fut = fetch_pr_comments(&client, token.as_deref(), owner, name, number);

        let (files, ci_status, provenance, comments) =
            tokio::join!(files_fut, ci_fut, prov_fut, comments_fut);
        provenance_cache
            .entry(author.clone())
            .or_insert_with(|| provenance.clone());

        let additions: i64 = files.iter().map(|f| f.additions).sum();
        let deletions: i64 = files.iter().map(|f| f.deletions).sum();
        let labels = item["labels"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|l| l["name"].as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();

        let mut pr = PullRequest {
            id: format!("{}-pr-{}", repo.id, number),
            repo_id: repo.id.clone(),
            number,
            title,
            body,
            author,
            author_association: assoc,
            author_merged_prs: provenance.repo_merged_prs,
            author_provenance: provenance,
            state: item["state"].as_str().unwrap_or("open").into(),
            is_draft: item["draft"].as_bool().unwrap_or(false),
            head_sha,
            head_ref: item["head"]["ref"].as_str().unwrap_or("").into(),
            base_branch: item["base"]["ref"].as_str().unwrap_or("main").into(),
            ci_status,
            additions,
            deletions,
            changed_files_count: files.len() as i64,
            files,
            linked_issues,
            labels,
            commits_count: item["commits"].as_i64().unwrap_or(1),
            comments_count: comments.len() as i64,
            comments,
            html_url: item["html_url"].as_str().unwrap_or("").into(),
            static_flags: vec![],
            github_check_status: None,
            github_check_url: None,
            synced_labels: vec![],
            created_at: item["created_at"].as_str().unwrap_or(&now).into(),
            updated_at: item["updated_at"].as_str().unwrap_or(&now).into(),
        };
        pr.static_flags = scanner::scan_pr(&pr);
        db::upsert_pull_request(pool, &pr).await?;
        synced_count += 1;
    }

    // Reconcile previously-cached open PRs that were not returned in the current open PR list
    // so PRs merged or closed on GitHub disappear from the open triage queue and collision map.
    for old_pr in previously_open {
        if synced_numbers.contains(&old_pr.number) {
            continue;
        }
        let pr_url = format!(
            "https://api.github.com/repos/{canonical_owner}/{canonical_name}/pulls/{}",
            old_pr.number
        );
        let mut p_req = client
            .get(&pr_url)
            .header("Accept", "application/vnd.github+json");
        if let Some(ref t) = token {
            p_req = p_req.bearer_auth(t);
        }
        if let Ok(resp) = p_req.send().await
            && resp.status().is_success()
            && let Ok(v) = resp.json::<Value>().await
        {
            let remote_state = v["state"].as_str().unwrap_or("open");
            let is_merged =
                v["merged"].as_bool().unwrap_or(false) || v["merged_at"].as_str().is_some();
            if is_merged {
                db::update_pr_state(pool, &old_pr.id, "merged").await?;
            } else if remote_state == "closed" {
                db::update_pr_state(pool, &old_pr.id, "closed").await?;
            }
        }
    }

    let all_prs = db::list_pull_requests(pool, &repo.id, false).await?;
    let rels = crate::collisions::compute_relationships(&repo.id, &all_prs);
    db::replace_relationships(pool, &repo.id, &rels).await?;

    Ok((repo, synced_count))
}

/// Mirrors validation gates to a GitHub commit status (`aprocalypse/validation-gates`)
/// and applies structured triage/gate labels on maintainer approval.
#[allow(clippy::too_many_arguments)]
pub async fn sync_pr_status_and_labels(
    pool: &SqlitePool,
    repo: &Repository,
    pr: &PullRequest,
    latest_triage: Option<&TriageRun>,
    gates: &[ValidationGate],
    collision_count: usize,
    sync_status: bool,
    sync_labels: bool,
) -> Result<(String, String, Vec<String>)> {
    let total = gates.len();
    let satisfied = gates
        .iter()
        .filter(|g| g.status == "passed" || g.status == "waived")
        .count();
    let check_state = if total == 0 || satisfied == total {
        "success"
    } else {
        "pending"
    };
    let description = if total == 0 {
        "aPRocalypse: no open validation gates".to_string()
    } else {
        format!("aPRocalypse: {satisfied}/{total} validation gate(s) satisfied")
    };

    let mut labels_to_apply: Vec<String> = Vec::new();
    if let Some(t) = latest_triage {
        let lane_label = match t.category.as_str() {
            "fast_track_safe" => "triage:fast-track",
            "likely_good_needs_validation" => "triage:needs-validation",
            "behavioral_algorithmic_change" => "triage:algorithmic",
            "large_feature" => "triage:large-feature",
            "duplicate_competing" => "triage:competing",
            "policy_violation" => "triage:policy-violation",
            _ => "triage:reviewed",
        };
        labels_to_apply.push(lane_label.into());
    }
    if total > 0 {
        labels_to_apply.push(if satisfied == total {
            "gates:passed".into()
        } else {
            "gates:required".into()
        });
    }
    if collision_count > 0 {
        labels_to_apply.push("pr:collision".into());
    }

    if repo.source == "demo" {
        let url = format!(
            "https://github.com/{}/pull/{}/checks#aprocalypse-demo",
            repo.full_name, pr.number
        );
        let applied = if sync_labels {
            labels_to_apply.clone()
        } else {
            pr.synced_labels.clone()
        };
        db::update_pr_github_sync(pool, &pr.id, check_state, &url, &applied).await?;
        return Ok((check_state.into(), url, applied));
    }

    let (token, _) = resolve_github_token(pool)
        .await
        .context("GitHub authentication required to sync commit status and labels.")?;
    let client = gh_client()?;

    let mut status_url = pr.github_check_url.clone().unwrap_or_default();
    if sync_status {
        let url = format!(
            "https://api.github.com/repos/{}/{}/statuses/{}",
            repo.owner, repo.name, pr.head_sha
        );
        let resp = client
            .post(&url)
            .bearer_auth(&token)
            .header("Accept", "application/vnd.github+json")
            .json(&json!({
                "state": check_state,
                "context": "aprocalypse/validation-gates",
                "description": description,
                "target_url": pr.html_url
            }))
            .send()
            .await?;
        if !resp.status().is_success() {
            let err = resp.text().await.unwrap_or_default();
            bail!("GitHub commit status sync failed: {err}");
        }
        status_url = format!("{}/checks", pr.html_url);
    }

    let applied_labels = if sync_labels && !labels_to_apply.is_empty() {
        let url = format!(
            "https://api.github.com/repos/{}/{}/issues/{}/labels",
            repo.owner, repo.name, pr.number
        );
        let resp = client
            .post(&url)
            .bearer_auth(&token)
            .header("Accept", "application/vnd.github+json")
            .json(&json!({ "labels": labels_to_apply }))
            .send()
            .await?;
        if !resp.status().is_success() {
            let err = resp.text().await.unwrap_or_default();
            bail!("GitHub label sync failed: {err}");
        }
        labels_to_apply
    } else {
        pr.synced_labels.clone()
    };

    db::update_pr_github_sync(pool, &pr.id, check_state, &status_url, &applied_labels).await?;
    Ok((check_state.into(), status_url, applied_labels))
}

pub async fn dispatch_github_workflow(
    pool: &SqlitePool,
    repo: &Repository,
    pr: &PullRequest,
    workflow: &str,
    dataset_uri: &str,
) -> Result<String> {
    let (token, _) = resolve_github_token(pool)
        .await
        .context("GitHub authentication required to dispatch GitHub Actions workflows.")?;
    let client = gh_client()?;
    let url = format!(
        "https://api.github.com/repos/{}/{}/actions/workflows/{}/dispatches",
        repo.owner, repo.name, workflow
    );
    let resp = client
        .post(&url)
        .bearer_auth(&token)
        .header("Accept", "application/vnd.github+json")
        .json(&json!({
            "ref": repo.default_branch,
            "inputs": {
                "pr_number": pr.number.to_string(),
                "head_sha": pr.head_sha,
                "dataset_uri": dataset_uri
            }
        }))
        .send()
        .await?;
    if !resp.status().is_success() {
        let status = resp.status();
        let err = resp.text().await.unwrap_or_default();
        bail!("GitHub workflow dispatch failed ({status}): {err}");
    }
    Ok(format!(
        "Dispatched workflow `{workflow}` on `{}` for PR #{} ({}).",
        repo.full_name, pr.number, pr.head_sha
    ))
}

pub async fn post_pr_comment(
    pool: &SqlitePool,
    repo: &Repository,
    pr: &PullRequest,
    body_markdown: &str,
) -> Result<String> {
    if repo.source == "demo" {
        return Ok(format!(
            "https://github.com/{}/pull/{}#issuecomment-demo-{}",
            repo.full_name,
            pr.number,
            chrono::Utc::now().timestamp()
        ));
    }

    let (token, _) = resolve_github_token(pool)
        .await
        .context("GitHub authentication required to post comments.")?;
    let client = gh_client()?;
    let url = format!(
        "https://api.github.com/repos/{}/{}/issues/{}/comments",
        repo.owner, repo.name, pr.number
    );
    let resp = client
        .post(&url)
        .bearer_auth(&token)
        .header("Accept", "application/vnd.github+json")
        .json(&json!({ "body": body_markdown }))
        .send()
        .await?;

    if !resp.status().is_success() {
        let status = resp.status();
        let err = resp.text().await.unwrap_or_default();
        bail!("GitHub post comment failed ({status}): {err}");
    }
    let data: Value = resp.json().await?;
    Ok(data["html_url"].as_str().unwrap_or("").to_string())
}

pub async fn merge_github_pr(
    pool: &SqlitePool,
    repo: &Repository,
    pr: &PullRequest,
    merge_method: &str,
) -> Result<String> {
    if repo.source == "demo" {
        db::update_pr_state(pool, &pr.id, "merged").await?;
        return Ok(format!(
            "Simulated `{merge_method}` merge of demo PR #{} (no remote GitHub call made).",
            pr.number
        ));
    }

    let (token, _) = resolve_github_token(pool)
        .await
        .context("GitHub authentication required to merge PRs.")?;
    let client = gh_client()?;
    let url = format!(
        "https://api.github.com/repos/{}/{}/pulls/{}/merge",
        repo.owner, repo.name, pr.number
    );
    let resp = client
        .put(&url)
        .bearer_auth(&token)
        .header("Accept", "application/vnd.github+json")
        .json(&json!({
            "merge_method": merge_method,
            "sha": pr.head_sha
        }))
        .send()
        .await?;

    if !resp.status().is_success() {
        let status = resp.status();
        let err = resp.text().await.unwrap_or_default();
        bail!("GitHub merge failed ({status}): {err}");
    }
    db::update_pr_state(pool, &pr.id, "merged").await?;
    Ok(format!("Merged PR #{} on GitHub via {merge_method}.", pr.number))
}

pub async fn close_github_pr(
    pool: &SqlitePool,
    repo: &Repository,
    pr: &PullRequest,
) -> Result<String> {
    if repo.source == "demo" {
        db::update_pr_state(pool, &pr.id, "closed").await?;
        return Ok(format!("Simulated closing demo PR #{}.", pr.number));
    }

    let (token, _) = resolve_github_token(pool)
        .await
        .context("GitHub authentication required to close PRs.")?;
    let client = gh_client()?;
    let url = format!(
        "https://api.github.com/repos/{}/{}/pulls/{}",
        repo.owner, repo.name, pr.number
    );
    let resp = client
        .patch(&url)
        .bearer_auth(&token)
        .header("Accept", "application/vnd.github+json")
        .json(&json!({ "state": "closed" }))
        .send()
        .await?;

    if !resp.status().is_success() {
        let status = resp.status();
        let err = resp.text().await.unwrap_or_default();
        bail!("GitHub close PR failed ({status}): {err}");
    }
    db::update_pr_state(pool, &pr.id, "closed").await?;
    Ok(format!("Closed PR #{} on GitHub.", pr.number))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_pr(
        repo: &str,
        number: i64,
        state: &str,
        days_ago: i64,
        close_hours: Option<i64>,
        comments: i64,
        now: chrono::DateTime<chrono::Utc>,
    ) -> ProvenancePrSample {
        let created = now - chrono::Duration::days(days_ago);
        let closed_at = close_hours.map(|h| (created + chrono::Duration::hours(h)).to_rfc3339());
        ProvenancePrSample {
            repo_full_name: repo.into(),
            number,
            title: format!("PR #{number} in {repo}"),
            state: state.into(),
            merged: state == "merged",
            created_at: created.to_rfc3339(),
            closed_at,
            comments,
            html_url: format!("https://github.com/{repo}/pull/{number}"),
        }
    }

    #[test]
    fn first_time_academic_contributor_has_zero_caution_signals() {
        let now = chrono::Utc::now();
        let prov = AuthorProvenance {
            login: "grad-student-bio".into(),
            association: "FIRST_TIME_CONTRIBUTOR".into(),
            target_repo: Some("COMBINE-lab/salmon".into()),
            account_age_days: Some(14),
            participated_in_linked_issue: true,
            ..Default::default()
        };
        let computed = compute_provenance_from_samples(
            prov,
            vec![sample_pr("COMBINE-lab/salmon", 901, "open", 0, None, 2, now)],
            now,
        );
        assert!(
            computed.signals.iter().all(|s| s.level != "caution"),
            "first-time researcher should never receive caution signals: {:?}",
            computed.signals
        );
        assert!(computed.signals.iter().any(|s| s.code == "FIRST_TIME_CONTRIBUTOR"));
        assert!(computed.signals.iter().any(|s| s.code == "ISSUE_DISCUSSED"));
        assert!(computed.signals.iter().any(|s| s.code == "NEW_GITHUB_ACCOUNT"));
    }

    #[test]
    fn spray_gun_pattern_flags_dispersion_burst_low_merge_and_fast_closes() {
        let now = chrono::Utc::now();
        let mut samples = Vec::new();
        for i in 0..8 {
            samples.push(sample_pr(
                &format!("org{i}/repo{i}"),
                10 + i,
                "closed",
                2,
                Some(2),
                0,
                now,
            ));
        }
        samples.push(sample_pr("org9/repo9", 99, "merged", 12, Some(10), 3, now));

        let prov = AuthorProvenance {
            login: "spray-agent".into(),
            association: "NONE".into(),
            target_repo: Some("COMBINE-lab/salmon".into()),
            account_age_days: Some(45),
            ..Default::default()
        };
        let computed = compute_provenance_from_samples(prov, samples, now);
        assert_eq!(computed.distinct_repos_7d, Some(8));
        assert_eq!(computed.burst_prs_24h, Some(8));
        assert_eq!(computed.merged_prs_90d, 1);
        assert_eq!(computed.closed_unmerged_prs_90d, 8);
        assert!(computed.signals.iter().any(|s| s.code == "REPO_SPRAY_PATTERN"));
        assert!(computed.signals.iter().any(|s| s.code == "BURST_SUBMISSIONS"));
        assert!(computed.signals.iter().any(|s| s.code == "LOW_CROSS_REPO_MERGE_RATE"));
        assert!(computed.signals.iter().any(|s| s.code == "FAST_UNMERGED_CLOSES"));
    }

    #[test]
    fn focused_sprint_contributor_is_not_flagged_as_spray() {
        let now = chrono::Utc::now();
        let mut samples = Vec::new();
        for i in 0..9 {
            let repo = if i % 2 == 0 {
                "COMBINE-lab/salmon"
            } else {
                "COMBINE-lab/oarfish"
            };
            samples.push(sample_pr(repo, 100 + i, "merged", 3, Some(4), 2, now));
        }
        let prov = AuthorProvenance {
            login: "lab-dev".into(),
            association: "CONTRIBUTOR".into(),
            target_repo: Some("COMBINE-lab/salmon".into()),
            repo_merged_prs: 5,
            account_age_days: Some(900),
            ..Default::default()
        };
        let computed = compute_provenance_from_samples(prov, samples, now);
        assert!(computed.signals.iter().all(|s| s.level != "caution"));
        assert!(computed.signals.iter().any(|s| s.code == "HIGH_VELOCITY_FOCUSED"));
        assert!(computed.signals.iter().any(|s| s.code == "STRONG_TRACK_RECORD"));
    }
}
