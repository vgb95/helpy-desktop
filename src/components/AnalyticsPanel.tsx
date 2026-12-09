import { useState } from "react";
import { BarChart3, CheckCircle2, Copy, FolderKanban, ShieldCheck, Tag } from "lucide-react";
import { useI18n } from "../i18n";
import type { WorkspaceAnalytics } from "../types";

interface AnalyticsPanelProps {
  analytics: WorkspaceAnalytics | null;
  trackerInput: string;
  onChangeTrackerInput: (val: string) => void;
  onApplyTrackers: () => void;
  onExportTelemetry: () => Promise<string>;
}

export function AnalyticsPanel({
  analytics,
  trackerInput,
  onChangeTrackerInput,
  onApplyTrackers,
  onExportTelemetry,
}: AnalyticsPanelProps) {
  const { t } = useI18n();
  const [telemetryPreview, setTelemetryPreview] = useState<string | null>(null);
  const [exporting, setExporting] = useState(false);
  const [copied, setCopied] = useState(false);

  const handleExport = async () => {
    setExporting(true);
    setCopied(false);
    try {
      const jsonStr = await onExportTelemetry();
      setTelemetryPreview(jsonStr);
    } finally {
      setExporting(false);
    }
  };

  const handleCopy = async () => {
    if (!telemetryPreview || !navigator.clipboard) {
      return;
    }
    await navigator.clipboard.writeText(telemetryPreview);
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1500);
  };

  const recentDays = (analytics?.meetings_by_day ?? []).slice(-14);
  const maxDayMinutes = Math.max(
    1,
    ...recentDays.map((d) => Math.max(d.total_minutes, d.meeting_count))
  );

  return (
    <section className="rounded-3xl border border-[#E8E6E1] bg-white p-6 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/80">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <BarChart3 className="h-4 w-4 text-indigo-500" aria-hidden="true" />
          <div>
            <h2 className="text-base font-semibold text-stone-900 dark:text-zinc-100">
              {t("analytics.title")}
            </h2>
            <p className="text-xs text-stone-500 dark:text-zinc-400">
              {t("analytics.subtitle")}
            </p>
          </div>
        </div>
        <button
          type="button"
          disabled={exporting}
          onClick={() => void handleExport()}
          className="inline-flex items-center gap-1.5 rounded-lg border border-indigo-500/40 bg-indigo-500/10 px-3 py-1.5 text-xs font-semibold text-indigo-600 hover:bg-indigo-500/20 disabled:opacity-50 dark:text-indigo-300"
        >
          <ShieldCheck className="h-3.5 w-3.5" aria-hidden="true" />
          {exporting ? t("analytics.exporting") : t("analytics.exportButton")}
        </button>
      </div>

      <div className="mt-5 grid gap-4 sm:grid-cols-5">
        <div className="rounded-2xl border border-[#E8E6E1] bg-[#FAF9F6] p-4 dark:border-zinc-800 dark:bg-zinc-950/60">
          <p className="text-[11px] font-medium text-stone-500 dark:text-zinc-400">
            {t("analytics.totalMeetings")}
          </p>
          <p className="mt-1 font-mono text-lg font-semibold text-stone-900 dark:text-zinc-100">
            {analytics?.total_meetings ?? 0}
          </p>
        </div>
        <div className="rounded-xl border border-stone-200 bg-stone-50 p-3 dark:border-zinc-800 dark:bg-zinc-950/60">
          <p className="text-[11px] font-medium text-stone-500 dark:text-zinc-400">
            {t("analytics.totalCallMinutes")}
          </p>
          <p className="mt-1 font-mono text-lg font-semibold text-stone-900 dark:text-zinc-100">
            {(analytics?.total_call_minutes ?? 0).toFixed(1)}m
          </p>
        </div>
        <div className="rounded-xl border border-stone-200 bg-stone-50 p-3 dark:border-zinc-800 dark:bg-zinc-950/60">
          <p className="text-[11px] font-medium text-stone-500 dark:text-zinc-400">
            {t("analytics.avgTalkRatio")}
          </p>
          <p className="mt-1 font-mono text-lg font-semibold text-indigo-600 dark:text-indigo-400">
            {Math.round((analytics?.avg_talk_to_listen_ratio ?? 0) * 100)}%
          </p>
        </div>
        <div className="rounded-xl border border-stone-200 bg-stone-50 p-3 dark:border-zinc-800 dark:bg-zinc-950/60">
          <p className="text-[11px] font-medium text-stone-500 dark:text-zinc-400">
            {t("analytics.actionCompletion")}
          </p>
          <p className="mt-1 font-mono text-lg font-semibold text-emerald-600 dark:text-emerald-400">
            {Math.round((analytics?.action_completion_rate ?? 0) * 100)}%
          </p>
        </div>
        <div className="rounded-xl border border-stone-200 bg-stone-50 p-3 dark:border-zinc-800 dark:bg-zinc-950/60">
          <p className="text-[11px] font-medium text-stone-500 dark:text-zinc-400">
            {t("analytics.avgFollowUpSpeed")}
          </p>
          <p className="mt-1 font-mono text-lg font-semibold text-amber-600 dark:text-amber-400">
            {analytics?.avg_speed_to_follow_up_seconds != null
              ? `${Math.round(analytics.avg_speed_to_follow_up_seconds)}s`
              : "N/A"}
          </p>
        </div>
      </div>

      <div className="mt-4 grid gap-4 lg:grid-cols-2">
        <div className="rounded-xl border border-stone-200 bg-stone-50 p-3.5 dark:border-zinc-800 dark:bg-zinc-950/60">
          <p className="text-xs font-semibold text-stone-800 dark:text-zinc-200">
            {t("analytics.volume14Day")}
          </p>
          {recentDays.length === 0 ? (
            <p className="mt-3 text-xs text-stone-500 dark:text-zinc-400">
              {t("analytics.emptyDays")}
            </p>
          ) : (
            <div className="mt-3 flex h-24 items-end gap-2">
              {recentDays.map((day) => {
                const value = Math.max(day.total_minutes, day.meeting_count);
                const heightPct = Math.max(12, Math.round((value / maxDayMinutes) * 100));
                return (
                  <div
                    key={day.date}
                    className="flex flex-1 flex-col items-center gap-1"
                    title={`${day.date}: ${day.meeting_count} meetings (${day.total_minutes.toFixed(1)} min)`}
                  >
                    <div className="flex h-16 w-full items-end justify-center">
                      <div
                        className="w-full max-w-6 rounded-t bg-indigo-500/80 transition-all"
                        style={{ height: `${heightPct}%` }}
                      />
                    </div>
                    <span className="font-mono text-[10px] text-stone-500 dark:text-zinc-400">
                      {day.date.slice(5)}
                    </span>
                  </div>
                );
              })}
            </div>
          )}
        </div>

        <div className="rounded-xl border border-stone-200 bg-stone-50 p-3.5 dark:border-zinc-800 dark:bg-zinc-950/60">
          <div className="flex items-center gap-1.5">
            <Tag className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
            <label
              htmlFor="analytics-keyword-trackers"
              className="text-xs font-semibold text-stone-800 dark:text-zinc-200"
            >
              {t("analytics.keywordTrackers")}
            </label>
          </div>
          <div className="mt-2 flex gap-2">
            <input
              id="analytics-keyword-trackers"
              aria-label={t("analytics.keywordTrackers")}
              type="text"
              value={trackerInput}
              onChange={(e) => onChangeTrackerInput(e.target.value)}
              placeholder="pricing, competitor, timeline"
              className="flex-1 rounded-lg border border-stone-200 bg-white px-2.5 py-1.5 text-xs text-stone-900 focus:border-indigo-500 focus:outline-none dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
            />
            <button
              type="button"
              onClick={onApplyTrackers}
              className="rounded-lg bg-stone-900 px-3 py-1.5 text-xs font-medium text-white hover:bg-stone-800 dark:bg-zinc-800 dark:hover:bg-zinc-700"
            >
              {t("analytics.updateTrackers")}
            </button>
          </div>
          <div className="mt-3 flex flex-wrap gap-2">
            {(analytics?.tracker_hits ?? []).map((hit) => (
              <span
                key={hit.keyword}
                className="inline-flex items-center gap-1.5 rounded-full border border-stone-200 bg-white px-2.5 py-1 text-[11px] font-medium text-stone-700 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-200"
              >
                <span>{hit.keyword}</span>
                <span className="rounded-full bg-indigo-500/15 px-1.5 py-0.2 font-mono text-[10px] text-indigo-500 dark:text-indigo-300">
                  {hit.match_count}
                </span>
              </span>
            ))}
          </div>
        </div>
      </div>

      <div
        data-testid="analytics-project-rollups"
        className="mt-4 rounded-xl border border-stone-200 bg-stone-50 p-3.5 dark:border-zinc-800 dark:bg-zinc-950/60"
      >
        <div className="flex items-center gap-1.5">
          <FolderKanban className="h-3.5 w-3.5 text-emerald-500" aria-hidden="true" />
          <div>
            <p className="text-xs font-semibold text-stone-800 dark:text-zinc-200">
              {t("analytics.projectsTitle")}
            </p>
            <p className="text-[11px] text-stone-500 dark:text-zinc-400">
              {t("analytics.projectsSubtitle")}
            </p>
          </div>
        </div>
        {(analytics?.project_rollups ?? []).length === 0 ? (
          <p className="mt-2.5 text-xs text-stone-500 dark:text-zinc-400">
            {t("analytics.noProjects")}
          </p>
        ) : (
          <div className="mt-3 overflow-x-auto">
            <table className="w-full border-collapse text-left text-xs">
              <thead>
                <tr className="border-b border-stone-200 text-[11px] font-semibold tracking-wide text-stone-500 uppercase dark:border-zinc-800 dark:text-zinc-400">
                  <th className="py-2 pr-3">{t("analytics.colProject")}</th>
                  <th className="px-3 py-2">{t("analytics.colMeetings")}</th>
                  <th className="px-3 py-2">{t("analytics.colMinutes")}</th>
                  <th className="pl-3 py-2 text-right">{t("analytics.colCompletion")}</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-stone-200/70 dark:divide-zinc-800">
                {(analytics?.project_rollups ?? []).map((proj) => {
                  const pct = Math.round(proj.action_completion_rate * 100);
                  return (
                    <tr key={proj.project_name}>
                      <td className="py-2 pr-3 font-medium text-stone-800 dark:text-zinc-200">
                        {proj.project_name}
                      </td>
                      <td className="px-3 py-2 font-mono text-stone-700 dark:text-zinc-300">
                        {proj.meeting_count}
                      </td>
                      <td className="px-3 py-2 font-mono text-stone-700 dark:text-zinc-300">
                        {proj.total_minutes.toFixed(1)}m
                      </td>
                      <td className="pl-3 py-2 text-right font-mono font-semibold text-emerald-600 dark:text-emerald-400">
                        {pct}% ({proj.action_items_completed}/{proj.action_items_total})
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </div>

      {telemetryPreview && (
        <div className="mt-4 rounded-xl border border-emerald-500/30 bg-emerald-500/5 p-3.5">
          <div className="flex items-center justify-between gap-2">
            <span className="inline-flex items-center gap-1.5 text-xs font-semibold text-emerald-600 dark:text-emerald-400">
              <CheckCircle2 className="h-3.5 w-3.5" aria-hidden="true" />
              {t("analytics.telemetryPreviewTitle")}
            </span>
            <button
              type="button"
              onClick={() => void handleCopy()}
              className="inline-flex items-center gap-1 rounded-md border border-emerald-500/30 px-2 py-1 text-[11px] font-medium text-emerald-600 hover:bg-emerald-500/10 dark:text-emerald-300"
            >
              <Copy className="h-3 w-3" aria-hidden="true" />
              {copied ? t("analytics.copied") : t("analytics.copyJson")}
            </button>
          </div>
          <pre
            data-testid="telemetry-json-preview"
            className="mt-2 max-h-48 overflow-auto rounded-lg bg-stone-950 p-3 font-mono text-[11px] text-zinc-200"
          >
            {telemetryPreview}
          </pre>
        </div>
      )}
    </section>
  );
}
