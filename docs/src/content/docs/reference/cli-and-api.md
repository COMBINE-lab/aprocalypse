---
title: CLI and HTTP API
description: Command-line subcommands, flags, and local REST/SSE endpoints.
---

## Command-line interface

```text
aprocalypse [--db <PATH>] <COMMAND>
```

| Global option | Default | Description |
| :--- | :--- | :--- |
| `--db <PATH>` | `aprocalypse.db` | Path to the local SQLite database file (created automatically with WAL mode). |

### `aprocalypse serve`

Starts the local web server and dashboard.

| Flag | Default | Description |
| :--- | :--- | :--- |
| `--host <ADDR>` | `127.0.0.1` | Bind address. |
| `--port <PORT>` | `8787` | Listening port. |
| `--static-dir <DIR>` | `../frontend/dist` | Path to built UI directory (ignored when compiled with `--features embed-ui`). |

### `aprocalypse sync`

Syncs open PRs, diffs, CI statuses, `CONTRIBUTING.md`, `.aprocalypse/rules.yaml`, and contributor provenance from GitHub.

```bash
aprocalypse sync <owner/name> [--max-prs 30] [--local-path /path/to/clone]
```

### `aprocalypse inspect-user`

Fetches public GitHub contributor provenance signals (90-day merge trajectory, repository dispersion, 24-hour burst rate, and optional target repo/org history) for any GitHub username.

```bash
aprocalypse inspect-user <username> [--repo owner/name] [--json]
```

## Local REST & SSE API

All endpoints listen on `http://127.0.0.1:8787` by default and return JSON.

### System & repositories

| Method & path | Purpose |
| :--- | :--- |
| `GET /api/health` | Server health check and version. |
| `GET /api/system/clis` | Auto-detect local `codex`, `claude`, and `gemini` binaries. |
| `GET /api/system/github-auth` | Check active GitHub authentication (`gh_cli`, `env_token`, `saved_pat`). |
| `POST /api/system/github-token` | Save a GitHub PAT to local SQLite settings. |
| `GET /api/provenance/{login}` | Fetch public contributor provenance signals (`?repo=owner/name`, `?refresh=true`). |
| `GET /api/repos` | List synced repositories and the Demo Sandbox. |
| `POST /api/repos/sync` | Sync a GitHub repository (`owner`, `name`, `max_prs`, optional `local_path`). |
| `PUT /api/repos/{repo_id}/local-path` | Attach or clear a local git clone path for detached PR worktrees. |
| `POST /api/repos/demo/reset` | Reset `bioflow-rs/kmerkit` to its initial 15-PR state. |

### Pull requests, triage & actions

| Method & path | Purpose |
| :--- | :--- |
| `GET /api/prs/all` | Aggregate PRs across all synced repositories (Unified Inbox). |
| `GET /api/repos/{repo_id}/prs` | List PRs with latest triage, delta status, collision count, gate counts, and merge preflight. |
| `GET /api/prs/{pr_id}` | Full PR detail: diffs, comments, AST flags, provenance, triage history, collisions, gates, and drafts. |
| `POST /api/prs/{pr_id}/refresh-comments` | Pull fresh GitHub issue and inline review comments for a single PR. |
| `POST /api/prs/{pr_id}/triage` | Run single-PR triage with optional `provider_id`. |
| `POST /api/repos/{repo_id}/triage-batch` | Batch-triage selected or all open PRs; emits live SSE progress. |
| `GET /api/events/triage` | Server-Sent Events stream (`event: triage_progress`). |
| `POST /api/prs/{pr_id}/merge` | Guardrailed merge (`merge_method`, optional `force`). |
| `POST /api/prs/{pr_id}/close` | Close PR on GitHub with optional comment. |
| `POST /api/prs/{pr_id}/sync-github-status` | Mirror validation gates to `aprocalypse/validation-gates` commit status and structured labels. |

### Collisions, rules & validation gates

| Method & path | Purpose |
| :--- | :--- |
| `GET /api/repos/{repo_id}/collisions` | Fetch pairwise PR relationships, clusters, and recommended winners. |
| `POST /api/repos/{repo_id}/collisions/recompute` | Recompute PR relationships across open PRs. |
| `GET /api/rule-packs` | List built-in and custom/remote cached rule packs. |
| `POST /api/rule-packs/import` | Import a portable YAML rule pack. |
| `GET /api/repos/{repo_id}/rules` | Resolve `.aprocalypse/rules.yaml`, conflicts, and lockfile JSON. |
| `PUT /api/repos/{repo_id}/rules` | Validate and save updated `.aprocalypse/rules.yaml`. |
| `POST /api/repos/{repo_id}/rules/sync-remote` | Fetch and SHA-pin remote `github:` / HTTPS packs in `rules.lock.json`. |
| `GET /api/repos/{repo_id}/rules/lockfile` | Return compiled `.aprocalypse/rules.lock.json`. |
| `POST /api/repos/{repo_id}/rules/lint` | Run Layer 3 AI semantic rule-linter. |
| `GET /api/validation-profiles` | List reusable validation gate profiles. |
| `POST /api/validation-profiles` | Create a custom validation profile. |
| `POST /api/prs/{pr_id}/gates` | Attach a validation gate (from profile or custom, with optional runner hook). |
| `PUT /api/gates/{gate_id}` | Update gate status, evidence note, or runner configuration. |
| `DELETE /api/gates/{gate_id}` | Remove a validation gate. |
| `POST /api/gates/{gate_id}/run` | Execute the gate's `local_command` or `github_workflow` hook and ingest metrics. |
| `GET /api/prs/{pr_id}/gates/markdown` | Render Markdown + embedded YAML contributor validation contract. |
| `POST /api/prs/{pr_id}/drafts/generate` | Draft a rule-cited reply for a given intent. |
| `PUT /api/drafts/{draft_id}` | Save edits to a reply draft. |
| `POST /api/drafts/{draft_id}/post` | Post a reply draft to GitHub (or simulate in Demo Mode). |
