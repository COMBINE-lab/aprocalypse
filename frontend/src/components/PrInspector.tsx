import { useEffect, useState } from 'react';
import {
  AlertTriangle,
  Bot,
  CheckCircle2,
  ClipboardCopy,
  Database,
  ExternalLink,
  FileCode2,
  FlaskConical,
  FolderGit2,
  GitCompare,
  GitMerge,
  HelpCircle,
  MessageSquare,
  Play,
  Plus,
  RefreshCw,
  Send,
  ShieldAlert,
  ShieldCheck,
  Tag,
  Trash2,
  UserCheck,
  XCircle,
} from 'lucide-react';
import { api } from '../api';
import type {
  PrDetailResponse,
  ProviderConfig,
  ReplyDraft,
  ValidationGate,
  ValidationProfile,
} from '../types';
import { CategoryBadge, CiBadge, GateStatusPill, RiskBar, SeverityPill } from './Badges';
import { DiffViewer } from './DiffViewer';
import { ProvenanceDrawer } from './ProvenanceDrawer';

type TabId = 'triage' | 'diff' | 'discussion' | 'gates' | 'reply';

export interface InspectorCommandSignal {
  seq: number;
  action:
    | 'tab:triage'
    | 'tab:diff'
    | 'tab:discussion'
    | 'tab:gates'
    | 'tab:reply'
    | 'triage'
    | 'merge';
}

