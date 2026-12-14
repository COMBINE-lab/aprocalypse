mod collisions;
mod db;
mod demo_seed;
mod github;
mod models;
mod providers;
mod routes;
mod rule_packs;
mod scanner;
mod validation_runner;
mod worktree;

use anyhow::Result;
use axum::Router;
use clap::{Parser, Subcommand};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::broadcast;
use tower_http::cors::{Any, CorsLayer};
#[cfg(not(feature = "embed-ui"))]
use tower_http::services::{ServeDir, ServeFile};
use tracing_subscriber::EnvFilter;

#[cfg(feature = "embed-ui")]
mod embedded_ui {
    use axum::{
        body::Body,
        http::{StatusCode, Uri, header},
        response::Response,
    };
    use rust_embed::Embed;

    #[derive(Embed)]
    #[folder = "../frontend/dist"]
    struct Assets;

    pub async fn serve_embedded(uri: Uri) -> Response {
        let path = uri.path().trim_start_matches('/');
        let target = if path.is_empty() { "index.html" } else { path };

        let asset = Assets::get(target).or_else(|| Assets::get("index.html"));
        match asset {
            Some(content) => {
                let mime = mime_guess::from_path(if Assets::get(target).is_some() {
                    target
                } else {
                    "index.html"
                })
                .first_or_octet_stream();
                Response::builder()
                    .status(StatusCode::OK)
                    .header(header::CONTENT_TYPE, mime.as_ref())
                    .body(Body::from(content.data.into_owned()))
                    .unwrap()
            }
            None => Response::builder()
                .status(StatusCode::NOT_FOUND)
                .body(Body::from("UI bundle not found"))
                .unwrap(),
        }
    }
}

#[derive(Parser)]
#[command(
    name = "aprocalypse",
    version,
    about = "Local-first PR triage dashboard for scientific open-source maintainers"
)]
struct Cli {
    /// Path to the local SQLite database file
    #[arg(long, default_value = "aprocalypse.db", global = true)]
    db: String,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Start the interactive local web dashboard server
    Serve {
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        #[arg(long, default_value_t = 8787)]
        port: u16,
        /// Optional path to built frontend/dist directory
        #[arg(long)]
        static_dir: Option<PathBuf>,
    },
    /// Sync open PRs from a GitHub repository (owner/name)
    Sync {
        /// Repository in owner/name format
        repo: String,
        #[arg(long, default_value_t = 30)]
        max_prs: usize,
        /// Optional path to a local git clone for read-only worktree triage & local validation hooks
        #[arg(long)]
        local_path: Option<String>,
    },
    /// Inspect public contributor provenance signals for a GitHub username
    InspectUser {
        /// GitHub username (with or without leading @)
        username: String,
        /// Optional target repository in owner/name format for repo/org context
        #[arg(long)]
        repo: Option<String>,
        /// Print raw JSON instead of a formatted summary
        #[arg(long)]
        json: bool,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("aprocalypse=info,tower_http=info")),
        )
        .init();

    let cli = Cli::parse();
    let pool = db::init_db(&cli.db).await?;
    demo_seed::seed_defaults_if_empty(&pool).await?;

    match cli.command.unwrap_or(Commands::Serve {
        host: "127.0.0.1".into(),
        port: 8787,
        static_dir: None,
    }) {
        Commands::Sync {
            repo,
            max_prs,
            local_path,
        } => {
            let (owner, name) = repo
                .split_once('/')
                .ok_or_else(|| anyhow::anyhow!("Repo must be in owner/name format"))?;
            let (synced_repo, count) =
                github::sync_github_repository(&pool, owner, name, max_prs, local_path).await?;
            println!(
                "Synced {} open PR(s) for {} (id={})",
                count, synced_repo.full_name, synced_repo.id
            );
        }
        Commands::InspectUser {
            username,
            repo,
            json: as_json,
        } => {
            let target_pair = repo.as_deref().and_then(|r| {
                r.trim()
                    .split_once('/')
                    .map(|(o, n)| (o.to_string(), n.to_string()))
            });
            let target_ref = target_pair
                .as_ref()
                .map(|(o, n)| (o.as_str(), n.as_str()));
            let prov = github::lookup_contributor_provenance(&pool, &username, target_ref).await?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&prov)?);
            } else {
                println!(
                    "@{} ({})",
                    prov.login,
                    prov.html_url
                        .as_deref()
                        .unwrap_or("https://github.com")
                );
                if let Some(ref name) = prov.display_name {
                    print!("  Name: {name}");
                    if let Some(ref company) = prov.company {
                        print!(" · {company}");
                    }
                    println!();
                }
                if let Some(age) = prov.account_age_days {
                    println!(
                        "  Account age: {age}d · Public repos: {}",
                        prov.public_repos
                            .map(|n| n.to_string())
                            .unwrap_or_else(|| "?".into())
                    );
                }
                if let Some(ref target) = prov.target_repo {
                    println!(
                        "  Target repo ({target}): {} merged, {} closed unmerged ({} merged across org)",
                        prov.repo_merged_prs, prov.repo_closed_unmerged_prs, prov.org_merged_prs
                    );
                }
                println!(
                    "  Last 90d (public PRs): {} merged · {} open · {} closed unmerged | 7d: {} PRs across {} repo(s)",
                    prov.merged_prs_90d,
                    prov.open_prs_90d,
                    prov.closed_unmerged_prs_90d,
                    prov.recent_cross_repo_prs_7d.unwrap_or(0),
                    prov.distinct_repos_7d.unwrap_or(0)
                );
                if !prov.signals.is_empty() {
                    println!("  Signals:");
                    for s in &prov.signals {
                        let tag = match s.level.as_str() {
                            "positive" => "+",
                            "caution" => "!",
                            _ => "~",
                        };
                        println!("    [{tag}] {} — {}", s.label, s.detail);
                    }
                }
                if !prov.recent_prs.is_empty() {
                    println!("  Recent PRs (up to 10):");
                    for p in prov.recent_prs.iter().take(10) {
                        println!(
                            "    - [{}] {}#{} {} ({})",
                            p.state, p.repo_full_name, p.number, p.title, p.html_url
                        );
                    }
                }
            }
        }
        Commands::Serve {
            host,
            port,
            static_dir: _static_dir,
        } => {
            let (progress_tx, _) = broadcast::channel(128);
            let state = Arc::new(routes::AppState { pool, progress_tx });

            let cors = CorsLayer::new()
                .allow_origin(Any)
                .allow_methods(Any)
                .allow_headers(Any);

            let mut app: Router = routes::api_router(state).layer(cors);

            #[cfg(feature = "embed-ui")]
            {
                app = app.fallback(embedded_ui::serve_embedded);
            }

            #[cfg(not(feature = "embed-ui"))]
            {
                let candidate = _static_dir.unwrap_or_else(|| PathBuf::from("../frontend/dist"));
                if candidate.join("index.html").exists() {
                    tracing::info!("Serving static UI from {}", candidate.display());
                    let index_file = candidate.join("index.html");
                    let serve_dir = ServeDir::new(&candidate).fallback(ServeFile::new(index_file));
                    app = app.fallback_service(serve_dir);
                } else {
                    tracing::info!(
                        "API-only dev mode (no built UI at {}). Run `npm run dev` in frontend/ or build with `--features embed-ui`.",
                        candidate.display()
                    );
                }
            }

            let addr: SocketAddr = format!("{host}:{port}").parse()?;
            tracing::info!("aPRocalypse listening on http://{addr}");
            let listener = tokio::net::TcpListener::bind(addr).await?;
            axum::serve(listener, app).await?;
        }
    }

    Ok(())
}
