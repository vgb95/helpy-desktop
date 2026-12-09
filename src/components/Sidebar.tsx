import { useMemo, useState } from "react";
import {
  BarChart3,
  Building2,
  Cloud,
  Cpu,
  FilePlus2,
  FileText,
  LogOut,
  MessageCircle,
  Mic,
  Search,
  Settings2,
  Sparkles,
  Square,
  Trash2,
  Wand2,
} from "lucide-react";
import { useI18n } from "../i18n";
import type {
  AccountPlan,
  AuthSession,
  ExecutionMode,
  Meeting,
  MeetingStatus,
  ViewTab,
} from "../types";
import { HelpyMascot } from "./HelpyMascot";

interface SidebarProps {
  activeTab: ViewTab;
  onSelectTab: (tab: ViewTab) => void;
  authSession: AuthSession;
  meetings: Meeting[];
  activeMeetingId: string | null;
  status: MeetingStatus;
  isRecording: boolean;
  isDictating?: boolean;
  isBusy: boolean;
  executionMode: ExecutionMode;
  openActionItemsCount: number;
  isHighlighted?: boolean;
  onStartMeeting: (title?: string | null) => void;
  onStopMeeting: () => void;
  onStopDictation?: () => void;
  onCreateSoloNote?: (title?: string | null) => void;
  onSelectMeeting: (meetingId: string) => void;
  onDeleteMeeting: (meetingId: string) => void;
  onOpenOnboarding: () => void;
  onOpenCompanion: () => void;
  onSignOut: () => void;
}

const PLAN_BADGE_STYLES: Record<AccountPlan, string> = {
  starter:
    "border-stone-300 bg-stone-100 text-stone-700 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-300",
  pro: "border-indigo-500/40 bg-indigo-500/15 text-indigo-600 dark:text-indigo-300",
  team: "border-amber-500/40 bg-amber-500/15 text-amber-600 dark:text-amber-300",
  enterprise:
    "border-emerald-500/40 bg-emerald-500/15 text-emerald-600 dark:text-emerald-300",
};

function getInitials(name: string): string {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  if (parts.length === 0) {
    return "HU";
  }
  if (parts.length === 1) {
    return parts[0].slice(0, 2).toUpperCase();
  }
  return `${parts[0][0]}${parts[parts.length - 1][0]}`.toUpperCase();
}

function formatShortRelativeTime(
  epochSec: number,
  t: (key: string, vars?: Record<string, string | number>) => string
): string {
  const diffSec = Math.max(0, Math.floor(Date.now() / 1000) - epochSec);
  if (diffSec < 60) {
    return t("sidebar.justNow");
  }
  if (diffSec < 3600) {
    return t("sidebar.minutesAgo", { count: Math.floor(diffSec / 60) });
  }
  if (diffSec < 86400) {
    return t("sidebar.hoursAgo", { count: Math.floor(diffSec / 3600) });
  }
  return new Date(epochSec * 1000).toLocaleDateString([], {
    month: "short",
    day: "numeric",
  });
}