export function PrInspector({
  prId,
  refreshNonce = 0,
  activeProvider,
  profiles,
  repoSource,
  commandSignal,
  onMutated,
  onOpenCollisions,
  onSelectPr,
  onNotify,
}: {
  prId: string;
  refreshNonce?: number;
  activeProvider: ProviderConfig | null;
  profiles: ValidationProfile[];
  repoSource: 'github' | 'demo';
  commandSignal?: InspectorCommandSignal | null;
  onMutated: () => void;
  onOpenCollisions: () => void;
  onSelectPr: (id: string) => void;
  onNotify: (msg: string, isError?: boolean) => void;
}) {
  const [detail, setDetail] = useState<PrDetailResponse | null>(null);
  const [loading, setLoading] = useState(true);
  const [tab, setTab] = useState<TabId>('triage');
  const [busy, setBusy] = useState<string | null>(null);

  // Merge preflight dropdown
  const [showPreflight, setShowPreflight] = useState(false);
  const [showProvenance, setShowProvenance] = useState(false);

  // Gate creation state
  const [showCustomGate, setShowCustomGate] = useState(false);
  const [gateTitle, setGateTitle] = useState('');
  const [gateType, setGateType] = useState('reference_dataset');
  const [gateDatasetName, setGateDatasetName] = useState('');
  const [gateDatasetUri, setGateDatasetUri] = useState('');
  const [gateCriteria, setGateCriteria] = useState('');
  const [gateRunnerKind, setGateRunnerKind] = useState('none');
  const [gateRunnerCommand, setGateRunnerCommand] = useState('');
  const [gateRunnerWorkflow, setGateRunnerWorkflow] = useState('');
  const [gatesMarkdown, setGatesMarkdown] = useState<string | null>(null);
  const [expandedGateLog, setExpandedGateLog] = useState<string | null>(null);

  // Reply drafter state
  const [draftIntent, setDraftIntent] = useState('request_validation');
  const [includeQuestions, setIncludeQuestions] = useState(true);
  const [activeDraft, setActiveDraft] = useState<ReplyDraft | null>(null);
  const [draftBody, setDraftBody] = useState('');

  async function loadDetail() {
    setLoading(true);
    try {
      const res = await api.getPrDetail(prId);
      setDetail(res);
      if (res.reply_drafts.length > 0) {
        setActiveDraft(res.reply_drafts[0]);
        setDraftBody(res.reply_drafts[0].body_markdown);
        setDraftIntent(res.reply_drafts[0].intent);
      } else {
        setActiveDraft(null);
        setDraftBody('');
      }
    } catch (e: unknown) {
      onNotify(e instanceof Error ? e.message : 'Failed to load PR details', true);
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    setGatesMarkdown(null);
    setShowPreflight(false);
    setShowProvenance(false);
  }, [prId]);

  useEffect(() => {
    loadDetail();
  }, [prId, refreshNonce]);

  useEffect(() => {
    if (!commandSignal) return;
    switch (commandSignal.action) {
      case 'tab:triage':
        setTab('triage');
        break;
      case 'tab:diff':
        setTab('diff');
        break;
      case 'tab:discussion':
        setTab('discussion');
        break;
      case 'tab:gates':
        setTab('gates');
        break;
      case 'tab:reply':
        setTab('reply');
        break;
      case 'triage':
        if (detail && busy === null) {
          void handleRunTriage();
        }
        break;
      case 'merge':
        if (detail && busy === null) {
          if (detail.merge_preflight.safe_to_merge && detail.pr.state === 'open') {
            void handleMerge(false);
          } else {
            setShowPreflight(true);
            onNotify('Safe merge guardrails not yet satisfied — inspect pre-flight checks.', true);
          }
        }
        break;
    }
  }, [commandSignal?.seq]);

  async function handleRefreshComments() {
    if (!detail) return;
    setBusy('comments');
    try {
      const res = await api.refreshPrComments(detail.pr.id);
      await loadDetail();
      onMutated();
      onNotify(`Loaded ${res.comments.length} comment(s) for PR #${detail.pr.number}.`);
    } catch (e: unknown) {
      onNotify(e instanceof Error ? e.message : 'Failed to refresh comments', true);
    } finally {
      setBusy(null);
    }
  }

  if (loading || !detail) {
    return (
      <div className="flex-1 flex items-center justify-center text-sm text-slate-400">
        Loading pull request analysis...
      </div>
    );
  }

  const { pr, latest_triage, merge_preflight, validation_gates, relationships, related_prs } =
    detail;

  async function handleRunTriage() {
    setBusy('triage');
    try {
      await api.triagePr(pr.id, activeProvider?.id);
      await loadDetail();
      onMutated();
      onNotify(`Triaged PR #${pr.number} via ${activeProvider?.name || 'default provider'}.`);
    } catch (e: unknown) {
      onNotify(e instanceof Error ? e.message : 'Triage failed', true);
    } finally {
      setBusy(null);
    }
  }

  async function handleMerge(force = false) {
    setBusy('merge');
    try {
      const res = await api.mergePr(pr.id, 'squash', force);
      await loadDetail();
      onMutated();
      onNotify(res.message);
    } catch (e: unknown) {
      onNotify(e instanceof Error ? e.message : 'Merge failed', true);
    } finally {
      setBusy(null);
    }
  }

  async function handleClose() {
    setBusy('close');
    try {
      const res = await api.closePr(pr.id);
      await loadDetail();
      onMutated();
      onNotify(res.message);
    } catch (e: unknown) {
      onNotify(e instanceof Error ? e.message : 'Close failed', true);
    } finally {
      setBusy(null);
    }
  }

  async function handleAttachProfile(profileKey: string) {
    setBusy(`gate-${profileKey}`);
    try {
      await api.createGate(pr.id, { profile_key: profileKey });
      await loadDetail();
      onMutated();
      onNotify(`Attached validation gate from profile "${profileKey}".`);
    } catch (e: unknown) {
      onNotify(e instanceof Error ? e.message : 'Failed to attach gate', true);
    } finally {
      setBusy(null);
    }
  }

  async function handleCreateCustomGate() {
    if (!gateTitle.trim()) return;
    setBusy('custom-gate');
    try {
      await api.createGate(pr.id, {
        title: gateTitle,
        gate_type: gateType,
        dataset_name: gateDatasetName,
        dataset_uri: gateDatasetUri,
        acceptance_criteria: gateCriteria,
        runner_kind: gateRunnerKind,
        runner_command: gateRunnerCommand,
        runner_workflow: gateRunnerWorkflow,
      });
      setGateTitle('');
      setGateDatasetName('');
      setGateDatasetUri('');
      setGateCriteria('');
      setGateRunnerKind('none');
      setGateRunnerCommand('');
      setGateRunnerWorkflow('');
      setShowCustomGate(false);
      await loadDetail();
      onMutated();
      onNotify('Added custom validation gate.');
    } catch (e: unknown) {
      onNotify(e instanceof Error ? e.message : 'Failed to create gate', true);
    } finally {
      setBusy(null);
    }
  }

  async function handleRunGateHook(gate: ValidationGate) {
    setBusy(`run-gate-${gate.id}`);
    try {
      const updated = await api.runGateHook(gate.id);
      setExpandedGateLog(updated.id);
      await loadDetail();
      onMutated();
      onNotify(
        `Ran validation hook for "${gate.title}" → status: ${updated.status}${
          updated.metrics?.spearman_rho ? ` (Spearman ρ=${updated.metrics.spearman_rho})` : ''
        }.`
      );
    } catch (e: unknown) {
      onNotify(e instanceof Error ? e.message : 'Validation hook failed', true);
    } finally {
      setBusy(null);
    }
  }

  async function handleSyncGithubStatus() {
    setBusy('sync-gh');
    try {
      const res = await api.syncPrGithubStatus(pr.id, true, true);
      await loadDetail();
      onMutated();
      onNotify(
        `${res.simulated ? 'Simulated sync' : 'Synced'} check \`aprocalypse/validation-gates\` (${res.check_status}) + ${res.synced_labels.length} label(s).`
      );
    } catch (e: unknown) {
      onNotify(e instanceof Error ? e.message : 'GitHub status/label sync failed', true);
    } finally {
      setBusy(null);
    }
  }

  async function handleGateStatus(gate: ValidationGate, status: string, evidenceNote?: string) {
    try {
      await api.updateGate(gate.id, {
        status,
        evidence_note: evidenceNote !== undefined ? evidenceNote : gate.evidence_note,
      });
      await loadDetail();
      onMutated();
    } catch (e: unknown) {
      onNotify(e instanceof Error ? e.message : 'Failed to update gate', true);
    }
  }

  async function handleDeleteGate(gateId: string) {
    try {
      await api.deleteGate(gateId);
      await loadDetail();
      onMutated();
    } catch (e: unknown) {
      onNotify(e instanceof Error ? e.message : 'Failed to delete gate', true);
    }
  }

  async function handleExportGatesMarkdown() {
    try {
      const res = await api.getGatesMarkdown(pr.id);
      setGatesMarkdown(res.markdown);
    } catch (e: unknown) {
      onNotify(e instanceof Error ? e.message : 'Failed to export contract', true);
    }
  }

  async function handleGenerateDraft() {
    setBusy('draft');
    try {
      const d = await api.generateDraft(
        pr.id,
        draftIntent,
        activeProvider?.id,
        includeQuestions
      );
      setActiveDraft(d);
      setDraftBody(d.body_markdown);
      await loadDetail();
      onNotify('Generated rule-cited reply draft.');
    } catch (e: unknown) {
      onNotify(e instanceof Error ? e.message : 'Failed to generate draft', true);
    } finally {
      setBusy(null);
    }
  }

  async function handlePostDraft() {
    if (!activeDraft) return;
    setBusy('post-draft');
    try {
      await api.updateDraft(activeDraft.id, draftBody);
      const posted = await api.postDraft(activeDraft.id);
      setActiveDraft(posted);
      await loadDetail();
      onMutated();
      onNotify(
        repoSource === 'demo'
          ? `Simulated posting reply to demo PR #${pr.number}.`
          : `Posted comment to GitHub PR #${pr.number}.`
      );
    } catch (e: unknown) {
      onNotify(e instanceof Error ? e.message : 'Failed to post comment', true);
    } finally {
      setBusy(null);
    }
  }

  return (
    <div className="flex-1 min-w-0 flex flex-col min-h-0 bg-[#0a0f18]">
      {/* PR Header & Guardrailed Action Bar */}
      <div className="p-4 border-b border-slate-800/90 bg-[#0e1523] space-y-3">
        <div className="flex items-start justify-between gap-4">
          <div className="min-w-0 space-y-1">
            <div className="flex items-center gap-2 flex-wrap">
              <span className="font-mono text-sm font-semibold text-cyan-300">#{pr.number}</span>
              <h2 className="text-base font-semibold text-slate-100 leading-snug">{pr.title}</h2>
              {pr.html_url && (
                <a
                  href={pr.html_url}
                  target="_blank"
                  rel="noreferrer"
                  className="text-slate-500 hover:text-cyan-300 transition"
                  title="Open on GitHub"
                >
                  <ExternalLink className="w-3.5 h-3.5" />
                </a>
              )}
            </div>
            <div className="flex items-center flex-wrap gap-2 text-xs text-slate-400 font-mono">
              <button
                onClick={() => setShowProvenance(true)}
                title="Open contributor provenance context & public PR history"
                className="text-cyan-300 hover:text-cyan-200 underline decoration-dotted underline-offset-2 cursor-pointer"
              >
                @{pr.author}
              </button>
              <span>·</span>
              <span>
                {pr.head_ref} → {pr.base_branch}
              </span>
              <span>·</span>
              <span>sha {pr.head_sha.slice(0, 7)}</span>
              <span>·</span>
              <span className="text-emerald-400">+{pr.additions}</span>
              <span className="text-rose-400">-{pr.deletions}</span>
              <span>({pr.changed_files_count} files)</span>
              <CiBadge status={pr.ci_status} />
            </div>
          </div>

          <div className="flex items-center gap-2 shrink-0 flex-wrap justify-end">
            <button
              disabled={busy !== null}
              onClick={handleRunTriage}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-medium bg-slate-800 hover:bg-slate-700 text-slate-100 border border-slate-700 disabled:opacity-50 transition cursor-pointer"
            >
              <RefreshCw className={`w-3.5 h-3.5 ${busy === 'triage' ? 'animate-spin' : ''}`} />
              {detail.needs_retriage ? 'Delta Re-Triage' : 'Re-Triage'}
            </button>

            {pr.state === 'open' && (
              <>
                <button
                  disabled={busy !== null || !merge_preflight.safe_to_merge}
                  onClick={() => handleMerge(false)}
                  title={
                    merge_preflight.safe_to_merge
                      ? 'All 5 safety guardrails passed — click to squash-merge'
                      : 'Guardrails blocked — inspect pre-flight checklist'
                  }
                  className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-semibold bg-emerald-600 hover:bg-emerald-500 disabled:bg-slate-800 disabled:text-slate-500 disabled:border-slate-700 text-white border border-emerald-500/50 transition cursor-pointer"
                >
                  <GitMerge className="w-3.5 h-3.5" />
                  {repoSource === 'demo' ? 'Safe Merge (Sim)' : 'Safe Merge'}
                </button>
                <button
                  disabled={busy !== null}
                  onClick={handleClose}
                  className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-md text-xs font-medium bg-rose-950/50 hover:bg-rose-900/60 text-rose-200 border border-rose-500/30 transition cursor-pointer"
                >
                  <XCircle className="w-3.5 h-3.5" />
                  Close
                </button>
              </>
            )}
          </div>
        </div>

        {/* Guardrails Summary Strip */}
        <div className="flex items-center justify-between gap-2 pt-1 flex-wrap">
          <div className="flex items-center gap-2 flex-wrap">
            <CategoryBadge category={latest_triage?.category} />
            {latest_triage && (
              <>
                <RiskBar score={latest_triage.risk_score} />
                <span className="text-[11px] font-mono text-slate-400">
                  conf {Math.round(latest_triage.confidence * 100)}% · {latest_triage.model_or_cli}
                </span>
                {latest_triage.used_worktree && (
                  <span className="inline-flex items-center gap-1 px-1.5 py-0.5 text-[10px] font-mono rounded bg-cyan-500/15 text-cyan-300 border border-cyan-500/30">
                    <FolderGit2 className="w-3 h-3" /> worktree
                  </span>
                )}
              </>
            )}
            {pr.github_check_status && (
              <span
                className={`inline-flex items-center gap-1 px-1.5 py-0.5 text-[10px] font-mono rounded border ${
                  pr.github_check_status === 'success'
                    ? 'bg-emerald-500/15 text-emerald-300 border-emerald-500/30'
                    : 'bg-amber-500/15 text-amber-300 border-amber-500/30'
                }`}
              >
                <Tag className="w-3 h-3" /> check:{pr.github_check_status}
              </span>
            )}
          </div>

          <div className="flex items-center gap-2">
            <button
              disabled={busy !== null}
              onClick={handleSyncGithubStatus}
              title="Mirror validation gate checklist to GitHub commit status & structured triage labels"
              className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-md text-xs font-mono bg-slate-800/90 hover:bg-slate-700 text-slate-200 border border-slate-700 transition cursor-pointer"
            >
              <Tag className="w-3.5 h-3.5 text-cyan-400" />
              {busy === 'sync-gh'
                ? 'Syncing...'
                : repoSource === 'demo'
                  ? 'Sync Check & Labels (Sim)'
                  : 'Sync Check & Labels'}
            </button>
            <button
              onClick={() => setShowPreflight((v) => !v)}
              className={`inline-flex items-center gap-1.5 px-2.5 py-1 rounded-md text-xs font-mono border transition cursor-pointer ${
                merge_preflight.safe_to_merge
                  ? 'bg-emerald-500/10 border-emerald-500/30 text-emerald-300'
                  : 'bg-amber-500/10 border-amber-500/30 text-amber-300'
              }`}
            >
              {merge_preflight.safe_to_merge ? (
                <ShieldCheck className="w-3.5 h-3.5" />
              ) : (
                <ShieldAlert className="w-3.5 h-3.5" />
              )}
              Merge Guardrails:{' '}
              {merge_preflight.checks.filter((c) => c.passed).length}/{merge_preflight.checks.length}
            </button>
          </div>
        </div>

        {showPreflight && (
          <div className="p-3 rounded-lg bg-[#0a0f18] border border-slate-800 space-y-2">
            <div className="flex items-center justify-between">
              <span className="text-xs font-semibold text-slate-200">
                Pre-Flight Merge Guardrail Checklist
              </span>
              {!merge_preflight.safe_to_merge && pr.state === 'open' && (
                <button
                  onClick={() => handleMerge(true)}
                  className="text-[11px] font-mono text-amber-300 hover:text-amber-200 underline cursor-pointer"
                >
                  Maintainer Override & Merge Anyway
                </button>
              )}
            </div>
            <div className="grid grid-cols-1 md:grid-cols-2 gap-1.5">
              {merge_preflight.checks.map((chk) => (
                <div
                  key={chk.key}
                  className="flex items-start gap-2 text-xs p-2 rounded bg-[#111927] border border-slate-800/80"
                >
                  {chk.passed ? (
                    <CheckCircle2 className="w-4 h-4 text-emerald-400 shrink-0 mt-0.5" />
                  ) : (
                    <XCircle className="w-4 h-4 text-rose-400 shrink-0 mt-0.5" />
                  )}
                  <div>
                    <div className="font-medium text-slate-200">{chk.label}</div>
                    <div className="text-slate-400 text-[11px]">{chk.detail}</div>
                  </div>
                </div>
              ))}
            </div>
          </div>
        )}

        {/* Inspector Tabs */}
        <div className="flex items-center gap-1 pt-1 flex-wrap">
          {(
            [
              { id: 'triage', label: 'Triage & Rules', icon: <Bot className="w-3.5 h-3.5" /> },
              {
                id: 'diff',
                label: `Diff & Flags (${pr.static_flags.length})`,
                icon: <FileCode2 className="w-3.5 h-3.5" />,
              },
              {
                id: 'discussion',
                label: `Discussion (${pr.comments?.length ?? pr.comments_count})`,
                icon: <MessageSquare className="w-3.5 h-3.5" />,
              },
              {
                id: 'gates',
                label: `Validation Gates (${validation_gates.length})`,
                icon: <FlaskConical className="w-3.5 h-3.5" />,
              },
              {
                id: 'reply',
                label: `Reply Drafter`,
                icon: <Send className="w-3.5 h-3.5" />,
              },
            ] as const
          ).map((t) => (
            <button
              key={t.id}
              onClick={() => setTab(t.id)}
              className={`inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-medium transition cursor-pointer ${
                tab === t.id
                  ? 'bg-cyan-500/15 text-cyan-200 border border-cyan-500/35'
                  : 'text-slate-400 hover:text-slate-200 hover:bg-slate-800/60 border border-transparent'
              }`}
            >
              {t.icon}
              {t.label}
            </button>
          ))}
        </div>
      </div>

      {/* Tab Body */}
      <div className="flex-1 overflow-y-auto p-4 space-y-4">
        {tab === 'triage' && (
          <>
            {/* Delta Re-triage callout */}
            {detail.needs_retriage && (
              <div className="p-3.5 rounded-lg border border-sky-500/40 bg-sky-950/30 flex items-center justify-between gap-3">
                <div className="text-xs text-sky-100 space-y-0.5">
                  <div className="font-semibold flex items-center gap-1.5">
                    <RefreshCw className="w-3.5 h-3.5 text-sky-400" />
                    New Commit Pushed Since Last Triage
                  </div>
                  <p className="text-sky-200/80">
                    Head commit is now <code className="font-mono">{pr.head_sha.slice(0, 7)}</code>{' '}
                    (last triaged <code className="font-mono">{latest_triage?.head_sha.slice(0, 7)}</code>).
                    Run Delta Re-Triage to evaluate only what changed against open validation gates.
                  </p>
                </div>
                <button
                  onClick={handleRunTriage}
                  disabled={busy !== null}
                  className="px-3 py-1.5 rounded-md text-xs font-semibold bg-sky-500 hover:bg-sky-400 text-slate-950 shrink-0 cursor-pointer"
                >
                  Run Delta Re-Triage
                </button>
              </div>
            )}

            {latest_triage?.delta_summary && (
              <div className="p-3 rounded-lg border border-emerald-500/35 bg-emerald-950/25 text-xs text-emerald-200">
                <span className="font-semibold">Delta Summary: </span>
                {latest_triage.delta_summary}
              </div>
            )}

            {/* Collisions Banner */}
            {relationships.length > 0 && (
              <div className="p-3.5 rounded-lg border border-orange-500/35 bg-orange-950/25 space-y-2">
                <div className="flex items-center justify-between">
                  <span className="text-xs font-semibold text-orange-200 flex items-center gap-1.5">
                    <GitCompare className="w-4 h-4 text-orange-400" />
                    Overlaps with {related_prs.length} Open PR(s)
                  </span>
                  <button
                    onClick={onOpenCollisions}
                    className="text-xs text-orange-300 hover:text-orange-100 underline cursor-pointer"
                  >
                    Compare Side-by-Side in Collision Map →
                  </button>
                </div>
                <div className="space-y-1">
                  {relationships.map((r) => {
                    const otherId = r.source_pr_id === pr.id ? r.target_pr_id : r.source_pr_id;
                    const otherPr = related_prs.find((p) => p.id === otherId);
                    return (
                      <div
                        key={r.id}
                        className="flex items-center justify-between gap-2 text-xs text-orange-100/90 bg-orange-950/40 px-2.5 py-1.5 rounded"
                      >
                        <span>
                          <span className="font-mono uppercase text-[10px] px-1.5 py-0.5 rounded bg-orange-500/20 text-orange-300 mr-2">
                            {r.kind.replace('_', ' ')}
                          </span>
                          {r.explanation}
                        </span>
                        {otherPr && (
                          <button
                            onClick={() => onSelectPr(otherPr.id)}
                            className="font-mono text-cyan-300 hover:underline shrink-0 cursor-pointer"
                          >
                            View #{otherPr.number}
                          </button>
                        )}
                      </div>
                    );
                  })}
                </div>
              </div>
            )}

            {/* Contributor Provenance Signals (lightweight, non-blocking context) */}
            {pr.author_provenance && pr.author_provenance.signals.length > 0 && (
              <div className="p-3 rounded-lg border border-slate-800 bg-[#111927] flex items-center justify-between flex-wrap gap-2">
                <div className="flex items-center gap-2 flex-wrap">
                  <button
                    onClick={() => setShowProvenance(true)}
                    className="text-[11px] font-semibold uppercase tracking-wider text-cyan-300 hover:text-cyan-200 inline-flex items-center gap-1.5 mr-1 cursor-pointer"
                    title="Inspect full contributor provenance breakdown & recent public PRs"
                  >
                    <UserCheck className="w-3.5 h-3.5 text-cyan-400" />
                    Contributor Context (@{pr.author})
                  </button>
                  {pr.author_provenance.signals.map((sig) => (
                    <button
                      key={sig.code}
                      onClick={() => setShowProvenance(true)}
                      title={sig.detail}
                      className={`inline-flex items-center px-2 py-0.5 rounded-full text-[11px] font-mono border cursor-pointer transition hover:brightness-110 ${
                        sig.level === 'positive'
                          ? 'bg-emerald-500/10 text-emerald-300 border-emerald-500/30'
                          : sig.level === 'caution'
                            ? 'bg-amber-500/15 text-amber-200 border-amber-500/35'
                            : 'bg-slate-800 text-slate-300 border-slate-700'
                      }`}
                    >
                      {sig.label}
                    </button>
                  ))}
                </div>
                {pr.synced_labels && pr.synced_labels.length > 0 && (
                  <div className="flex items-center gap-1 flex-wrap">
                    {pr.synced_labels.map((lb) => (
                      <span
                        key={lb}
                        className="px-1.5 py-0.5 rounded text-[10px] font-mono bg-cyan-950/60 text-cyan-300 border border-cyan-500/30"
                      >
                        {lb}
                      </span>
                    ))}
                  </div>
                )}
              </div>
            )}

            {/* Executive Summary + PR Body */}
            <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
              <div className="p-4 rounded-lg border border-slate-800 bg-[#111927] space-y-2.5">
                <h3 className="text-xs font-semibold uppercase tracking-wider text-cyan-300">
                  Agent Triage Assessment
                </h3>
                <p className="text-sm text-slate-200 leading-relaxed">
                  {latest_triage?.summary || 'Run triage to generate an assessment.'}
                </p>
                {latest_triage && latest_triage.key_concerns.length > 0 && (
                  <ul className="space-y-1 pt-1">
                    {latest_triage.key_concerns.map((c, idx) => (
                      <li key={idx} className="text-xs text-slate-300 flex items-start gap-2">
                        <span className="text-amber-400 mt-0.5">•</span>
                        <span>{c}</span>
                      </li>
                    ))}
                  </ul>
                )}
              </div>

              <div className="p-4 rounded-lg border border-slate-800 bg-[#111927] space-y-2">
                <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-400">
                  Author PR Description
                </h3>
                <p className="text-xs text-slate-300 whitespace-pre-wrap leading-relaxed max-h-48 overflow-y-auto">
                  {pr.body || 'No description provided.'}
                </p>
              </div>
            </div>

            {/* Deterministic Scientific Integrity Flags */}
            {pr.static_flags.length > 0 && (
              <div className="p-4 rounded-lg border border-slate-800 bg-[#111927] space-y-2.5">
                <h3 className="text-xs font-semibold uppercase tracking-wider text-rose-300 flex items-center gap-1.5">
                  <AlertTriangle className="w-3.5 h-3.5" />
                  Deterministic Scientific & Bioinformatics Scanner Signals ({pr.static_flags.length})
                </h3>
                <div className="space-y-2">
                  {pr.static_flags.map((f, idx) => (
                    <div
                      key={idx}
                      className="p-2.5 rounded-md bg-[#0b101b] border border-slate-800 flex items-start justify-between gap-3 text-xs"
                    >
                      <div className="space-y-0.5">
                        <div className="flex items-center gap-2 flex-wrap">
                          <SeverityPill severity={f.severity} />
                          {f.analysis_source && (
                            <span className="font-mono text-[10px] px-1.5 py-0.5 rounded bg-cyan-500/15 text-cyan-200 border border-cyan-500/30 uppercase">
                              {f.analysis_source}
                            </span>
                          )}
                          <span className="font-semibold text-slate-100">{f.title}</span>
                          {f.file && (
                            <span className="font-mono text-[11px] text-cyan-300">{f.file}</span>
                          )}
                        </div>
                        <p className="text-slate-400">{f.evidence}</p>
                      </div>
                      {f.rule_hint && (
                        <span className="font-mono text-[11px] px-1.5 py-0.5 rounded bg-slate-800 text-slate-300 shrink-0">
                          {f.rule_hint}
                        </span>
                      )}
                    </div>
                  ))}
                </div>
              </div>
            )}

            {/* Rule-by-Rule Evaluation Matrix */}
            {latest_triage && latest_triage.rule_evaluations.length > 0 && (
              <div className="rounded-lg border border-slate-800 bg-[#111927] overflow-hidden">
                <div className="px-4 py-2.5 border-b border-slate-800 flex items-center justify-between">
                  <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-300">
                    Structured Repository Rule Evaluations
                  </h3>
                  <span className="text-[11px] font-mono text-slate-400">
                    {latest_triage.rule_evaluations.filter((e) => e.status === 'fail').length} fail ·{' '}
                    {latest_triage.rule_evaluations.filter((e) => e.status === 'warn').length} warn ·{' '}
                    {latest_triage.rule_evaluations.filter((e) => e.status === 'pass').length} pass
                  </span>
                </div>
                <div className="divide-y divide-slate-800/70">
                  {latest_triage.rule_evaluations.map((ev) => (
                    <div
                      key={ev.rule_id}
                      className="px-4 py-2.5 flex items-start justify-between gap-4 text-xs"
                    >
                      <div className="space-y-0.5 min-w-0">
                        <div className="flex items-center gap-2 flex-wrap">
                          <code className="text-[11px] font-mono text-cyan-300">{ev.rule_id}</code>
                          <span className="font-medium text-slate-200">{ev.rule_title}</span>
                          <SeverityPill severity={ev.severity} />
                        </div>
                        <p className="text-slate-400">{ev.evidence}</p>
                      </div>
                      <span
                        className={`px-2 py-0.5 rounded font-mono text-[11px] uppercase shrink-0 ${
                          ev.status === 'fail'
                            ? 'bg-rose-500/20 text-rose-300'
                            : ev.status === 'warn'
                              ? 'bg-amber-500/20 text-amber-300'
                              : ev.status === 'pass'
                                ? 'bg-emerald-500/15 text-emerald-300'
                                : 'bg-slate-800 text-slate-500'
                        }`}
                      >
                        {ev.status === 'not_applicable' ? 'n/a' : ev.status}
                      </span>
                    </div>
                  ))}
                </div>
              </div>
            )}

            {/* Proof-of-Understanding Questions */}
            {latest_triage && latest_triage.suggested_questions.length > 0 && (
              <div className="p-4 rounded-lg border border-violet-500/30 bg-violet-950/20 space-y-2">
                <div className="flex items-center justify-between">
                  <h3 className="text-xs font-semibold uppercase tracking-wider text-violet-300 flex items-center gap-1.5">
                    <HelpCircle className="w-3.5 h-3.5" />
                    Suggested "Proof-of-Understanding" Questions
                  </h3>
                  <button
                    onClick={() => {
                      setDraftIntent('proof_of_understanding');
                      setTab('reply');
                    }}
                    className="text-xs text-violet-300 hover:text-violet-100 underline cursor-pointer"
                  >
                    Use in Reply Drafter →
                  </button>
                </div>
                <ol className="list-decimal list-inside space-y-1 text-xs text-slate-200">
                  {latest_triage.suggested_questions.map((q, idx) => (
                    <li key={idx}>{q}</li>
                  ))}
                </ol>
              </div>
            )}
          </>
        )}

        {tab === 'diff' && <DiffViewer files={pr.files} flags={pr.static_flags} />}

        {tab === 'discussion' && (
          <div className="space-y-4">
            <div className="flex items-center justify-between flex-wrap gap-2">
              <div>
                <h3 className="text-xs font-semibold uppercase tracking-wider text-cyan-300">
                  PR Conversation Timeline ({pr.comments?.length ?? 0} comment(s))
                </h3>
                <p className="text-xs text-slate-400">
                  Synced issue and inline review comments—read context here without opening extra
                  GitHub tabs.
                </p>
              </div>
              <div className="flex items-center gap-2">
                <button
                  disabled={busy !== null}
                  onClick={handleRefreshComments}
                  className="inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-md text-xs bg-slate-800 hover:bg-slate-700 text-slate-200 border border-slate-700 cursor-pointer"
                >
                  <RefreshCw className={`w-3.5 h-3.5 ${busy === 'comments' ? 'animate-spin' : ''}`} />
                  Refresh Comments
                </button>
                <button
                  onClick={() => setTab('reply')}
                  className="inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-md text-xs font-semibold bg-cyan-500/15 hover:bg-cyan-500/25 text-cyan-200 border border-cyan-500/35 cursor-pointer"
                >
                  <Send className="w-3.5 h-3.5" />
                  Draft Reply
                </button>
              </div>
            </div>

            {/* Opening PR body as timeline entry #0 */}
            <div className="p-4 rounded-lg border border-slate-800 bg-[#111927] space-y-2">
              <div className="flex items-center justify-between text-xs font-mono">
                <div className="flex items-center gap-2">
                  <span className="font-semibold text-slate-100">@{pr.author}</span>
                  <span className="px-1.5 py-0.5 text-[10px] rounded bg-slate-800 text-slate-300">
                    AUTHOR · {pr.author_association}
                  </span>
                </div>
                <span className="text-slate-500">{new Date(pr.created_at).toLocaleString()}</span>
              </div>
              <p className="text-xs text-slate-200 whitespace-pre-wrap leading-relaxed">
                {pr.body || 'No opening description.'}
              </p>
            </div>

            {(!pr.comments || pr.comments.length === 0) ? (
              <div className="p-8 text-center text-xs text-slate-500 border border-dashed border-slate-800 rounded-lg">
                No comments on PR #{pr.number} yet.
              </div>
            ) : (
              <div className="space-y-3">
                {pr.comments.map((c) => (
                  <div
                    key={c.id}
                    className={`p-4 rounded-lg border space-y-2 ${
                      c.author_association === 'OWNER' || c.author_association === 'MEMBER'
                        ? 'border-cyan-500/30 bg-[#101b2c]'
                        : 'border-slate-800 bg-[#111927]'
                    }`}
                  >
                    <div className="flex items-center justify-between gap-2 flex-wrap text-xs font-mono">
                      <div className="flex items-center gap-2 flex-wrap">
                        <span className="font-semibold text-slate-100">@{c.author}</span>
                        {c.author_association && c.author_association !== 'NONE' && (
                          <span className="px-1.5 py-0.5 text-[10px] rounded bg-slate-800 text-cyan-300">
                            {c.author_association}
                          </span>
                        )}
                        {c.is_review_comment && (
                          <span className="px-1.5 py-0.5 text-[10px] rounded bg-violet-500/15 text-violet-300 border border-violet-500/30">
                            review{c.path ? ` · ${c.path}` : ''}
                          </span>
                        )}
                      </div>
                      <div className="flex items-center gap-2 text-slate-500">
                        <span>{new Date(c.created_at).toLocaleString()}</span>
                        {c.html_url && (
                          <a
                            href={c.html_url}
                            target="_blank"
                            rel="noreferrer"
                            className="hover:text-cyan-300"
                            title="Open comment on GitHub"
                          >
                            <ExternalLink className="w-3 h-3" />
                          </a>
                        )}
                      </div>
                    </div>
                    <p className="text-xs text-slate-200 whitespace-pre-wrap leading-relaxed">
                      {c.body}
                    </p>
                  </div>
                ))}
              </div>
            )}
          </div>
        )}

        {tab === 'gates' && (
          <div className="space-y-4">
            {/* Quick-attach from Validation Profiles */}
            <div className="p-4 rounded-lg border border-slate-800 bg-[#111927] space-y-2.5">
              <div className="flex items-center justify-between flex-wrap gap-2">
                <div>
                  <h3 className="text-xs font-semibold uppercase tracking-wider text-cyan-300">
                    Attach Validation Gate / Reference Dataset
                  </h3>
                  <p className="text-xs text-slate-400">
                    Specify exact bioinformatics cohorts, Zenodo DOIs, tolerance bounds, or memory
                    budgets required for acceptance.
                  </p>
                </div>
                <div className="flex items-center gap-2">
                  <button
                    onClick={handleExportGatesMarkdown}
                    className="inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-md text-xs bg-slate-800 hover:bg-slate-700 text-slate-200 border border-slate-700 cursor-pointer"
                  >
                    <ClipboardCopy className="w-3.5 h-3.5" />
                    Export Contributor Spec
                  </button>
                  <button
                    onClick={() => setShowCustomGate((v) => !v)}
                    className="inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-md text-xs bg-cyan-500/15 hover:bg-cyan-500/25 text-cyan-200 border border-cyan-500/35 cursor-pointer"
                  >
                    <Plus className="w-3.5 h-3.5" />
                    Custom Gate
                  </button>
                </div>
              </div>

              <div className="flex flex-wrap gap-2 pt-1">
                {profiles.map((p) => {
                  const suggested = latest_triage?.suggested_gate_profiles.includes(p.profile_key);
                  return (
                    <button
                      key={p.profile_key}
                      disabled={busy !== null}
                      onClick={() => handleAttachProfile(p.profile_key)}
                      className={`inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-md text-xs border transition cursor-pointer ${
                        suggested
                          ? 'bg-amber-500/15 border-amber-500/40 text-amber-200 hover:bg-amber-500/25'
                          : 'bg-[#0b101b] border-slate-800 text-slate-300 hover:border-cyan-500/40'
                      }`}
                    >
                      <Plus className="w-3 h-3" />
                      <span>{p.name}</span>
                      {suggested && (
                        <span className="text-[10px] font-mono px-1 rounded bg-amber-500/25 text-amber-100">
                          suggested
                        </span>
                      )}
                    </button>
                  );
                })}
              </div>

              {showCustomGate && (
                <div className="mt-3 p-3.5 rounded-lg bg-[#0b101b] border border-slate-800 grid grid-cols-1 md:grid-cols-2 gap-3 text-xs">
                  <input
                    value={gateTitle}
                    onChange={(e) => setGateTitle(e.target.value)}
                    placeholder="Gate title (e.g. GIAB NA12878 Variant Recall)"
                    className="px-2.5 py-1.5 rounded bg-[#111927] border border-slate-700 text-slate-100"
                  />
                  <select
                    value={gateType}
                    onChange={(e) => setGateType(e.target.value)}
                    className="px-2.5 py-1.5 rounded bg-[#111927] border border-slate-700 text-slate-100"
                  >
                    <option value="reference_dataset">Reference Dataset</option>
                    <option value="numerical_equivalence">Numerical Equivalence</option>
                    <option value="benchmark_perf">Performance / Peak RSS</option>
                    <option value="edge_case_suite">Edge-Case Suite</option>
                    <option value="domain_signoff">Domain Sign-Off</option>
                  </select>
                  <input
                    value={gateDatasetName}
                    onChange={(e) => setGateDatasetName(e.target.value)}
                    placeholder="Dataset name (e.g. GRCh38 chr22 sim RNA-seq)"
                    className="px-2.5 py-1.5 rounded bg-[#111927] border border-slate-700 text-slate-100"
                  />
                  <input
                    value={gateDatasetUri}
                    onChange={(e) => setGateDatasetUri(e.target.value)}
                    placeholder="Dataset URI / Zenodo DOI / SRA / repo path"
                    className="px-2.5 py-1.5 rounded bg-[#111927] border border-slate-700 text-slate-100"
                  />
                  <textarea
                    value={gateCriteria}
                    onChange={(e) => setGateCriteria(e.target.value)}
                    rows={2}
                    placeholder="Acceptance criteria (e.g. Spearman rho >= 0.9995, peak RSS <= 4 GB)"
                    className="md:col-span-2 px-2.5 py-1.5 rounded bg-[#111927] border border-slate-700 text-slate-100"
                  />
                  <select
                    value={gateRunnerKind}
                    onChange={(e) => setGateRunnerKind(e.target.value)}
                    className="px-2.5 py-1.5 rounded bg-[#111927] border border-slate-700 text-slate-100"
                  >
                    <option value="none">Runner Hook: Manual Verification</option>
                    <option value="local_command">Runner Hook: Local Command / Snakemake / Nextflow</option>
                    <option value="github_workflow">Runner Hook: GitHub Actions Workflow Dispatch</option>
                  </select>
                  {gateRunnerKind === 'local_command' && (
                    <input
                      value={gateRunnerCommand}
                      onChange={(e) => setGateRunnerCommand(e.target.value)}
                      placeholder="Command (e.g. snakemake --cores 4 benchmarks/chr22.smk)"
                      className="px-2.5 py-1.5 rounded bg-[#111927] border border-slate-700 text-slate-100 font-mono"
                    />
                  )}
                  {gateRunnerKind === 'github_workflow' && (
                    <input
                      value={gateRunnerWorkflow}
                      onChange={(e) => setGateRunnerWorkflow(e.target.value)}
                      placeholder="Workflow file (e.g. validate-cohort.yml)"
                      className="px-2.5 py-1.5 rounded bg-[#111927] border border-slate-700 text-slate-100 font-mono"
                    />
                  )}
                  <div className="md:col-span-2 flex justify-end gap-2">
                    <button
                      onClick={() => setShowCustomGate(false)}
                      className="px-3 py-1.5 rounded text-slate-400 hover:text-slate-200 cursor-pointer"
                    >
                      Cancel
                    </button>
                    <button
                      onClick={handleCreateCustomGate}
                      className="px-3 py-1.5 rounded bg-cyan-500 hover:bg-cyan-400 text-slate-950 font-semibold cursor-pointer"
                    >
                      Add Gate
                    </button>
                  </div>
                </div>
              )}
            </div>

            {/* Active Gates List */}
            {validation_gates.length === 0 ? (
              <div className="p-8 text-center text-xs text-slate-500 border border-dashed border-slate-800 rounded-lg">
                No validation gates attached to PR #{pr.number} yet. Attach a preset above or create
                a custom dataset gate.
              </div>
            ) : (
              <div className="space-y-3">
                {validation_gates.map((gate) => (
                  <div
                    key={gate.id}
                    className="p-4 rounded-lg border border-slate-800 bg-[#111927] space-y-2.5"
                  >
                    <div className="flex items-start justify-between gap-3">
                      <div className="space-y-1">
                        <div className="flex items-center gap-2 flex-wrap">
                          <span className="text-sm font-semibold text-slate-100">{gate.title}</span>
                          <GateStatusPill status={gate.status} />
                          <span className="font-mono text-[11px] text-slate-400">
                            {gate.gate_type}
                          </span>
                        </div>
                        {(gate.dataset_name || gate.dataset_uri) && (
                          <div className="flex items-center gap-1.5 text-xs text-cyan-300 font-mono">
                            <Database className="w-3.5 h-3.5 shrink-0" />
                            <span>{gate.dataset_name}</span>
                            {gate.dataset_uri && (
                              <span className="text-slate-400">({gate.dataset_uri})</span>
                            )}
                          </div>
                        )}
                        {gate.acceptance_criteria && (
                          <p className="text-xs text-slate-300">
                            <span className="text-slate-400 font-medium">Criteria: </span>
                            {gate.acceptance_criteria}
                          </p>
                        )}
                      </div>

                      <div className="flex items-center gap-1.5 shrink-0">
                        {gate.runner_kind && gate.runner_kind !== 'none' && (
                          <button
                            disabled={busy !== null}
                            onClick={() => handleRunGateHook(gate)}
                            className="inline-flex items-center gap-1 px-2.5 py-1 rounded text-xs font-semibold bg-cyan-500/20 hover:bg-cyan-500/30 text-cyan-200 border border-cyan-500/40 disabled:opacity-40 cursor-pointer"
                            title={
                              gate.runner_kind === 'github_workflow'
                                ? `Dispatch workflow: ${gate.runner_workflow}`
                                : `Run command: ${gate.runner_command}`
                            }
                          >
                            <Play className="w-3 h-3" />
                            {busy === `run-gate-${gate.id}` ? 'Running...' : 'Run Hook'}
                          </button>
                        )}
                        <select
                          value={gate.status}
                          onChange={(e) => handleGateStatus(gate, e.target.value)}
                          className="text-xs px-2 py-1 rounded bg-[#0b101b] border border-slate-700 text-slate-200 cursor-pointer"
                        >
                          <option value="required">Required</option>
                          <option value="in_progress">In Progress</option>
                          <option value="passed">Passed</option>
                          <option value="waived">Waived</option>
                        </select>
                        <button
                          onClick={() => handleDeleteGate(gate.id)}
                          className="p-1.5 rounded text-slate-500 hover:text-rose-400 hover:bg-rose-950/30 cursor-pointer"
                          title="Remove gate"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    </div>

                    {/* Runner Hook Command & Parsed Benchmark Metrics */}
                    {gate.runner_kind && gate.runner_kind !== 'none' && (
                      <div className="p-2.5 rounded-md bg-[#0b101b] border border-slate-800/90 space-y-2 text-xs">
                        <div className="flex items-center justify-between gap-2 flex-wrap font-mono text-[11px]">
                          <span className="text-slate-400 truncate">
                            <span className="text-cyan-400 uppercase mr-1.5">
                              {gate.runner_kind === 'github_workflow' ? 'gh-workflow' : 'local-hook'}
                            </span>
                            {gate.runner_kind === 'github_workflow'
                              ? gate.runner_workflow
                              : gate.runner_command}
                          </span>
                          {gate.last_run_output && (
                            <button
                              onClick={() =>
                                setExpandedGateLog((prev) => (prev === gate.id ? null : gate.id))
                              }
                              className="text-cyan-300 hover:underline shrink-0 cursor-pointer"
                            >
                              {expandedGateLog === gate.id ? 'Hide Output' : 'View Run Output'}
                            </button>
                          )}
                        </div>

                        {gate.metrics &&
                          (gate.metrics.runtime_sec != null ||
                            gate.metrics.peak_rss_mb != null ||
                            gate.metrics.spearman_rho != null ||
                            gate.metrics.f1_score != null) && (
                            <div className="flex flex-wrap gap-1.5 font-mono text-[11px]">
                              {gate.metrics.runtime_sec != null && (
                                <span className="px-2 py-0.5 rounded bg-slate-800 text-slate-200">
                                  runtime: {gate.metrics.runtime_sec}s
                                </span>
                              )}
                              {gate.metrics.peak_rss_mb != null && (
                                <span className="px-2 py-0.5 rounded bg-slate-800 text-cyan-200">
                                  peak RSS: {(gate.metrics.peak_rss_mb / 1024).toFixed(2)} GB
                                </span>
                              )}
                              {gate.metrics.spearman_rho != null && (
                                <span
                                  className={`px-2 py-0.5 rounded ${
                                    gate.metrics.spearman_rho >= 0.9995
                                      ? 'bg-emerald-500/20 text-emerald-200'
                                      : 'bg-rose-500/20 text-rose-200'
                                  }`}
                                >
                                  Spearman ρ: {gate.metrics.spearman_rho.toFixed(4)}
                                </span>
                              )}
                              {gate.metrics.f1_score != null && (
                                <span className="px-2 py-0.5 rounded bg-emerald-500/15 text-emerald-200">
                                  F1: {gate.metrics.f1_score.toFixed(3)}
                                </span>
                              )}
                            </div>
                          )}

                        {expandedGateLog === gate.id && gate.last_run_output && (
                          <pre className="p-2.5 rounded bg-[#070b12] border border-slate-800 text-[11px] font-mono text-slate-300 overflow-x-auto max-h-44 whitespace-pre-wrap">
                            {gate.last_run_output}
                          </pre>
                        )}
                      </div>
                    )}

                    <div className="flex items-center gap-2">
                      <input
                        defaultValue={gate.evidence_note}
                        onBlur={(e) => {
                          if (e.target.value !== gate.evidence_note) {
                            handleGateStatus(gate, gate.status, e.target.value);
                          }
                        }}
                        placeholder="Add verification evidence note (commit SHA, benchmark output, Spearman rho)..."
                        className="flex-1 px-2.5 py-1.5 text-xs rounded bg-[#0b101b] border border-slate-800 text-slate-200 placeholder:text-slate-500"
                      />
                    </div>
                  </div>
                ))}
              </div>
            )}

            {/* Contributor Validation Spec Preview */}
            {gatesMarkdown && (
              <div className="p-4 rounded-lg border border-cyan-500/35 bg-[#0b101b] space-y-2">
                <div className="flex items-center justify-between">
                  <span className="text-xs font-semibold text-cyan-300">
                    Contributor-Facing Validation Contract (Markdown + Agent-Readable YAML)
                  </span>
                  <button
                    onClick={() => {
                      navigator.clipboard.writeText(gatesMarkdown);
                      onNotify('Copied validation contract to clipboard.');
                    }}
                    className="text-xs px-2.5 py-1 rounded bg-cyan-500/15 text-cyan-200 border border-cyan-500/35 cursor-pointer"
                  >
                    Copy Markdown
                  </button>
                </div>
                <pre className="text-xs font-mono text-slate-300 whitespace-pre-wrap max-h-72 overflow-y-auto p-3 rounded bg-[#111927]">
                  {gatesMarkdown}
                </pre>
              </div>
            )}
          </div>
        )}

        {tab === 'reply' && (
          <div className="space-y-4">
            <div className="p-4 rounded-lg border border-slate-800 bg-[#111927] space-y-3">
              <div className="flex items-center justify-between flex-wrap gap-3">
                <div className="flex items-center gap-2 flex-wrap">
                  <select
                    value={draftIntent}
                    onChange={(e) => setDraftIntent(e.target.value)}
                    className="text-xs px-2.5 py-1.5 rounded-md bg-[#0b101b] border border-slate-700 text-slate-100"
                  >
                    <option value="request_validation">Request Validation & Gates</option>
                    <option value="request_changes">Request Policy / Code Changes</option>
                    <option value="proof_of_understanding">Ask Proof-of-Understanding Questions</option>
                    <option value="close_duplicate">Polite Close as Duplicate / Superseded</option>
                    <option value="approve_note">Approve & Merge Note</option>
                  </select>
                  <label className="flex items-center gap-1.5 text-xs text-slate-300 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={includeQuestions}
                      onChange={(e) => setIncludeQuestions(e.target.checked)}
                      className="accent-cyan-500"
                    />
                    Include technical questions
                  </label>
                </div>

                <button
                  disabled={busy !== null}
                  onClick={handleGenerateDraft}
                  className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-semibold bg-cyan-500 hover:bg-cyan-400 text-slate-950 disabled:opacity-50 cursor-pointer"
                >
                  <Bot className="w-3.5 h-3.5" />
                  {busy === 'draft' ? 'Drafting...' : 'Draft Reply from Rules & Gates'}
                </button>
              </div>

              {activeDraft && (
                <div className="space-y-3 pt-1">
                  <div className="flex items-center gap-2 flex-wrap text-[11px] font-mono text-slate-400">
                    {activeDraft.cited_rule_keys.map((rk) => (
                      <span
                        key={rk}
                        className="px-1.5 py-0.5 rounded bg-rose-500/15 text-rose-300 border border-rose-500/30"
                      >
                        cites {rk}
                      </span>
                    ))}
                    {activeDraft.included_gate_ids.length > 0 && (
                      <span className="px-1.5 py-0.5 rounded bg-cyan-500/15 text-cyan-300 border border-cyan-500/30">
                        includes {activeDraft.included_gate_ids.length} validation gate(s)
                      </span>
                    )}
                    {activeDraft.posted_at && (
                      <span className="px-1.5 py-0.5 rounded bg-emerald-500/15 text-emerald-300 border border-emerald-500/30">
                        Posted {new Date(activeDraft.posted_at).toLocaleTimeString()}
                      </span>
                    )}
                  </div>

                  <textarea
                    value={draftBody}
                    onChange={(e) => setDraftBody(e.target.value)}
                    rows={14}
                    className="w-full p-3 rounded-lg bg-[#0b101b] border border-slate-800 text-xs font-mono text-slate-200 leading-relaxed focus:outline-none focus:border-cyan-500/50"
                  />

                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[11px] text-slate-400">
                      Private until you click Post. Edit freely before sending.
                    </span>
                    <div className="flex items-center gap-2">
                      <button
                        onClick={() => {
                          navigator.clipboard.writeText(draftBody);
                          onNotify('Copied reply draft to clipboard.');
                        }}
                        className="px-3 py-1.5 rounded-md text-xs bg-slate-800 hover:bg-slate-700 text-slate-200 border border-slate-700 cursor-pointer"
                      >
                        Copy
                      </button>
                      <button
                        disabled={busy !== null || !draftBody.trim()}
                        onClick={handlePostDraft}
                        className="inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-md text-xs font-semibold bg-emerald-600 hover:bg-emerald-500 text-white disabled:opacity-50 cursor-pointer"
                      >
                        <Send className="w-3.5 h-3.5" />
                        {repoSource === 'demo' ? 'Post Comment (Simulated)' : 'Post to GitHub PR'}
                      </button>
                    </div>
                  </div>
                </div>
              )}
            </div>
          </div>
        )}
      </div>

      {showProvenance && (
        <ProvenanceDrawer
          initialProvenance={
            pr.author_provenance || {
              login: pr.author,
              association: pr.author_association,
              repo_merged_prs: pr.author_merged_prs,
              repo_closed_unmerged_prs: 0,
              account_age_days: null,
              participated_in_linked_issue: false,
              recent_cross_repo_prs_7d: null,
              cross_repo_merge_rate: null,
              signals: [],
            }
          }
          defaultTargetRepo={pr.author_provenance?.target_repo}
          isDemo={repoSource === 'demo'}
          onClose={() => setShowProvenance(false)}
          onNotify={onNotify}
        />
      )}
    </div>
  );
}
