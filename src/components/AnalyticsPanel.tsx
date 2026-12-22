import { useMemo, useState } from "react";
import { BarChart3, CheckCircle2, Copy, FolderKanban, ShieldCheck, Tag } from "lucide-react";
import { useI18n } from "../i18n";
import type { WorkspaceAnalytics } from "../types";
import { formatHumanDuration, lastNLocalDateKeys } from "../utils/format";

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
  const [exportError, setExportError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [chartMetric, setChartMetric] = useState<"minutes" | "meetings">("minutes");

  const handleExport = async () => {
    setExporting(true);
    setCopied(false);
    setExportError(null);
    try {
      const jsonStr = await onExportTelemetry();
      setTelemetryPreview(jsonStr);
    } catch (err) {
      setExportError(err instanceof Error ? err.message : String(err));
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

  const recentDays = useMemo(() => {
    const dayMap = new Map(
      (analytics?.meetings_by_day ?? []).map((entry) => [entry.date, entry])
    );
    return lastNLocalDateKeys(14).map(
      (date) =>
        dayMap.get(date) ?? {
          date,
          meeting_count: 0,
          total_minutes: 0,
        }
    );
  }, [analytics?.meetings_by_day]);
  const hasAnyActivity = recentDays.some(
    (day) => day.meeting_count > 0 || day.total_minutes > 0
  );
  const maxDayMetric = Math.max(
    1,
    ...recentDays.map((d) => (chartMetric === "minutes" ? d.total_minutes : d.meeting_count))
  );
  const perMeetingList = analytics?.per_meeting ?? [];
  const hasSpeechBalance = perMeetingList.some(
    (m) => m.me_talk_ms + m.others_talk_ms > 0
  );
  const hasActionsData = perMeetingList.some((m) => m.action_items_total > 0);

  return (
    <section className="rounded-3xl border border-line bg-white p-6 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/80">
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

      {exportError && (
        <p className="mt-3 rounded-lg bg-red-500/10 px-3 py-2 text-xs text-red-600 dark:text-red-300">
          {exportError}
        </p>
      )}

      <div className="mt-5 grid gap-4 sm:grid-cols-5">
        <div className="rounded-2xl border border-line bg-paper p-4 dark:border-zinc-800 dark:bg-zinc-950/60">
          <p className="text-[11px] font-medium text-stone-500 dark:text-zinc-400">
            {t("analytics.totalMeetings")}
          </p>
          <p className="mt-1 font-mono text-lg font-semibold text-stone-900 dark:text-zinc-100">
            {analytics?.total_meetings ?? 0}
          </p>
        </div>
        <div className="rounded-xl border border-line bg-stone-50 p-3 dark:border-zinc-800 dark:bg-zinc-950/60">
          <p className="text-[11px] font-medium text-stone-500 dark:text-zinc-400">
            {t("analytics.totalCallMinutes")}
          </p>
          <p className="mt-1 font-mono text-lg font-semibold text-stone-900 dark:text-zinc-100">
            {(analytics?.total_call_minutes ?? 0).toFixed(1)}m
          </p>
        </div>
        <div className="rounded-xl border border-line bg-stone-50 p-3 dark:border-zinc-800 dark:bg-zinc-950/60">
          <p className="text-[11px] font-medium text-stone-500 dark:text-zinc-400">
            {t("analytics.avgTalkRatio")}
          </p>
          <p className="mt-1 font-mono text-lg font-semibold text-indigo-600 dark:text-indigo-400">
            {hasSpeechBalance || (analytics?.avg_talk_to_listen_ratio ?? 0) > 0
              ? `${Math.round((analytics?.avg_talk_to_listen_ratio ?? 0) * 100)}%`
              : t("analytics.noDataValue")}
          </p>
        </div>
        <div className="rounded-xl border border-line bg-stone-50 p-3 dark:border-zinc-800 dark:bg-zinc-950/60">
          <p className="text-[11px] font-medium text-stone-500 dark:text-zinc-400">
            {t("analytics.actionCompletion")}
          </p>
          <p className="mt-1 font-mono text-lg font-semibold text-emerald-600 dark:text-emerald-400">
            {hasActionsData || (analytics?.action_completion_rate ?? 0) > 0
              ? `${Math.round((analytics?.action_completion_rate ?? 0) * 100)}%`
              : t("analytics.noDataValue")}
          </p>
        </div>
        <div className="rounded-xl border border-line bg-stone-50 p-3 dark:border-zinc-800 dark:bg-zinc-950/60">
          <p className="text-[11px] font-medium text-stone-500 dark:text-zinc-400">
            {t("analytics.avgFollowUpSpeed")}
          </p>
          <p className="mt-1 font-mono text-lg font-semibold text-amber-600 dark:text-amber-400">
            {analytics?.avg_speed_to_follow_up_seconds != null
              ? formatHumanDuration(analytics.avg_speed_to_follow_up_seconds)
              : t("analytics.noDataValue")}
          </p>
        </div>
      </div>

      <div className="mt-4 grid gap-4 lg:grid-cols-2">
        <div className="rounded-xl border border-line bg-stone-50 p-3.5 dark:border-zinc-800 dark:bg-zinc-950/60">
          <div className="flex items-center justify-between gap-2">
            <p className="text-xs font-semibold text-stone-800 dark:text-zinc-200">
              {t("analytics.volume14Day")}
            </p>
            <div className="inline-flex rounded-full border border-stone-200 bg-white p-0.5 dark:border-zinc-700 dark:bg-zinc-900">
              <button
                type="button"
                aria-pressed={chartMetric === "minutes"}
                onClick={() => setChartMetric("minutes")}
                className={`rounded-full px-2 py-0.5 text-[10px] font-semibold transition ${
                  chartMetric === "minutes"
                    ? "bg-indigo-600 text-white"
                    : "text-stone-600 dark:text-zinc-400"
                }`}
              >
                {t("analytics.metricMinutes")}
              </button>
              <button
                type="button"
                aria-pressed={chartMetric === "meetings"}
                onClick={() => setChartMetric("meetings")}
                className={`rounded-full px-2 py-0.5 text-[10px] font-semibold transition ${
                  chartMetric === "meetings"
                    ? "bg-indigo-600 text-white"
                    : "text-stone-600 dark:text-zinc-400"
                }`}
              >
                {t("analytics.metricMeetings")}
              </button>
            </div>
          </div>
          {!hasAnyActivity ? (
            <p className="mt-3 text-xs text-stone-500 dark:text-zinc-400">
              {t("analytics.emptyDays")}
            </p>
          ) : (
            <div className="mt-3 flex h-24 items-end gap-1.5">
              {recentDays.map((day, idx) => {
                const value =
                  chartMetric === "minutes" ? day.total_minutes : day.meeting_count;
                const heightPct =
                  value <= 0 ? 0 : Math.max(8, Math.round((value / maxDayMetric) * 100));
                return (
                  <div
                    key={day.date}
                    className="flex flex-1 flex-col items-center gap-1"
                    title={`${day.date}: ${t("analytics.callsSuffix", { count: day.meeting_count })} (${day.total_minutes.toFixed(1)} min)`}
                  >
                    <div className="flex h-16 w-full items-end justify-center">
                      {heightPct > 0 ? (
                        <div
                          className="w-full max-w-5 rounded-t bg-indigo-500/80 transition-all"
                          style={{ height: `${heightPct}%` }}
                        />
                      ) : (
                        <div className="h-[2px] w-full max-w-5 rounded bg-stone-200 dark:bg-zinc-800" />
                      )}
                    </div>
                    <span className="font-mono text-[9px] text-stone-500 dark:text-zinc-400">
                      {idx % 2 === 0 ? day.date.slice(5) : ""}
                    </span>
                  </div>
                );
              })}
            </div>
          )}
        </div>

        <div className="rounded-xl border border-line bg-stone-50 p-3.5 dark:border-zinc-800 dark:bg-zinc-950/60">
          <div className="flex items-center gap-1.5">
            <Tag className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
            <label
              htmlFor="analytics-keyword-trackers"
              className="text-xs font-semibold text-stone-800 dark:text-zinc-200"
            >
              {t("analytics.keywordTrackers")}
            </label>
          </div>
          <form
            onSubmit={(e) => {
              e.preventDefault();
              onApplyTrackers();
            }}
            className="mt-2 flex gap-2"
          >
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
              type="submit"
              className="rounded-lg bg-stone-900 px-3 py-1.5 text-xs font-medium text-white hover:bg-stone-800 dark:bg-zinc-800 dark:hover:bg-zinc-700"
            >
              {t("analytics.updateTrackers")}
            </button>
          </form>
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
        className="mt-4 rounded-xl border border-line bg-stone-50 p-3.5 dark:border-zinc-800 dark:bg-zinc-950/60"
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