export function Sidebar({
  activeTab,
  onSelectTab,
  authSession,
  meetings,
  activeMeetingId,
  status,
  isRecording,
  isDictating = false,
  isBusy,
  executionMode,
  openActionItemsCount,
  isHighlighted = false,
  onStartMeeting,
  onStopMeeting,
  onStopDictation,
  onCreateSoloNote,
  onSelectMeeting,
  onDeleteMeeting,
  onOpenOnboarding,
  onOpenCompanion,
  onSignOut,
}: SidebarProps) {
  const { t } = useI18n();
  const [historyFilter, setHistoryFilter] = useState("");

  const isProcessing =
    status === "FINALIZING_TRANSCRIPT" ||
    status === "GENERATING_INSIGHTS" ||
    status === "DISPATCHING";

  const modeLabel =
    executionMode === "cloud"
      ? t("sidebar.modeCloud")
      : executionMode === "hybrid"
        ? t("sidebar.modeHybrid")
        : t("sidebar.modeLocal");

  const filteredMeetings = useMemo(() => {
    const q = historyFilter.trim().toLowerCase();
    const list = meetings ?? [];
    if (!q) {
      return list;
    }
    return list.filter((m) => {
      const titleText = (m.title ?? "").toLowerCase();
      const notesText = (m.manual_notes ?? "").toLowerCase();
      return titleText.includes(q) || notesText.includes(q);
    });
  }, [historyFilter, meetings]);

  const navItems: Array<{
    id: ViewTab;
    label: string;
    icon: typeof Mic;
    badge?: string | number | null;
  }> = [
    { id: "meeting", label: t("sidebar.navMeeting"), icon: Mic },
    {
      id: "insights",
      label: t("sidebar.navInsights"),
      icon: Sparkles,
      badge: openActionItemsCount > 0 ? openActionItemsCount : null,
    },
    { id: "analytics", label: t("sidebar.navAnalytics"), icon: BarChart3 },
    {
      id: "admin",
      label: t("sidebar.navAdmin"),
      icon: Building2,
      badge: authSession.plan === "team" ? "TEAM" : "ENT",
    },
    { id: "history", label: t("sidebar.navHistory"), icon: Settings2 },
  ];

  return (
    <aside
      aria-label={t("sidebar.navAriaLabel")}
      className={`flex w-full shrink-0 flex-col justify-between border-b border-[#E8E6E1] bg-[#FAF9F6] md:sticky md:top-0 md:h-screen md:w-64 md:border-r md:border-b-0 dark:border-zinc-800 dark:bg-zinc-950 ${
        isHighlighted ? "helpy-tour-spotlight" : ""
      }`}
    >
      {/* Top Drag Region + Brand Header (pt-10 clears macOS traffic lights) */}
      <div
        data-tauri-drag-region
        className="shrink-0 px-4 pt-10 pb-3"
      >
        <div data-tauri-drag-region className="flex items-center gap-2.5">
          <HelpyMascot
            mood={isRecording ? "listening" : isProcessing ? "thinking" : "waving"}
            size="sm"
            showGlow
          />
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-1.5">
              <span className="text-sm font-bold tracking-tight text-[#181613] dark:text-zinc-100">
                Helpy
              </span>
              <span
                className={`rounded-full border px-1.5 py-0.2 text-[10px] font-bold uppercase ${PLAN_BADGE_STYLES[authSession.plan]}`}
              >
                {authSession.plan}
              </span>
              {authSession.subscription_status === "trialing" &&
                authSession.trial_days_remaining != null && (
                  <span
                    data-testid="trial-days-badge"
                    className="rounded-full border border-amber-500/40 bg-amber-500/15 px-1.5 py-0.2 text-[10px] font-semibold text-amber-700 dark:text-amber-300"
                  >
                    {t("sidebar.trialDaysBadge", {
                      days: authSession.trial_days_remaining,
                    })}
                  </span>
                )}
            </div>
            <div
              data-testid="execution-mode-pill"
              className="mt-0.5 inline-flex items-center gap-1 text-[11px] font-medium text-[#6f6c66] dark:text-zinc-400"
            >
              {executionMode === "cloud" ? (
                <Cloud className="h-3 w-3 text-indigo-400" aria-hidden="true" />
              ) : (
                <Cpu className="h-3 w-3 text-emerald-500" aria-hidden="true" />
              )}
              <span>{t("sidebar.modeSuffix", { mode: modeLabel })}</span>
            </div>
          </div>
        </div>

        {/* Top Primary CTAs: New Meeting & New Note */}
        <div className="mt-4 space-y-2">
          {isRecording ? (
            <button
              type="button"
              disabled={isBusy}
              onClick={isDictating && onStopDictation ? onStopDictation : onStopMeeting}
              className="flex w-full items-center justify-center gap-2 rounded-xl bg-rose-600 px-3.5 py-2 text-xs font-semibold text-white shadow-xs transition hover:bg-rose-500 disabled:opacity-50"
            >
              <Square className="h-3.5 w-3.5 fill-current" aria-hidden="true" />
              {isDictating ? t("sidebar.stopDictation") : t("sidebar.stopMeeting")}
            </button>
          ) : (
            <div className="grid grid-cols-2 gap-1.5">
              <button
                type="button"
                data-testid="sidebar-new-meeting"
                disabled={isBusy || isProcessing}
                onClick={() => onStartMeeting(null)}
                className="flex items-center justify-center gap-1.5 rounded-xl bg-[#181613] px-2.5 py-2 text-xs font-semibold text-white shadow-2xs transition hover:bg-stone-800 disabled:opacity-50 dark:bg-indigo-600 dark:hover:bg-indigo-500"
              >
                <Mic className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                <span className="truncate">{t("sidebar.newMeeting")}</span>
              </button>

              {onCreateSoloNote && (
                <button
                  type="button"
                  data-testid="sidebar-new-note"
                  disabled={isRecording || isProcessing || isBusy}
                  onClick={() => onCreateSoloNote(null)}
                  className="flex items-center justify-center gap-1.5 rounded-xl border border-[#E8E6E1] bg-white px-2.5 py-2 text-xs font-semibold text-[#181613] shadow-2xs transition hover:bg-[#F2F0EB] disabled:opacity-50 dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-100 dark:hover:bg-zinc-800"
                >
                  <FilePlus2
                    className="h-3.5 w-3.5 shrink-0 text-[#0A66FF]"
                    aria-hidden="true"
                  />
                  <span className="truncate">{t("sidebar.newNote")}</span>
                </button>
              )}
            </div>
          )}
        </div>
      </div>

      {/* Scrollable Saved Notes & Meetings History */}
      <div className="flex min-h-0 flex-1 flex-col px-3 pb-2">
        <div className="mb-2 flex items-center justify-between px-1">
          <span className="text-[10px] font-semibold tracking-wider text-[#6f6c66] uppercase dark:text-zinc-500">
            {t("sidebar.historyHeading")}
          </span>
          <span className="font-mono text-[10px] text-[#6f6c66] dark:text-zinc-500">
            {filteredMeetings.length}
          </span>
        </div>

        <div className="relative mb-2">
          <Search
            className="pointer-events-none absolute top-1/2 left-2.5 h-3 w-3 -translate-y-1/2 text-[#6f6c66] dark:text-zinc-500"
            aria-hidden="true"
          />
          <input
            type="search"
            data-testid="sidebar-history-search"
            aria-label={t("sidebar.searchHistoryAria")}
            value={historyFilter}
            onChange={(e) => setHistoryFilter(e.target.value)}
            placeholder={t("sidebar.searchHistoryPlaceholder")}
            className="w-full rounded-lg border border-[#E8E6E1] bg-white py-1.5 pr-2.5 pl-7 text-[11px] text-[#181613] placeholder:text-stone-400 focus:border-[#0A66FF] focus:outline-none dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-100 dark:placeholder:text-zinc-500"
          />
        </div>

        <div
          data-testid="sidebar-history-list"
          className="min-h-[84px] flex-1 space-y-0.5 overflow-y-auto pr-0.5"
        >
          {filteredMeetings.length === 0 ? (
            <p className="px-2 py-3 text-[11px] text-[#6f6c66] dark:text-zinc-500">
              {t("sidebar.historyEmpty")}
            </p>
          ) : (
            filteredMeetings.map((m) => {
              const isNote = m.id.startsWith("note-");
              const isActive = m.id === activeMeetingId;
              const displayTitle =
                m.title?.trim() ||
                (isNote ? t("meeting.untitledNote") : t("meeting.untitledMeeting"));
              const canDelete = !(isRecording && isActive);

              return (
                <div
                  key={m.id}
                  className={`group flex items-center gap-1 rounded-lg px-1.5 py-1 transition ${
                    isActive
                      ? "bg-[#EFECE6] text-[#181613] dark:bg-zinc-800/90 dark:text-zinc-100"
                      : "text-[#57544f] hover:bg-[#F2F0EB] hover:text-[#181613] dark:text-zinc-400 dark:hover:bg-zinc-900 dark:hover:text-zinc-100"
                  }`}
                >
                  <button
                    type="button"
                    data-testid={`history-item-${m.id}`}
                    onClick={() => onSelectMeeting(m.id)}
                    className="flex min-w-0 flex-1 items-center gap-2 py-0.5 text-left"
                  >
                    {isNote ? (
                      <FileText
                        className={`h-3.5 w-3.5 shrink-0 ${
                          isActive ? "text-[#0A66FF]" : "text-[#6f6c66] dark:text-zinc-500"
                        }`}
                        aria-hidden="true"
                      />
                    ) : (
                      <Mic
                        className={`h-3.5 w-3.5 shrink-0 ${
                          isActive ? "text-[#0A66FF]" : "text-[#6f6c66] dark:text-zinc-500"
                        }`}
                        aria-hidden="true"
                      />
                    )}
                    <div className="min-w-0 flex-1">
                      <p className="truncate text-xs font-medium leading-tight">
                        {displayTitle}
                      </p>
                      <p className="truncate text-[10px] text-[#6f6c66] dark:text-zinc-500">
                        {formatShortRelativeTime(m.started_at, t)}
                      </p>
                    </div>
                  </button>

                  <button
                    type="button"
                    disabled={!canDelete}
                    aria-label={t("sidebar.deleteItemAria", { title: displayTitle })}
                    data-testid={`delete-meeting-${m.id}`}
                    onClick={(e) => {
                      e.stopPropagation();
                      onDeleteMeeting(m.id);
                    }}
                    className="shrink-0 rounded-md p-1 text-stone-400 opacity-70 transition hover:bg-rose-50 hover:text-rose-600 hover:opacity-100 disabled:opacity-30 group-hover:opacity-100 dark:text-zinc-500 dark:hover:bg-rose-500/15 dark:hover:text-rose-300"
                  >
                    <Trash2 className="h-3 w-3" aria-hidden="true" />
                  </button>
                </div>
              );
            })
          )}
        </div>
      </div>

      {/* Compact Bottom Navigation & Profile */}
      <div className="shrink-0 space-y-2 border-t border-[#E8E6E1] px-3 py-3 dark:border-zinc-800">
        <nav aria-label={t("sidebar.primaryViewsAria")} className="space-y-0.5">
          {navItems.map((item) => {
            const Icon = item.icon;
            const active = activeTab === item.id;
            return (
              <button
                key={item.id}
                type="button"
                aria-label={item.label}
                aria-current={active ? "page" : undefined}
                onClick={() => onSelectTab(item.id)}
                className={`flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-xs font-medium transition ${
                  active
                    ? "bg-[#181613] text-white dark:bg-indigo-500/20 dark:text-indigo-200 dark:ring-1 dark:ring-indigo-500/30"
                    : "text-[#57544f] hover:bg-[#F2F0EB] hover:text-[#181613] dark:text-zinc-400 dark:hover:bg-zinc-900 dark:hover:text-zinc-100"
                }`}
              >
                <span className="inline-flex items-center gap-2">
                  <Icon
                    className={`h-3.5 w-3.5 ${
                      active ? "text-white dark:text-indigo-400" : ""
                    }`}
                    aria-hidden="true"
                  />
                  <span>{item.label}</span>
                </span>
                {item.badge != null && (
                  <span
                    aria-hidden="true"
                    className={`rounded-full px-1.5 py-0.2 text-[10px] font-semibold ${
                      active
                        ? "bg-white/20 text-white"
                        : "bg-[#E8E6E1] text-[#37352f] dark:bg-zinc-800 dark:text-zinc-300"
                    }`}
                  >
                    {item.badge}
                  </span>
                )}
              </button>
            );
          })}
        </nav>

        <button
          type="button"
          onClick={onOpenCompanion}
          className="flex w-full items-center gap-2 rounded-lg border border-[#0A66FF]/25 bg-[#0A66FF]/8 px-2.5 py-1.5 text-xs font-semibold text-[#0A66FF] transition hover:bg-[#0A66FF]/15 dark:text-sky-300"
        >
          <MessageCircle className="h-3.5 w-3.5" aria-hidden="true" />
          <span>{t("sidebar.askHelpy")}</span>
        </button>

        <div className="flex items-center gap-2 rounded-xl border border-[#E8E6E1] bg-white p-2 dark:border-zinc-800 dark:bg-zinc-900/70">
          <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-[#0A66FF]/12 text-[11px] font-bold text-[#0A66FF] dark:bg-indigo-500/20 dark:text-indigo-300">
            {getInitials(authSession.display_name)}
          </div>
          <div className="min-w-0 flex-1">
            <p className="truncate text-[11px] font-semibold text-[#181613] dark:text-zinc-100">
              {authSession.display_name}
            </p>
            <p className="truncate text-[10px] text-[#6f6c66] dark:text-zinc-400">
              {authSession.organization}
            </p>
          </div>
        </div>

        <div className="grid grid-cols-2 gap-1.5">
          <button
            type="button"
            onClick={onOpenOnboarding}
            className="inline-flex items-center justify-center gap-1 rounded-lg border border-[#E8E6E1] bg-white px-2 py-1 text-[11px] font-medium text-[#37352f] hover:bg-[#F2F0EB] dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800"
          >
            <Wand2 className="h-3 w-3 text-[#0A66FF]" aria-hidden="true" />
            {t("sidebar.wizard")}
          </button>
          <button
            type="button"
            onClick={onSignOut}
            className="inline-flex items-center justify-center gap-1 rounded-lg border border-[#E8E6E1] bg-white px-2 py-1 text-[11px] font-medium text-[#37352f] hover:bg-rose-50 hover:text-rose-600 dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-rose-500/10 dark:hover:text-rose-300"
          >
            <LogOut className="h-3 w-3" aria-hidden="true" />
            {t("sidebar.signOut")}
          </button>
        </div>
      </div>
    </aside>
  );
}
