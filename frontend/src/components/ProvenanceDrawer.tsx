import { useMemo, useState } from 'react';
import {
  Building2,
  Calendar,
  ExternalLink,
  GitMerge,
  GitPullRequest,
  MessageSquare,
  RefreshCw,
  Search,
  UserCheck,
  X,
} from 'lucide-react';
import { api } from '../api';
import type { AuthorProvenance } from '../types';

export function ProvenanceDrawer({
  initialProvenance,
  defaultTargetRepo,
  isDemo,
  onClose,
  onNotify,
}: {
  initialProvenance: AuthorProvenance;
  defaultTargetRepo?: string | null;
  isDemo: boolean;
  onClose: () => void;
  onNotify: (msg: string, isError?: boolean) => void;
}) {
  const [prov, setProv] = useState<AuthorProvenance>(initialProvenance);
  const [queryUser, setQueryUser] = useState(initialProvenance.login);
  const [queryRepo, setQueryRepo] = useState(
    initialProvenance.target_repo || defaultTargetRepo || ''
  );
  const [loading, setLoading] = useState(false);

  async function runLookup(login: string, repo: string, forceRefresh: boolean) {
    const cleaned = login.trim().replace(/^@/, '');
    if (!cleaned) return;
    setLoading(true);
    try {
      const res = await api.lookupProvenance(cleaned, repo.trim() || undefined, forceRefresh);
      setProv(res.provenance);
    } catch (e: unknown) {
      onNotify(e instanceof Error ? e.message : 'Provenance lookup failed', true);
    } finally {
      setLoading(false);
    }
  }

  const merged90 = prov.merged_prs_90d ?? 0;
  const open90 = prov.open_prs_90d ?? 0;
  const closed90 = prov.closed_unmerged_prs_90d ?? 0;
  const total90 = merged90 + open90 + closed90;

  const repoBreakdown = useMemo(() => {
    const map = new Map<
      string,
      { repo: string; merged: number; open: number; closed: number; total: number }
    >();
    for (const sample of prov.recent_prs || []) {
      const entry = map.get(sample.repo_full_name) || {
        repo: sample.repo_full_name,
        merged: 0,
        open: 0,
        closed: 0,
        total: 0,
      };
      if (sample.merged || sample.state === 'merged') entry.merged++;
      else if (sample.state === 'closed') entry.closed++;
      else entry.open++;
      entry.total++;
      map.set(sample.repo_full_name, entry);
    }
    return Array.from(map.values()).sort((a, b) => b.total - a.total);
  }, [prov.recent_prs]);

  return (
    <div
      className="fixed inset-0 z-50 bg-black/65 backdrop-blur-xs flex justify-end"
      onClick={onClose}
    >
      <div
        className="w-full max-w-2xl h-full bg-[#0c1320] border-l border-slate-800 shadow-2xl flex flex-col overflow-hidden"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Top bar */}
        <div className="px-5 py-3.5 border-b border-slate-800 bg-[#0e1625] flex items-center justify-between gap-3">
          <div className="flex items-center gap-2 min-w-0">
            <UserCheck className="w-4 h-4 text-cyan-400 shrink-0" />
            <h3 className="text-sm font-semibold text-slate-100 truncate">
              Contributor Provenance · @{prov.login}
            </h3>
          </div>
          <div className="flex items-center gap-2">
            {!isDemo && (
              <button
                disabled={loading}
                onClick={() => runLookup(prov.login, queryRepo, true)}
                className="inline-flex items-center gap-1 px-2.5 py-1 rounded text-xs font-mono bg-slate-800 hover:bg-slate-700 text-slate-200 border border-slate-700 disabled:opacity-50 cursor-pointer"
                title="Fetch fresh live data from GitHub"
              >
                <RefreshCw className={`w-3 h-3 ${loading ? 'animate-spin' : ''}`} /> Refresh Live
              </button>
            )}
            <button
              onClick={onClose}
              className="p-1 text-slate-400 hover:text-slate-100 cursor-pointer"
            >
              <X className="w-4 h-4" />
            </button>
          </div>
        </div>

        {/* Inline quick-lookup bar */}
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void runLookup(queryUser, queryRepo, true);
          }}
          className="px-5 py-2.5 border-b border-slate-800/80 bg-[#0a101b] flex flex-wrap items-center gap-2"
        >
          <div className="flex items-center gap-1.5 flex-1 min-w-[150px] px-2.5 py-1 rounded bg-[#111927] border border-slate-700/80">
            <Search className="w-3.5 h-3.5 text-slate-500 shrink-0" />
            <input
              value={queryUser}
              onChange={(e) => setQueryUser(e.target.value)}
              placeholder="GitHub username"
              className="w-full bg-transparent text-xs font-mono text-slate-100 outline-none"
            />
          </div>
          <input
            value={queryRepo}
            onChange={(e) => setQueryRepo(e.target.value)}
            placeholder="Optional owner/repo"
            className="w-44 px-2.5 py-1 rounded bg-[#111927] border border-slate-700/80 text-xs font-mono text-slate-200 outline-none"
          />
          <button
            type="submit"
            disabled={loading || !queryUser.trim()}
            className="px-3 py-1 rounded text-xs font-semibold bg-cyan-500 hover:bg-cyan-400 text-slate-950 disabled:opacity-40 cursor-pointer"
          >
            {loading ? 'Loading...' : 'Inspect'}
          </button>
        </form>

        {/* Body */}
        <div className="flex-1 overflow-y-auto p-5 space-y-5">
          {/* Framing note */}
          <div className="p-3 rounded-lg border border-slate-800 bg-[#111927]/70 text-[11px] text-slate-400 leading-relaxed">
            Descriptive public GitHub signals only—no trust score or auto-reject. First-time
            scientific contributors are shown neutrally so maintainers can separate focused domain
            fixes from multi-repo spray patterns with clickable evidence.
          </div>

          {/* Profile header */}
          <div className="p-4 rounded-xl border border-slate-800 bg-[#111927] flex items-start justify-between gap-4">
            <div className="flex items-start gap-3 min-w-0">
              {prov.avatar_url ? (
                <img
                  src={prov.avatar_url}
                  alt={prov.login}
                  className="w-11 h-11 rounded-full border border-slate-700 shrink-0"
                />
              ) : (
                <div className="w-11 h-11 rounded-full bg-cyan-950 border border-cyan-500/35 flex items-center justify-center text-sm font-mono font-bold text-cyan-200 shrink-0">
                  {prov.login.slice(0, 2).toUpperCase()}
                </div>
              )}
              <div className="min-w-0 space-y-1">
                <div className="flex items-center gap-2 flex-wrap">
                  <span className="text-sm font-bold text-slate-100">
                    {prov.display_name || `@${prov.login}`}
                  </span>
                  <a
                    href={prov.html_url || `https://github.com/${prov.login}`}
                    target="_blank"
                    rel="noreferrer"
                    className="inline-flex items-center gap-1 text-xs font-mono text-cyan-400 hover:text-cyan-300"
                  >
                    @{prov.login} <ExternalLink className="w-3 h-3" />
                  </a>
                </div>
                {prov.bio && <p className="text-xs text-slate-300">{prov.bio}</p>}
                <div className="flex items-center gap-3 flex-wrap text-[11px] font-mono text-slate-400 pt-0.5">
                  {prov.company && (
                    <span className="inline-flex items-center gap-1">
                      <Building2 className="w-3 h-3" /> {prov.company}
                    </span>
                  )}
                  {prov.account_age_days != null && (
                    <span className="inline-flex items-center gap-1">
                      <Calendar className="w-3 h-3" /> Account age: {prov.account_age_days}d
                    </span>
                  )}
                  {prov.public_repos != null && <span>{prov.public_repos} public repos</span>}
                </div>
              </div>
            </div>
          </div>

          {/* Observable signals */}
          <div className="space-y-2">
            <div className="text-[11px] font-semibold uppercase tracking-wider text-slate-400">
              Observable Signals ({prov.signals.length})
            </div>
            {prov.signals.length === 0 ? (
              <div className="text-xs text-slate-500">
                No notable provenance signals triggered for this account.
              </div>
            ) : (
              <div className="space-y-2">
                {prov.signals.map((sig) => (
                  <div
                    key={sig.code}
                    className={`p-3 rounded-lg border text-xs flex items-start justify-between gap-3 ${
                      sig.level === 'positive'
                        ? 'bg-emerald-950/20 border-emerald-500/30'
                        : sig.level === 'caution'
                          ? 'bg-amber-950/20 border-amber-500/35'
                          : 'bg-[#111927] border-slate-800'
                    }`}
                  >
                    <div className="space-y-0.5">
                      <div className="font-mono font-semibold text-slate-100">{sig.label}</div>
                      <div className="text-slate-300 leading-relaxed">{sig.detail}</div>
                    </div>
                    {sig.url && (
                      <a
                        href={sig.url}
                        target="_blank"
                        rel="noreferrer"
                        className="text-[11px] font-mono text-cyan-400 hover:text-cyan-300 inline-flex items-center gap-1 shrink-0"
                      >
                        Verify <ExternalLink className="w-3 h-3" />
                      </a>
                    )}
                  </div>
                ))}
              </div>
            )}
          </div>

          {/* 90-day outcome bar + key metrics */}
          <div className="p-4 rounded-xl border border-slate-800 bg-[#111927] space-y-3">
            <div className="flex items-center justify-between flex-wrap gap-2">
              <span className="text-xs font-semibold text-slate-200">
                90-Day Public PR Outcomes &amp; Dispersion
              </span>
              {prov.target_repo && (
                <span className="text-[11px] font-mono text-cyan-300">
                  {prov.target_repo}: {prov.repo_merged_prs} merged ·{' '}
                  {prov.repo_closed_unmerged_prs} unmerged
                  {(prov.org_merged_prs ?? 0) > 0 ? ` · ${prov.org_merged_prs} in org` : ''}
                </span>
              )}
            </div>

            {total90 > 0 ? (
              <div className="space-y-1.5">
                <div className="h-2.5 w-full rounded-full overflow-hidden bg-slate-900 flex">
                  {merged90 > 0 && (
                    <div
                      className="bg-emerald-500 h-full"
                      style={{ width: `${(merged90 / total90) * 100}%` }}
                      title={`${merged90} merged`}
                    />
                  )}
                  {open90 > 0 && (
                    <div
                      className="bg-cyan-500 h-full"
                      style={{ width: `${(open90 / total90) * 100}%` }}
                      title={`${open90} open`}
                    />
                  )}
                  {closed90 > 0 && (
                    <div
                      className="bg-amber-500 h-full"
                      style={{ width: `${(closed90 / total90) * 100}%` }}
                      title={`${closed90} closed unmerged`}
                    />
                  )}
                </div>
                <div className="flex items-center gap-4 text-[11px] font-mono text-slate-400">
                  <span className="text-emerald-300">{merged90} merged</span>
                  <span className="text-cyan-300">{open90} open</span>
                  <span className="text-amber-300">{closed90} closed unmerged</span>
                  {prov.cross_repo_merge_rate != null && (
                    <span className="ml-auto text-slate-300">
                      Merge rate: {Math.round(prov.cross_repo_merge_rate * 100)}%
                    </span>
                  )}
                </div>
              </div>
            ) : (
              <div className="text-xs text-slate-500">No public PRs in the last 90 days.</div>
            )}

            <div className="grid grid-cols-2 sm:grid-cols-4 gap-2 pt-1">
              <div className="p-2.5 rounded-lg bg-[#0b101b] border border-slate-800/80">
                <div className="text-[10px] font-mono text-slate-400">7d PRs / Repos</div>
                <div className="text-sm font-mono font-bold text-slate-100">
                  {prov.recent_cross_repo_prs_7d ?? 0} / {prov.distinct_repos_7d ?? 0}
                </div>
              </div>
              <div className="p-2.5 rounded-lg bg-[#0b101b] border border-slate-800/80">
                <div className="text-[10px] font-mono text-slate-400">30d Distinct Repos</div>
                <div className="text-sm font-mono font-bold text-slate-100">
                  {prov.distinct_repos_30d ?? 0}
                </div>
              </div>
              <div className="p-2.5 rounded-lg bg-[#0b101b] border border-slate-800/80">
                <div className="text-[10px] font-mono text-slate-400">Max 24h Repo Burst</div>
                <div className="text-sm font-mono font-bold text-slate-100">
                  {prov.burst_prs_24h ?? 0}
                </div>
              </div>
              <div className="p-2.5 rounded-lg bg-[#0b101b] border border-slate-800/80">
                <div className="text-[10px] font-mono text-slate-400">Median Unmerged Life</div>
                <div className="text-sm font-mono font-bold text-slate-100">
                  {prov.median_close_hours_unmerged != null
                    ? `${prov.median_close_hours_unmerged.toFixed(1)}h`
                    : '—'}
                </div>
              </div>
            </div>
          </div>

          {/* Distinct repositories touched */}
          {repoBreakdown.length > 0 && (
            <div className="space-y-2">
              <div className="text-[11px] font-semibold uppercase tracking-wider text-slate-400">
                Repositories Touched in Recent Sample ({repoBreakdown.length})
              </div>
              <div className="flex flex-wrap gap-1.5">
                {repoBreakdown.map((r) => (
                  <a
                    key={r.repo}
                    href={`https://github.com/${r.repo}/pulls?q=is%3Apr+author%3A${prov.login}`}
                    target="_blank"
                    rel="noreferrer"
                    className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-md bg-[#111927] border border-slate-800 hover:border-cyan-500/40 text-[11px] font-mono text-slate-200"
                  >
                    <span>{r.repo}</span>
                    <span className="text-slate-400">
                      ({r.merged}m/{r.open}o/{r.closed}c)
                    </span>
                  </a>
                ))}
              </div>
            </div>
          )}

          {/* Recent PR evidence table */}
          {prov.recent_prs && prov.recent_prs.length > 0 && (
            <div className="space-y-2">
              <div className="text-[11px] font-semibold uppercase tracking-wider text-slate-400">
                Recent Public Pull Requests ({prov.recent_prs.length})
              </div>
              <div className="rounded-xl border border-slate-800 overflow-hidden divide-y divide-slate-800/80">
                {prov.recent_prs.map((sample) => (
                  <a
                    key={`${sample.repo_full_name}#${sample.number}`}
                    href={sample.html_url}
                    target="_blank"
                    rel="noreferrer"
                    className="px-3 py-2 bg-[#111927] hover:bg-[#152033] flex items-center justify-between gap-3 text-xs transition"
                  >
                    <div className="min-w-0 flex items-center gap-2">
                      {sample.merged || sample.state === 'merged' ? (
                        <GitMerge className="w-3.5 h-3.5 text-emerald-400 shrink-0" />
                      ) : (
                        <GitPullRequest
                          className={`w-3.5 h-3.5 shrink-0 ${
                            sample.state === 'closed' ? 'text-amber-400' : 'text-cyan-400'
                          }`}
                        />
                      )}
                      <span className="font-mono text-slate-400 shrink-0">
                        {sample.repo_full_name}#{sample.number}
                      </span>
                      <span className="text-slate-200 truncate">{sample.title}</span>
                    </div>
                    <div className="flex items-center gap-2.5 shrink-0 text-[11px] font-mono text-slate-400">
                      <span className="inline-flex items-center gap-0.5">
                        <MessageSquare className="w-3 h-3" /> {sample.comments}
                      </span>
                      <span>{sample.created_at.slice(0, 10)}</span>
                    </div>
                  </a>
                ))}
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
