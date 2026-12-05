import {
  Activity,
  Building2,
  CheckCircle2,
  Clock,
  Lock,
  PhoneCall,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  Tag,
  Users,
} from "lucide-react";
import type { AuthSession, TeamAdminOverview } from "../types";

interface AdminConsoleViewProps {
  authSession: AuthSession;
  overview: TeamAdminOverview | null;
  trackerInput: string;
  isLoading: boolean;
  onChangeTrackerInput: (val: string) => void;
  onRefreshOverview: () => void;
  onSwitchToAdmin: () => Promise<void>;
}

export function AdminConsoleView({
  authSession,
  overview,
  trackerInput,
  isLoading,
  onChangeTrackerInput,
  onRefreshOverview,
  onSwitchToAdmin,
}: AdminConsoleViewProps) {
  const isMemberTier = authSession.role === "member";
  const teamTalkPct = Math.round((overview?.team_avg_talk_to_listen_ratio ?? 0) * 100);
  const teamActionPct = Math.round((overview?.team_action_completion_rate ?? 0) * 100);
  const followUpAvg =
    overview?.team_avg_speed_to_follow_up_seconds != null
      ? `${Math.round(overview.team_avg_speed_to_follow_up_seconds)}s`
      : "N/A";

  const maxTrackerHits = Math.max(
    1,
    ...(overview?.team_tracker_hits ?? []).map((h) => h.match_count)
  );

  return (
    <div className="space-y-5">
      {/* Top Organization & Tier 1 Privacy Banner */}
      <section className="rounded-2xl border border-stone-200 bg-white p-5 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
        <div className="flex flex-wrap items-start justify-between gap-4">
          <div className="flex items-start gap-3.5">
            <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl bg-emerald-500/15 text-emerald-500">
              <Building2 className="h-5 w-5" aria-hidden="true" />
            </div>
            <div>
              <div className="flex flex-wrap items-center gap-2">
                <h2 className="text-lg font-semibold tracking-tight text-stone-900 dark:text-zinc-100">
                  {overview?.organization ?? authSession.organization} · Team Admin Console
                </h2>
                <span className="rounded-full border border-indigo-500/30 bg-indigo-500/10 px-2.5 py-0.5 text-[11px] font-bold uppercase text-indigo-600 dark:text-indigo-300">
                  {(overview?.plan ?? authSession.plan).toUpperCase()}
                </span>
                <span className="rounded-full border border-stone-200 bg-stone-100 px-2.5 py-0.5 text-[11px] font-medium capitalize text-stone-700 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-300">
                  Role: {authSession.role}
                </span>
              </div>
              <div className="mt-2 inline-flex items-center gap-1.5 rounded-full border border-emerald-500/30 bg-emerald-500/10 px-3 py-1 text-xs font-medium text-emerald-700 dark:text-emerald-300">
                <ShieldCheck className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                <span>
                  {overview?.privacy_tier ??
                    "Tier 1 · Edge Metrics Only (No Raw Audio/Transcripts Synced)"}
                </span>
              </div>
            </div>
          </div>

          <button
            type="button"
            disabled={isLoading}
            onClick={onRefreshOverview}
            className="inline-flex items-center gap-1.5 rounded-lg border border-stone-300 bg-white px-3 py-1.5 text-xs font-medium text-stone-700 hover:bg-stone-50 disabled:opacity-50 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-200 dark:hover:bg-zinc-800"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${isLoading ? "animate-spin" : ""}`} aria-hidden="true" />
            Refresh Telemetry
          </button>
        </div>

        {isMemberTier && (
          <div className="mt-4 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-amber-500/30 bg-amber-500/10 px-4 py-3 text-xs text-amber-800 dark:text-amber-200">
            <div className="flex items-center gap-2">
              <Sparkles className="h-4 w-4 shrink-0 text-amber-500" aria-hidden="true" />
              <span>
                You are previewing the Team Admin Console from a <strong>{authSession.plan}</strong>{" "}
                member account. Switch to the Enterprise Team Admin demo persona to manage org governance.
              </span>
            </div>
            <button
              type="button"
              onClick={() => void onSwitchToAdmin()}
              className="rounded-lg bg-amber-500 px-3 py-1.5 text-xs font-semibold text-zinc-950 hover:bg-amber-400"
            >
              Switch to Team Admin
            </button>
          </div>
        )}
      </section>

      {/* 4 Team KPI Cards */}
      <section className="grid gap-3.5 sm:grid-cols-2 lg:grid-cols-4">
        <div className="rounded-2xl border border-stone-200 bg-white p-4 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-stone-500 dark:text-zinc-400">
              Team Total Calls
            </span>
            <PhoneCall className="h-4 w-4 text-indigo-400" aria-hidden="true" />
          </div>
          <p className="mt-2 font-mono text-2xl font-bold text-stone-900 dark:text-zinc-100">
            {overview?.team_total_meetings ?? 0}
          </p>
          <p className="mt-1 text-[11px] text-stone-500 dark:text-zinc-400">
            Across {overview?.members.length ?? 4} active seats
          </p>
        </div>

        <div className="rounded-2xl border border-stone-200 bg-white p-4 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-stone-500 dark:text-zinc-400">
              Team Call Minutes
            </span>
            <Clock className="h-4 w-4 text-emerald-400" aria-hidden="true" />
          </div>
          <p className="mt-2 font-mono text-2xl font-bold text-stone-900 dark:text-zinc-100">
            {(overview?.team_total_call_minutes ?? 0).toFixed(1)}m
          </p>
          <p className="mt-1 text-[11px] text-stone-500 dark:text-zinc-400">
            100% locally metered
          </p>
        </div>

        <div className="rounded-2xl border border-stone-200 bg-white p-4 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-stone-500 dark:text-zinc-400">
              Team Avg Talk Ratio
            </span>
            <Activity className="h-4 w-4 text-indigo-400" aria-hidden="true" />
          </div>
          <p className="mt-2 font-mono text-2xl font-bold text-indigo-600 dark:text-indigo-400">
            {teamTalkPct}% / {100 - teamTalkPct}%
          </p>
          <p className="mt-1 text-[11px] text-stone-500 dark:text-zinc-400">
            Me vs Others speaking balance
          </p>
        </div>

        <div className="rounded-2xl border border-stone-200 bg-white p-4 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-stone-500 dark:text-zinc-400">
              Action Completion &amp; SLA
            </span>
            <CheckCircle2 className="h-4 w-4 text-emerald-400" aria-hidden="true" />
          </div>
          <p className="mt-2 font-mono text-2xl font-bold text-emerald-600 dark:text-emerald-400">
            {teamActionPct}%{" "}
            <span className="text-sm font-semibold text-amber-500">· {followUpAvg}</span>
          </p>
          <p className="mt-1 text-[11px] text-stone-500 dark:text-zinc-400">
            Avg follow-up dispatch speed
          </p>
        </div>
      </section>

      {/* Per-Rep Conversation Dynamics & Execution Leaderboard */}
      <section className="rounded-2xl border border-stone-200 bg-white p-5 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Users className="h-4 w-4 text-indigo-400" aria-hidden="true" />
            <div>
              <h3 className="text-sm font-semibold text-stone-900 dark:text-zinc-100">
                Per-Rep Conversation Dynamics &amp; Execution Leaderboard
              </h3>
              <p className="text-xs text-stone-500 dark:text-zinc-400">
                Live local seat telemetry alongside anonymized peer benchmarks.
              </p>
            </div>
          </div>
        </div>

        <div className="mt-4 overflow-x-auto">
          <table className="w-full border-collapse text-left text-xs">
            <thead>
              <tr className="border-b border-stone-200 text-[11px] font-semibold tracking-wide text-stone-500 uppercase dark:border-zinc-800 dark:text-zinc-400">
                <th className="py-2.5 pr-4">Seat / Representative</th>
                <th className="px-3 py-2.5">Calls</th>
                <th className="px-3 py-2.5">Minutes</th>
                <th className="px-3 py-2.5">Talk-to-Listen</th>
                <th className="px-3 py-2.5">Action Completion</th>
                <th className="pl-3 py-2.5 text-right">Follow-Up SLA</th>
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
                            You (Live Local)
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
                            style={{ width: `${Math.max(4, talkPct)}%` }}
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
                        ? `${Math.round(member.avg_speed_to_follow_up_seconds)}s`
                        : "Pending"}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      </section>

      {/* Tracker Hit Matrix & Enterprise Governance Strip */}
      <div className="grid gap-4 lg:grid-cols-12">
        <section className="rounded-2xl border border-stone-200 bg-white p-5 shadow-xs lg:col-span-7 dark:border-zinc-800 dark:bg-zinc-900/85">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <Tag className="h-4 w-4 text-amber-400" aria-hidden="true" />
              <h3 className="text-sm font-semibold text-stone-900 dark:text-zinc-100">
                Team Keyword Tracker Hit Matrix
              </h3>
            </div>
            <div className="flex items-center gap-2">
              <input
                type="text"
                aria-label="Team Tracker Keywords"
                value={trackerInput}
                onChange={(e) => onChangeTrackerInput(e.target.value)}
                className="w-48 rounded-lg border border-stone-200 bg-stone-50 px-2.5 py-1 text-xs text-stone-900 focus:border-indigo-500 focus:outline-none dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
              />
              <button
                type="button"
                onClick={onRefreshOverview}
                className="rounded-lg bg-stone-900 px-2.5 py-1 text-xs font-medium text-white hover:bg-stone-800 dark:bg-zinc-800 dark:hover:bg-zinc-700"
              >
                Apply
              </button>
            </div>
          </div>

          <div className="mt-4 space-y-2.5">
            {(overview?.team_tracker_hits ?? []).map((hit) => {
              const pct = Math.max(8, Math.round((hit.match_count / maxTrackerHits) * 100));
              return (
                <div key={hit.keyword} className="space-y-1">
                  <div className="flex items-center justify-between text-xs">
                    <span className="font-medium text-stone-800 dark:text-zinc-200">
                      {hit.keyword}
                    </span>
                    <span className="font-mono text-indigo-600 dark:text-indigo-300">
                      {hit.match_count} hits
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
              Enterprise Governance Policy
            </h3>
          </div>
          <p className="mt-1 text-xs text-stone-500 dark:text-zinc-400">
            Enforced locally across organization devices via signed policy profile.
          </p>

          <ul className="mt-4 space-y-2.5 text-xs">
            <li className="flex items-center justify-between rounded-xl border border-stone-200 bg-stone-50 px-3 py-2.5 dark:border-zinc-800 dark:bg-zinc-950/60">
              <span className="font-medium text-stone-800 dark:text-zinc-200">
                MDM Local-Only Lock
              </span>
              <span className="rounded-full bg-emerald-500/15 px-2 py-0.5 text-[11px] font-semibold text-emerald-600 dark:text-emerald-300">
                Enabled (Audio On-Device)
              </span>
            </li>
            <li className="flex items-center justify-between rounded-xl border border-stone-200 bg-stone-50 px-3 py-2.5 dark:border-zinc-800 dark:bg-zinc-950/60">
              <span className="font-medium text-stone-800 dark:text-zinc-200">
                GDPR Recording Consent Notice
              </span>
              <span className="rounded-full bg-emerald-500/15 px-2 py-0.5 text-[11px] font-semibold text-emerald-600 dark:text-emerald-300">
                Verified Active
              </span>
            </li>
            <li className="flex items-center justify-between rounded-xl border border-stone-200 bg-stone-50 px-3 py-2.5 dark:border-zinc-800 dark:bg-zinc-950/60">
              <span className="font-medium text-stone-800 dark:text-zinc-200">
                SSO / SAML Enforcement
              </span>
              <span className="rounded-full bg-indigo-500/15 px-2 py-0.5 text-[11px] font-semibold text-indigo-600 dark:text-indigo-300">
                {authSession.plan === "enterprise" ? "Active (SAML Ready)" : "Enterprise Tier"}
              </span>
            </li>
          </ul>
        </section>
      </div>
    </div>
  );
}
