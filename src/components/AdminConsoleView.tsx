import { useState } from "react";
import {
  Activity,
  Building2,
  CheckCircle2,
  Clock,
  CloudUpload,
  FolderKanban,
  Lock,
  PhoneCall,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  Tag,
  Users,
} from "lucide-react";
import { useI18n } from "../i18n";
import type {
  AuthSession,
  ProjectTelemetryRollup,
  SyncReceipt,
  TeamAdminOverview,
} from "../types";
import { formatHumanDuration } from "../utils/format";

interface AdminConsoleViewProps {
  authSession: AuthSession;
  overview: TeamAdminOverview | null;
  projectRollups?: ProjectTelemetryRollup[];
  trackerInput: string;
  isLoading: boolean;
  onChangeTrackerInput: (val: string) => void;
  onRefreshOverview: () => void;
  onSyncTelemetry?: () => Promise<SyncReceipt>;
}

export function AdminConsoleView({
  authSession,
  overview,
  projectRollups = [],
  trackerInput,
  isLoading,
  onChangeTrackerInput,
  onRefreshOverview,
  onSyncTelemetry,
}: AdminConsoleViewProps) {
  const { t } = useI18n();
  const [syncing, setSyncing] = useState(false);
  const [syncReceipt, setSyncReceipt] = useState<SyncReceipt | null>(null);
  const [syncError, setSyncError] = useState<string | null>(null);

  const isMemberTier = authSession.role === "member";
  const membersList = overview?.members ?? [];
  const hasSpeechMetrics = membersList.some(
    (m) => m.total_meetings > 0 && m.avg_talk_to_listen_ratio > 0
  );
  const hasActionMetrics = membersList.some(
    (m) => m.total_meetings > 0 && m.action_completion_rate > 0
  );
  const teamTalkPct = Math.round((overview?.team_avg_talk_to_listen_ratio ?? 0) * 100);
  const teamActionPct = Math.round((overview?.team_action_completion_rate ?? 0) * 100);
  const followUpAvg =
    overview?.team_avg_speed_to_follow_up_seconds != null
      ? formatHumanDuration(overview.team_avg_speed_to_follow_up_seconds)
      : t("admin.pending");

  const maxTrackerHits = Math.max(
    1,
    ...(overview?.team_tracker_hits ?? []).map((h) => h.match_count)
  );

  const handleSync = async () => {
    if (!onSyncTelemetry) {
      return;
    }
    setSyncing(true);
    setSyncError(null);
    try {
      const receipt = await onSyncTelemetry();
      setSyncReceipt(receipt);
    } catch (err) {
      setSyncError(err instanceof Error ? err.message : String(err));
    } finally {
      setSyncing(false);
    }
  };

  return (
    <div className="space-y-5">
      {/* Top Organization & Tier 1 Privacy Banner */}
      <section className="rounded-3xl border border-[#E8E6E1] bg-white p-6 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
        <div className="flex flex-wrap items-start justify-between gap-4">
          <div className="flex items-start gap-3.5">
            <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl bg-emerald-500/15 text-emerald-500">
              <Building2 className="h-5 w-5" aria-hidden="true" />
            </div>
            <div>
              <div className="flex flex-wrap items-center gap-2">
                <h2 className="text-lg font-semibold tracking-tight text-stone-900 dark:text-zinc-100">
                  {overview?.organization ?? authSession.organization} ·{" "}
                  {t("admin.titleSuffix")}
                </h2>
                <span className="rounded-full border border-indigo-500/30 bg-indigo-500/10 px-2.5 py-0.5 text-[11px] font-bold uppercase text-indigo-600 dark:text-indigo-300">
                  {(overview?.plan ?? authSession.plan).toUpperCase()}
                </span>
                <span className="rounded-full border border-stone-200 bg-stone-100 px-2.5 py-0.5 text-[11px] font-medium capitalize text-stone-700 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-300">
                  {t("admin.rolePrefix", { role: authSession.role })}
                </span>
              </div>
              <div className="mt-2 inline-flex items-center gap-1.5 rounded-full border border-emerald-500/30 bg-emerald-500/10 px-3 py-1 text-xs font-medium text-emerald-700 dark:text-emerald-300">
                <ShieldCheck className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                <span>
                  {overview?.privacy_tier ?? t("admin.defaultPrivacyTier")}
                </span>
              </div>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {onSyncTelemetry && (
              <button
                type="button"
                disabled={syncing}
                onClick={() => void handleSync()}
                className="inline-flex items-center gap-1.5 rounded-lg border border-indigo-500/40 bg-indigo-500/10 px-3 py-1.5 text-xs font-semibold text-indigo-700 hover:bg-indigo-500/20 disabled:opacity-50 dark:text-indigo-300"
              >
                <CloudUpload className="h-3.5 w-3.5" aria-hidden="true" />
                {syncing ? t("admin.syncing") : t("admin.syncToWebPortal")}
              </button>
            )}
            <button
              type="button"
              disabled={isLoading}
              onClick={onRefreshOverview}
              className="inline-flex items-center gap-1.5 rounded-lg border border-stone-300 bg-white px-3 py-1.5 text-xs font-medium text-stone-700 hover:bg-stone-50 disabled:opacity-50 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-200 dark:hover:bg-zinc-800"
            >
              <RefreshCw
                className={`h-3.5 w-3.5 ${isLoading ? "animate-spin" : ""}`}
                aria-hidden="true"
              />
              {t("admin.refreshTelemetry")}
            </button>
          </div>
        </div>

        {syncReceipt && (
          <div
            data-testid="sync-receipt-banner"
            className={`mt-4 flex flex-wrap items-center justify-between gap-2 rounded-xl border px-4 py-2.5 text-xs ${
              syncReceipt.synced
                ? "border-emerald-500/35 bg-emerald-500/10 text-emerald-800 dark:text-emerald-200"
                : "border-amber-500/35 bg-amber-500/10 text-amber-800 dark:text-amber-200"
            }`}
          >
            <div>
              <p className="font-semibold">
                {syncReceipt.synced
                  ? t("admin.syncBannerSynced", { endpoint: syncReceipt.endpoint })
                  : t("admin.syncBannerLocal")}
              </p>
              <p>{syncReceipt.message}</p>
            </div>
            <span className="font-mono text-[11px]">
              {syncReceipt.org_name} · {syncReceipt.total_team_meetings} calls
            </span>
          </div>
        )}

        {syncError && (
          <p className="mt-3 rounded-xl bg-red-500/10 px-3 py-2 text-xs text-red-500">
            {syncError}
          </p>
        )}

        {isMemberTier && (
          <div className="mt-4 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-amber-500/30 bg-amber-500/10 px-4 py-3 text-xs text-amber-800 dark:text-amber-200">
            <div className="flex items-center gap-2">
              <Sparkles className="h-4 w-4 shrink-0 text-amber-500" aria-hidden="true" />
              <span>
                {t("admin.memberPreviewNotice", { plan: authSession.plan })}
              </span>
            </div>
          </div>
        )}
      </section>

      {/* 4 Team KPI Cards */}
      <section className="grid gap-3.5 sm:grid-cols-2 lg:grid-cols-4">
        <div className="rounded-2xl border border-stone-200 bg-white p-4 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-stone-500 dark:text-zinc-400">
              {t("admin.kpiCalls")}
            </span>
            <PhoneCall className="h-4 w-4 text-indigo-400" aria-hidden="true" />
          </div>
          <p className="mt-2 font-mono text-2xl font-bold text-stone-900 dark:text-zinc-100">
            {overview?.team_total_meetings ?? 0}
          </p>
          <p className="mt-1 text-[11px] text-stone-500 dark:text-zinc-400">
            {t("admin.kpiSeats", { count: overview?.members.length ?? 0 })}
          </p>
        </div>

        <div className="rounded-2xl border border-stone-200 bg-white p-4 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-stone-500 dark:text-zinc-400">
              {t("admin.kpiMinutes")}
            </span>
            <Clock className="h-4 w-4 text-emerald-400" aria-hidden="true" />
          </div>
          <p className="mt-2 font-mono text-2xl font-bold text-stone-900 dark:text-zinc-100">
            {(overview?.team_total_call_minutes ?? 0).toFixed(1)}m
          </p>
          <p className="mt-1 text-[11px] text-stone-500 dark:text-zinc-400">
            {t("admin.kpiMetered")}
          </p>
        </div>

        <div className="rounded-2xl border border-stone-200 bg-white p-4 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-stone-500 dark:text-zinc-400">
              {t("admin.kpiTalkRatio")}
            </span>
            <Activity className="h-4 w-4 text-indigo-400" aria-hidden="true" />
          </div>
          <p className="mt-2 font-mono text-2xl font-bold text-indigo-600 dark:text-indigo-400">
            {hasSpeechMetrics || (overview?.team_avg_talk_to_listen_ratio ?? 0) > 0
              ? `${teamTalkPct}% / ${100 - teamTalkPct}%`
              : t("admin.pending")}
          </p>
          <p className="mt-1 text-[11px] text-stone-500 dark:text-zinc-400">
            {t("admin.kpiTalkBalance")}
          </p>
        </div>

        <div className="rounded-2xl border border-stone-200 bg-white p-4 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-stone-500 dark:text-zinc-400">
              {t("admin.kpiCompletionSla")}
            </span>
            <CheckCircle2 className="h-4 w-4 text-emerald-400" aria-hidden="true" />
          </div>
          <p className="mt-2 font-mono text-2xl font-bold text-emerald-600 dark:text-emerald-400">
            {hasActionMetrics || (overview?.team_action_completion_rate ?? 0) > 0
              ? `${teamActionPct}%`
              : t("admin.pending")}{" "}
            <span className="text-sm font-semibold text-amber-500">· {followUpAvg}</span>
          </p>
          <p className="mt-1 text-[11px] text-stone-500 dark:text-zinc-400">
            {t("admin.kpiFollowUpDesc")}
          </p>
        </div>
      </section>

      {/* Per-Rep Conversation Dynamics & Execution Leaderboard */}
      <section className="rounded-3xl border border-[#E8E6E1] bg-white p-6 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Users className="h-4 w-4 text-indigo-400" aria-hidden="true" />
            <div>
              <h3 className="text-sm font-semibold text-stone-900 dark:text-zinc-100">
                {t("admin.leaderboardTitle")}
              </h3>
              <p className="text-xs text-stone-500 dark:text-zinc-400">
                {t("admin.leaderboardSubtitle")}
              </p>
            </div>
          </div>
        </div>

        <div className="mt-4 overflow-x-auto">
          <table className="w-full border-collapse text-left text-xs">
            <thead>
              <tr className="border-b border-stone-200 text-[11px] font-semibold tracking-wide text-stone-500 uppercase dark:border-zinc-800 dark:text-zinc-400">
                <th className="py-2.5 pr-4">{t("admin.colSeat")}</th>
                <th className="px-3 py-2.5">{t("admin.colCalls")}</th>
                <th className="px-3 py-2.5">{t("admin.colMinutes")}</th>
                <th className="px-3 py-2.5">{t("admin.colTalk")}</th>
                <th className="px-3 py-2.5">{t("admin.colCompletion")}</th>
                <th className="pl-3 py-2.5 text-right">{t("admin.colSla")}</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-stone-100 dark:divide-zinc-800">
              {(overview?.members ?? []).map((member) => {
                const talkPct = Math.round(member.avg_talk_to_listen_ratio * 100);
                const completionPct = Math.round(member.action_completion_rate * 100);
                return (
                  <tr
                    key={member.seat_id}
                    className={
                      member.is_current_user
                        ? "bg-indigo-500/8 dark:bg-indigo-500/10"
                        : "hover:bg-stone-50 dark:hover:bg-zinc-800/40"
                    }
                  >
                    <td className="py-3 pr-4">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="font-semibold text-stone-900 dark:text-zinc-100">
                          {member.role_label}
                        </span>
                        {member.is_current_user && (
                          <span className="rounded-full border border-emerald-500/40 bg-emerald-500/15 px-2 py-0.5 text-[10px] font-semibold text-emerald-700 dark:text-emerald-300">
                            {t("admin.youLiveLocal")}
                          </span>
                        )}
                      </div>
                    </td>
                    <td className="px-3 py-3 font-mono text-stone-800 dark:text-zinc-200">
                      {member.total_meetings}
                    </td>
                    <td className="px-3 py-3 font-mono text-stone-800 dark:text-zinc-200">
                      {member.total_call_minutes.toFixed(1)}m
                    </td>
                    <td className="px-3 py-3">
                      <div className="flex items-center gap-2">
                        <div className="h-2 w-24 overflow-hidden rounded-full bg-stone-200 dark:bg-zinc-800">
                          <div
                            className="h-full rounded-full bg-indigo-500"
                            style={{ width: `${talkPct}%` }}
                          />
                        </div>
                        <span className="font-mono text-[11px] text-stone-600 dark:text-zinc-300">
                          {talkPct}%
                        </span>
                      </div>
                    </td>
                    <td className="px-3 py-3 font-mono font-semibold text-emerald-600 dark:text-emerald-400">
                      {completionPct}%
                    </td>
                    <td className="pl-3 py-3 text-right font-mono text-amber-600 dark:text-amber-400">
                      {member.avg_speed_to_follow_up_seconds != null
                        ? formatHumanDuration(member.avg_speed_to_follow_up_seconds)
                        : t("admin.pending")}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      </section>

      {projectRollups.length > 0 && (
        <section className="rounded-2xl border border-stone-200 bg-white p-5 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
          <div className="flex items-center gap-2">
            <FolderKanban className="h-4 w-4 text-emerald-500" aria-hidden="true" />
            <div>
              <h3 className="text-sm font-semibold text-stone-900 dark:text-zinc-100">
                {t("admin.projectsTitle")}
              </h3>
              <p className="text-xs text-stone-500 dark:text-zinc-400">
                {t("admin.projectsSubtitle")}
              </p>
            </div>
          </div>
          <div className="mt-3 overflow-x-auto">
            <table className="w-full border-collapse text-left text-xs">
              <thead>
                <tr className="border-b border-stone-200 text-[11px] font-semibold tracking-wide text-stone-500 uppercase dark:border-zinc-800 dark:text-zinc-400">
                  <th className="py-2 pr-3">{t("admin.colProject")}</th>
                  <th className="px-3 py-2">{t("admin.colMeetings")}</th>
                  <th className="px-3 py-2">{t("admin.colMinutes")}</th>
                  <th className="pl-3 py-2 text-right">{t("admin.colCompletion")}</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-stone-100 dark:divide-zinc-800">
                {projectRollups.map((proj) => (
                  <tr key={proj.project_name}>
                    <td className="py-2.5 pr-3 font-medium text-stone-900 dark:text-zinc-100">
                      {proj.project_name}
                    </td>
                    <td className="px-3 py-2.5 font-mono text-stone-700 dark:text-zinc-300">
                      {proj.meeting_count}
                    </td>
                    <td className="px-3 py-2.5 font-mono text-stone-700 dark:text-zinc-300">
                      {proj.total_minutes.toFixed(1)}m
                    </td>
                    <td className="pl-3 py-2.5 text-right font-mono font-semibold text-emerald-600 dark:text-emerald-400">
                      {Math.round(proj.action_completion_rate * 100)}%
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </section>
      )}

      {/* Tracker Hit Matrix & Enterprise Governance Strip */}
      <div className="grid gap-4 lg:grid-cols-12">
        <section className="rounded-2xl border border-stone-200 bg-white p-5 shadow-xs lg:col-span-7 dark:border-zinc-800 dark:bg-zinc-900/85">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <Tag className="h-4 w-4 text-amber-400" aria-hidden="true" />
              <h3 className="text-sm font-semibold text-stone-900 dark:text-zinc-100">
                {t("admin.trackerMatrixTitle")}
              </h3>
            </div>
            <form
              onSubmit={(e) => {
                e.preventDefault();
                onRefreshOverview();
              }}
              className="flex items-center gap-2"
            >
              <input
                type="text"
                aria-label={t("admin.trackerKeywordsAria")}
                value={trackerInput}
                onChange={(e) => onChangeTrackerInput(e.target.value)}
                className="w-48 rounded-lg border border-stone-200 bg-stone-50 px-2.5 py-1 text-xs text-stone-900 focus:border-indigo-500 focus:outline-none dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
              />
              <button
                type="submit"
                className="rounded-lg bg-stone-900 px-2.5 py-1 text-xs font-medium text-white hover:bg-stone-800 dark:bg-zinc-800 dark:hover:bg-zinc-700"
              >
                {t("admin.apply")}
              </button>
            </form>
          </div>

          <div className="mt-4 space-y-2.5">
            {(overview?.team_tracker_hits ?? []).map((hit) => {
              const pct =
                hit.match_count === 0
                  ? 0
                  : Math.max(6, Math.round((hit.match_count / maxTrackerHits) * 100));
              return (
                <div key={hit.keyword} className="space-y-1">
                  <div className="flex items-center justify-between text-xs">
                    <span className="font-medium text-stone-800 dark:text-zinc-200">
                      {hit.keyword}
                    </span>
                    <span className="font-mono text-indigo-600 dark:text-indigo-300">
                      {t("admin.hitsSuffix", { count: hit.match_count })}
                    </span>
                  </div>
                  <div className="h-2 w-full overflow-hidden rounded-full bg-stone-100 dark:bg-zinc-800">
                    <div
                      className="h-full rounded-full bg-gradient-to-r from-indigo-500 to-emerald-500"
                      style={{ width: `${pct}%` }}
                    />
                  </div>
                </div>
              );
            })}
          </div>
        </section>

        <section className="rounded-2xl border border-stone-200 bg-white p-5 shadow-xs lg:col-span-5 dark:border-zinc-800 dark:bg-zinc-900/85">
          <div className="flex items-center gap-2">
            <Lock className="h-4 w-4 text-emerald-400" aria-hidden="true" />
            <h3 className="text-sm font-semibold text-stone-900 dark:text-zinc-100">
              {t("admin.governanceTitle")}
            </h3>
          </div>
          <p className="mt-1 text-xs text-stone-500 dark:text-zinc-400">
            {t("admin.governanceSubtitle")}
          </p>

          <ul className="mt-4 space-y-2.5 text-xs">
            <li className="flex items-center justify-between rounded-xl border border-stone-200 bg-stone-50 px-3 py-2.5 dark:border-zinc-800 dark:bg-zinc-950/60">
              <span className="font-medium text-stone-800 dark:text-zinc-200">
                {t("admin.govMdm")}
              </span>
              <span className="rounded-full bg-emerald-500/15 px-2 py-0.5 text-[11px] font-semibold text-emerald-600 dark:text-emerald-300">
                {t("admin.govMdmStatus")}
              </span>
            </li>
            <li className="flex items-center justify-between rounded-xl border border-stone-200 bg-stone-50 px-3 py-2.5 dark:border-zinc-800 dark:bg-zinc-950/60">
              <span className="font-medium text-stone-800 dark:text-zinc-200">
                {t("admin.govGdpr")}
              </span>
              <span className="rounded-full bg-emerald-500/15 px-2 py-0.5 text-[11px] font-semibold text-emerald-600 dark:text-emerald-300">
                {t("admin.govGdprStatus")}
              </span>
            </li>
            <li className="flex items-center justify-between rounded-xl border border-stone-200 bg-stone-50 px-3 py-2.5 dark:border-zinc-800 dark:bg-zinc-950/60">
              <span className="font-medium text-stone-800 dark:text-zinc-200">
                {t("admin.govSso")}
              </span>
              <span className="rounded-full bg-indigo-500/15 px-2 py-0.5 text-[11px] font-semibold text-indigo-600 dark:text-indigo-300">
                {authSession.plan === "enterprise"
                  ? t("admin.govSsoActive")
                  : t("admin.govSsoTier")}
              </span>
            </li>
          </ul>
        </section>
      </div>
    </div>
  );
}
