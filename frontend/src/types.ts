export interface Repository {
  id: string;
  owner: string;
  name: string;
  full_name: string;
  description: string;
  source: 'github' | 'demo';
  default_branch: string;
  local_path: string | null;
  contributing_md: string;
  rules_config_yaml: string;
  rules_lock_json?: string;
  synced_at: string | null;
  created_at: string;
}

export interface PrFileDiff {
  path: string;
  status: string;
  additions: number;
  deletions: number;
  patch: string;
}

export interface PrComment {
  id: string;
  author: string;
  author_association: string;
  body: string;
  created_at: string;
  html_url: string;
  is_review_comment: boolean;
  path: string | null;
}

export interface StaticFlag {
  code: string;
  title: string;
  severity: 'blocker' | 'warn' | 'info';
  category: string;
  file: string | null;
  line: number | null;
  evidence: string;
  rule_hint: string | null;
  analysis_source?: string;
}

export interface ProvenanceSignal {
  code: string;
  label: string;
  level: 'positive' | 'neutral' | 'caution';
  detail: string;
  url?: string | null;
}

export interface ProvenancePrSample {
  repo_full_name: string;
  number: number;
  title: string;
  state: 'open' | 'merged' | 'closed' | string;
  merged: boolean;
  created_at: string;
  closed_at?: string | null;
  comments: number;
  html_url: string;
}

export interface AuthorProvenance {
  login: string;
  association: string;
  avatar_url?: string | null;
  html_url?: string | null;
  display_name?: string | null;
  bio?: string | null;
  company?: string | null;
  blog?: string | null;
  public_repos?: number | null;
  followers?: number | null;
  target_repo?: string | null;
  repo_merged_prs: number;
  repo_closed_unmerged_prs: number;
  org_merged_prs?: number;
  account_age_days: number | null;
  participated_in_linked_issue: boolean;
  recent_cross_repo_prs_7d: number | null;
  recent_prs_30d?: number | null;
  recent_prs_90d?: number | null;
  distinct_repos_7d?: number | null;
  distinct_repos_30d?: number | null;
  distinct_repos_90d?: number | null;
  merged_prs_90d?: number;
  open_prs_90d?: number;
  closed_unmerged_prs_90d?: number;
  cross_repo_merge_rate: number | null;
  median_close_hours_unmerged?: number | null;
  burst_prs_24h?: number | null;
  discussion_engagement_rate?: number | null;
  recent_prs?: ProvenancePrSample[];
  fetched_at?: string | null;
  signals: ProvenanceSignal[];
}

export interface PullRequest {
  id: string;
  repo_id: string;
  number: number;
  title: string;
  body: string;
  author: string;
  author_association: string;
  author_merged_prs: number;
  author_provenance?: AuthorProvenance;
  state: 'open' | 'merged' | 'closed';
  is_draft: boolean;
  head_sha: string;
  head_ref: string;
  base_branch: string;
  ci_status: 'passing' | 'failing' | 'pending' | 'unknown';
  additions: number;
  deletions: number;
  changed_files_count: number;
  files: PrFileDiff[];
  linked_issues: number[];
  labels: string[];
  commits_count: number;
  comments_count: number;
  comments?: PrComment[];
  html_url: string;
  static_flags: StaticFlag[];
  github_check_status?: string | null;
  github_check_url?: string | null;
  synced_labels?: string[];
  created_at: string;
  updated_at: string;
}

export type TriageCategory =
  | 'fast_track_safe'
  | 'likely_good_needs_validation'
  | 'behavioral_algorithmic_change'
  | 'large_feature'
  | 'duplicate_competing'
  | 'policy_violation';

export interface RuleEvaluation {
  rule_id: string;
  rule_title: string;
  severity: 'blocker' | 'warn' | 'info';
  status: 'pass' | 'warn' | 'fail' | 'not_applicable';
  evidence: string;
}

export interface TriageRun {
  id: string;
  pr_id: string;
  head_sha: string;
  provider_id: string;
  provider_kind: string;
  model_or_cli: string;
  category: TriageCategory;
  confidence: number;
  risk_score: number;
  summary: string;
  key_concerns: string[];
  scientific_flags: StaticFlag[];
  rule_evaluations: RuleEvaluation[];
  suggested_questions: string[];
  suggested_gate_profiles: string[];
  delta_summary: string | null;
  used_worktree?: boolean;
  raw_output: string;
  created_at: string;
}

export interface PrRelationship {
  id: string;
  repo_id: string;
  source_pr_id: string;
  target_pr_id: string;
  kind: 'same_issue' | 'file_collision' | 'duplicate_intent' | 'supersedes';
  score: number;
  shared_files: string[];
  shared_issues: number[];
  explanation: string;
  created_at: string;
}

export interface CollisionCluster {
  id: string;
  label: string;
  primary_reason: string;
  pr_ids: string[];
  shared_files: string[];
  shared_issues: number[];
  recommended_pr_id: string | null;
  recommendation_reason: string;
}

