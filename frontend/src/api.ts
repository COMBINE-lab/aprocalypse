import type {
  AuthorProvenance,
  CliDetectionStatus,
  CollisionCluster,
  GithubAuthStatus,
  PrComment,
  PrDashboardItem,
  PrDetailResponse,
  PrRelationship,
  ProviderConfig,
  PullRequest,
  ReplyDraft,
  Repository,
  ResolvedRuleset,
  RuleConflict,
  RulePack,
  TriageRun,
  ValidationGate,
  ValidationProfile,
} from './types';

async function request<T>(url: string, opts?: RequestInit): Promise<T> {
  const res = await fetch(url, {
    cache: 'no-store',
    headers: { 'Content-Type': 'application/json', ...(opts?.headers || {}) },
    ...opts,
  });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) {
    throw new Error(data.error || `HTTP ${res.status}`);
  }
  return data as T;
}

export const api = {
  // System
  detectClis: () => request<{ clis: CliDetectionStatus[] }>('/api/system/clis'),
  getGithubAuth: () => request<GithubAuthStatus>('/api/system/github-auth'),
  saveGithubToken: (token: string) =>
    request<GithubAuthStatus>('/api/system/github-token', {
      method: 'POST',
      body: JSON.stringify({ token }),
    }),
  lookupProvenance: (login: string, repo?: string, refresh = false) => {
    const params = new URLSearchParams();
    if (repo) params.set('repo', repo);
    if (refresh) params.set('refresh', 'true');
    const qs = params.toString();
    return request<{ provenance: AuthorProvenance }>(
      `/api/provenance/${encodeURIComponent(login)}${qs ? `?${qs}` : ''}`
    );
  },

  // Repos
  listRepos: () => request<{ repositories: Repository[] }>('/api/repos'),
  syncRepo: (owner: string, name: string, max_prs = 30, local_path?: string) =>
    request<{ repository: Repository; synced_prs: number }>('/api/repos/sync', {
      method: 'POST',
      body: JSON.stringify({ owner, name, max_prs, local_path: local_path || null }),
    }),
  setRepoLocalPath: (repoId: string, localPath: string | null) =>
    request<{ repository: Repository }>(`/api/repos/${encodeURIComponent(repoId)}/local-path`, {
      method: 'PUT',
      body: JSON.stringify({ local_path: localPath }),
    }),
  resetDemo: () => request<{ status: string }>('/api/repos/demo/reset', { method: 'POST' }),

  // PRs
  listAllPrs: (includeClosed = false) =>
    request<{ items: PrDashboardItem[] }>(`/api/prs/all?include_closed=${includeClosed}`),
  listPrs: (repoId: string, includeClosed = false) =>
    request<{ items: PrDashboardItem[] }>(
      `/api/repos/${encodeURIComponent(repoId)}/prs?include_closed=${includeClosed}`
    ),
  getPrDetail: (prId: string) =>
    request<PrDetailResponse>(`/api/prs/${encodeURIComponent(prId)}`),
  refreshPrComments: (prId: string) =>
    request<{ comments: PrComment[] }>(`/api/prs/${encodeURIComponent(prId)}/refresh-comments`, {
      method: 'POST',
    }),
  triagePr: (prId: string, providerId?: string) =>
    request<TriageRun>(`/api/prs/${encodeURIComponent(prId)}/triage`, {
      method: 'POST',
      body: JSON.stringify({ provider_id: providerId || null }),
    }),
  triageBatch: (repoId: string, prIds: string[], providerId?: string) =>
    request<{ job_id: string; requested: number; completed: number; errors: string[] }>(
      `/api/repos/${encodeURIComponent(repoId)}/triage-batch`,
      {
        method: 'POST',
        body: JSON.stringify({ pr_ids: prIds, provider_id: providerId || null }),
      }
    ),
  mergePr: (prId: string, mergeMethod = 'squash', force = false) =>
    request<{ status: string; message: string }>(`/api/prs/${encodeURIComponent(prId)}/merge`, {
      method: 'POST',
      body: JSON.stringify({ merge_method: mergeMethod, force }),
    }),
  closePr: (prId: string, comment?: string) =>
    request<{ status: string; message: string }>(`/api/prs/${encodeURIComponent(prId)}/close`, {
      method: 'POST',
      body: JSON.stringify({ comment: comment || null }),
    }),
  syncPrGithubStatus: (prId: string, syncStatus = true, syncLabels = true) =>
    request<{
      check_status: string;
      check_url: string;
      synced_labels: string[];
      simulated: boolean;
    }>(`/api/prs/${encodeURIComponent(prId)}/sync-github-status`, {
      method: 'POST',
      body: JSON.stringify({ sync_status: syncStatus, sync_labels: syncLabels }),
    }),

  // Collisions
  getCollisions: (repoId: string) =>
    request<{
      relationships: PrRelationship[];
      clusters: CollisionCluster[];
      prs: PullRequest[];
      triages: Record<string, TriageRun>;
    }>(`/api/repos/${encodeURIComponent(repoId)}/collisions`),
  recomputeCollisions: (repoId: string) =>
    request<{
      relationships: PrRelationship[];
      clusters: CollisionCluster[];
      prs: PullRequest[];
      triages: Record<string, TriageRun>;
    }>(`/api/repos/${encodeURIComponent(repoId)}/collisions/recompute`, { method: 'POST' }),

  // Rules & Composable Packs
  listRulePacks: () => request<{ packs: RulePack[] }>('/api/rule-packs'),
  importRulePack: (yamlContent: string) =>
    request<RulePack>('/api/rule-packs/import', {
      method: 'POST',
      body: JSON.stringify({ yaml_content: yamlContent, source_kind: 'local' }),
    }),
  getRepoRules: (repoId: string) =>
    request<{
      resolved: ResolvedRuleset;
      yaml: string;
      lockfile_json?: string;
      contributing_md: string;
    }>(`/api/repos/${encodeURIComponent(repoId)}/rules`),
  updateRepoRules: (repoId: string, yaml: string) =>
    request<{
      resolved: ResolvedRuleset;
      yaml: string;
      lockfile_json?: string;
      contributing_md: string;
    }>(`/api/repos/${encodeURIComponent(repoId)}/rules`, {
      method: 'PUT',
      body: JSON.stringify({ yaml }),
    }),
  syncRemoteRulePacks: (repoId: string, packRef?: string) =>
    request<{
      synced_packs: RulePack[];
      errors: string[];
      resolved: ResolvedRuleset;
      lockfile_json: string;
    }>(`/api/repos/${encodeURIComponent(repoId)}/rules/sync-remote`, {
      method: 'POST',
      body: JSON.stringify({ pack_ref: packRef || null }),
    }),
  lintRepoRules: (repoId: string, providerId?: string) =>
    request<{ provider: string; semantic_conflicts: RuleConflict[] }>(
      `/api/repos/${encodeURIComponent(repoId)}/rules/lint`,
      {
        method: 'POST',
        body: JSON.stringify({ provider_id: providerId || null }),
      }
    ),

  // Validation Profiles & Gates
  listValidationProfiles: () =>
    request<{ profiles: ValidationProfile[] }>('/api/validation-profiles'),
  createValidationProfile: (payload: Partial<ValidationProfile>) =>
    request<ValidationProfile>('/api/validation-profiles', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  createGate: (prId: string, payload: Record<string, unknown>) =>
    request<ValidationGate>(`/api/prs/${encodeURIComponent(prId)}/gates`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  updateGate: (gateId: string, payload: Record<string, unknown>) =>
    request<ValidationGate>(`/api/gates/${encodeURIComponent(gateId)}`, {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),
  deleteGate: (gateId: string) =>
    request<{ deleted: string }>(`/api/gates/${encodeURIComponent(gateId)}`, {
      method: 'DELETE',
    }),
  runGateHook: (gateId: string) =>
    request<ValidationGate>(`/api/gates/${encodeURIComponent(gateId)}/run`, {
      method: 'POST',
    }),
  getGatesMarkdown: (prId: string) =>
    request<{ markdown: string }>(`/api/prs/${encodeURIComponent(prId)}/gates/markdown`),

  // Reply Drafts
  generateDraft: (prId: string, intent: string, providerId?: string, includeQuestions = true) =>
    request<ReplyDraft>(`/api/prs/${encodeURIComponent(prId)}/drafts/generate`, {
      method: 'POST',
      body: JSON.stringify({
        intent,
        provider_id: providerId || null,
        include_questions: includeQuestions,
      }),
    }),
  updateDraft: (draftId: string, bodyMarkdown: string) =>
    request<ReplyDraft>(`/api/drafts/${encodeURIComponent(draftId)}`, {
      method: 'PUT',
      body: JSON.stringify({ body_markdown: bodyMarkdown }),
    }),
  postDraft: (draftId: string) =>
    request<ReplyDraft>(`/api/drafts/${encodeURIComponent(draftId)}/post`, {
      method: 'POST',
    }),

  // Providers
  listProviders: () => request<{ providers: ProviderConfig[] }>('/api/providers'),
  upsertProvider: (payload: Partial<ProviderConfig>) =>
    request<ProviderConfig>('/api/providers', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  deleteProvider: (id: string) =>
    request<{ deleted: string }>(`/api/providers/${encodeURIComponent(id)}`, {
      method: 'DELETE',
    }),
  testProvider: (id: string) =>
    request<{ ok: boolean; message: string }>(`/api/providers/${encodeURIComponent(id)}/test`, {
      method: 'POST',
    }),
};