export interface ValidationProfile {
  id: string;
  profile_key: string;
  name: string;
  domain: string;
  gate_type: string;
  description: string;
  default_dataset_name: string;
  default_dataset_uri: string;
  default_acceptance_criteria: string;
  is_builtin: boolean;
  created_at: string;
}

export interface ValidationMetrics {
  runtime_sec?: number | null;
  peak_rss_mb?: number | null;
  spearman_rho?: number | null;
  f1_score?: number | null;
  exit_code?: number | null;
  custom?: Record<string, string>;
}

export interface ValidationGate {
  id: string;
  pr_id: string;
  profile_key: string | null;
  title: string;
  gate_type: string;
  status: 'required' | 'in_progress' | 'passed' | 'waived';
  dataset_name: string;
  dataset_uri: string;
  dataset_checksum: string;
  acceptance_criteria: string;
  assignee: string;
  evidence_note: string;
  synced_to_github: boolean;
  runner_kind?: string;
  runner_command?: string;
  runner_workflow?: string;
  last_run_at?: string | null;
  last_run_exit_code?: number | null;
  last_run_output?: string;
  metrics?: ValidationMetrics;
  created_at: string;
  updated_at: string;
}

export interface ReplyDraft {
  id: string;
  pr_id: string;
  intent: string;
  body_markdown: string;
  cited_rule_keys: string[];
  included_gate_ids: string[];
  posted_at: string | null;
  github_comment_url: string | null;
  created_at: string;
  updated_at: string;
}

export interface ProviderConfig {
  id: string;
  name: string;
  kind: string;
  model: string;
  command_override: string | null;
  base_url: string | null;
  api_key_env: string | null;
  role: 'fast_triage' | 'deep_review' | 'both';
  enabled: boolean;
  is_default: boolean;
  created_at: string;
  updated_at: string;
}

export interface CliDetectionStatus {
  tool: string;
  kind: string;
  installed: boolean;
  path: string | null;
  version: string | null;
}

export interface GithubAuthStatus {
  authenticated: boolean;
  source: string;
  login: string | null;
  note: string;
}

export interface MergeCheck {
  key: string;
  label: string;
  passed: boolean;
  detail: string;
}

export interface MergePreflight {
  safe_to_merge: boolean;
  checks: MergeCheck[];
}

export interface PrDashboardItem {
  pr: PullRequest;
  repo_full_name?: string;
  repo_source?: string;
  latest_triage: TriageRun | null;
  needs_retriage: boolean;
  collision_count: number;
  gates_total: number;
  gates_passed: number;
  gates_required: number;
  merge_preflight: MergePreflight;
}

export interface PrDetailResponse {
  pr: PullRequest;
  latest_triage: TriageRun | null;
  triage_history: TriageRun[];
  needs_retriage: boolean;
  relationships: PrRelationship[];
  related_prs: PullRequest[];
  validation_gates: ValidationGate[];
  reply_drafts: ReplyDraft[];
  merge_preflight: MergePreflight;
}

export interface RuleDefinition {
  id: string;
  title: string;
  description: string;
  severity: 'blocker' | 'warn' | 'info';
  category: string;
  check_type: string;
  path_globs: string[];
  exclude_paths: string[];
  policy_slot: string | null;
  policy_value: string | null;
  params: Record<string, unknown>;
  suggested_gate_profile: string | null;
  enabled: boolean;
}

export interface RulePack {
  pack_ref: string;
  name: string;
  version: string;
  description: string;
  domain: string;
  rules: RuleDefinition[];
  is_builtin: boolean;
  content_hash: string;
}

export interface RulePackSummary {
  pack_ref: string;
  name: string;
  version: string;
  description: string;
  domain: string;
  rule_count: number;
  is_builtin: boolean;
  content_hash: string;
}

export interface ResolvedRule {
  rule: RuleDefinition;
  source_pack: string;
  overridden_by: string | null;
  effective_enabled: boolean;
}

export interface RuleConflict {
  id: string;
  layer: 'structural' | 'policy_slot' | 'semantic';
  severity: 'error' | 'warn';
  title: string;
  detail: string;
  rule_ids: string[];
  pack_refs: string[];
  policy_slot: string | null;
  suggested_resolution: string;
}

export interface RepoRulesConfig {
  version: string;
  extends: string[];
  exclude_paths: string[];
  overrides: Record<string, Record<string, unknown>>;
  disable: string[];
  rules: RuleDefinition[];
}

export interface LockedPackEntry {
  pack_ref: string;
  source_kind: string;
  version: string;
  resolved_commit: string | null;
  source_url: string | null;
  sha256: string;
  rule_count: number;
}

export interface RulesLockfile {
  schema_version: string;
  generated_at: string;
  ruleset_hash: string;
  packs: LockedPackEntry[];
}

export interface ResolvedRuleset {
  config: RepoRulesConfig;
  active_packs: RulePackSummary[];
  rules: ResolvedRule[];
  conflicts: RuleConflict[];
  lock_hash: string;
  lockfile?: RulesLockfile;
}

export interface TriageProgressEvent {
  job_id: string;
  pr_id: string;
  pr_number: number;
  stage: string;
  message: string;
  progress_pct: number;
}
