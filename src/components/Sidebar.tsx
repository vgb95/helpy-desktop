import {
  BarChart3,
  Building2,
  Cloud,
  Cpu,
  FilePlus2,
  LogOut,
  MessageCircle,
  Mic,
  Play,
  Settings2,
  Sparkles,
  Square,
  Wand2,
} from "lucide-react";
import { useI18n } from "../i18n";
import type {
  AccountPlan,
  AuthSession,
  ExecutionMode,
  MeetingStatus,
  ViewTab,
} from "../types";
import { HelpyMascot } from "./HelpyMascot";

interface SidebarProps {
  activeTab: ViewTab;
  onSelectTab: (tab: ViewTab) => void;
  authSession: AuthSession;
  status: MeetingStatus;
  isRecording: boolean;
  isDictating?: boolean;
  isSimulating: boolean;
  isBusy: boolean;
  executionMode: ExecutionMode;
  openActionItemsCount: number;
  isHighlighted?: boolean;
  onStartMeeting: (title?: string | null) => void;
  onStopMeeting: () => void;
  onStopDictation?: () => void;
  onCreateSoloNote?: (title?: string | null) => void;
  onSimulateMeeting: () => void;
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

export function Sidebar({
  activeTab,
  onSelectTab,
  authSession,
  status,
  isRecording,
  isDictating = false,
  isSimulating,
  isBusy,
  executionMode,
  openActionItemsCount,
  isHighlighted = false,
  onStartMeeting,
  onStopMeeting,
  onStopDictation,
  onCreateSoloNote,
  onSimulateMeeting,
  onOpenOnboarding,
  onOpenCompanion,
  onSignOut,
}: SidebarProps) {
  const { t } = useI18n();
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
      className={`flex w-full shrink-0 flex-col justify-between border-b border-[#E8E6E1] bg-white/95 p-5 backdrop-blur md:sticky md:top-0 md:h-screen md:w-64 md:border-r md:border-b-0 dark:border-zinc-800 dark:bg-zinc-950/95 ${
        isHighlighted ? "helpy-tour-spotlight" : ""
      }`}
    >
      <div className="space-y-5">
        {/* Brand Header */}
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-3">
            <HelpyMascot
              mood={isRecording ? "listening" : isProcessing ? "thinking" : "waving"}
              size="md"
              showGlow
            />
            <div>
              <div className="flex flex-wrap items-center gap-1.5">
                <span className="text-sm font-bold tracking-tight text-stone-900 dark:text-zinc-100">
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
                className="mt-0.5 inline-flex items-center gap-1 text-[11px] font-medium text-stone-500 dark:text-zinc-400"
              >
                {executionMode === "cloud" ? (
                  <Cloud className="h-3 w-3 text-indigo-400" aria-hidden="true" />
                ) : (
                  <Cpu className="h-3 w-3 text-emerald-400" aria-hidden="true" />
                )}
                <span>{t("sidebar.modeSuffix", { mode: modeLabel })}</span>
              </div>
            </div>
          </div>
        </div>

        {/* Primary Capture & Simulation CTAs */}
        <div className="space-y-2.5">
          {isRecording ? (
            <button
              type="button"
              disabled={isBusy}
              onClick={isDictating && onStopDictation ? onStopDictation : onStopMeeting}
              className="flex w-full items-center justify-center gap-2 rounded-full bg-rose-600 px-4 py-2.5 text-xs font-semibold text-white shadow-sm transition hover:bg-rose-500 disabled:opacity-50"
            >
              <Square className="h-3.5 w-3.5 fill-current" aria-hidden="true" />
              {isDictating ? t("sidebar.stopDictation") : t("sidebar.stopMeeting")}
            </button>
          ) : (
            <button
              type="button"
              disabled={isBusy || isProcessing || isSimulating}
              onClick={() => onStartMeeting(null)}
              className="flex w-full items-center justify-center gap-2 rounded-full bg-[#181613] px-4 py-2.5 text-xs font-semibold text-white shadow-sm transition hover:-translate-y-0.5 hover:bg-stone-800 disabled:opacity-50 dark:bg-indigo-600 dark:hover:bg-indigo-500"
            >
              <Mic className="h-3.5 w-3.5" aria-hidden="true" />
              {t("sidebar.startMeeting")}
            </button>
          )}

          {onCreateSoloNote && (
            <button
              type="button"
              disabled={isRecording || isProcessing || isSimulating || isBusy}
              onClick={() => onCreateSoloNote(null)}
              className="flex w-full items-center justify-center gap-1.5 rounded-full border border-[#E8E6E1] bg-[#FAF9F6] px-3.5 py-2 text-xs font-semibold text-[#181613] transition hover:bg-[#F2F0EB] disabled:opacity-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-200 dark:hover:bg-zinc-800"
            >
              <FilePlus2 className="h-3.5 w-3.5 text-[#0A66FF]" aria-hidden="true" />
              {t("sidebar.newSoloNote")}
            </button>
          )}

          <button
            type="button"
            disabled={isRecording || isProcessing || isSimulating || isBusy}
            onClick={onSimulateMeeting}
            className="flex w-full items-center justify-center gap-1.5 rounded-full border border-emerald-500/30 bg-emerald-500/8 px-3.5 py-2 text-xs font-semibold text-emerald-700 transition hover:bg-emerald-500/15 disabled:opacity-50 dark:text-emerald-300"
          >
            <Play className="h-3.5 w-3.5" aria-hidden="true" />
            {isSimulating ? t("sidebar.simulatingCall") : t("sidebar.simulateCall")}
          </button>
        </div>

        {/* Primary Navigation */}
        <nav aria-label={t("sidebar.primaryViewsAria")} className="space-y-1">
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
                className={`flex w-full items-center justify-between rounded-xl px-3 py-2 text-xs font-medium transition ${
                  active
                    ? "bg-[#181613] text-white shadow-xs dark:bg-indigo-500/15 dark:text-indigo-200 dark:ring-1 dark:ring-indigo-500/30"
                    : "text-[#57544f] hover:bg-[#f2f1ed] hover:text-[#181613] dark:text-zinc-400 dark:hover:bg-zinc-900 dark:hover:text-zinc-100"
                }`}
              >
                <span className="inline-flex items-center gap-2.5">
                  <Icon
                    className={`h-4 w-4 ${
                      active ? "text-white dark:text-indigo-400" : ""
                    }`}
                    aria-hidden="true"
                  />
                  <span>{item.label}</span>
                </span>
                {item.badge != null && (
                  <span
                    aria-hidden="true"
                    className="rounded-full bg-stone-200/80 px-1.5 py-0.5 text-[10px] font-semibold text-stone-700 dark:bg-zinc-800 dark:text-zinc-300"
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
          className="flex w-full items-center gap-2.5 rounded-xl border border-[#0A66FF]/30 bg-[#0A66FF]/10 px-3 py-2 text-xs font-semibold text-[#0A66FF] transition hover:bg-[#0A66FF]/15 dark:text-sky-300"
        >
          <MessageCircle className="h-4 w-4" aria-hidden="true" />
          <span>{t("sidebar.askHelpy")}</span>
        </button>
      </div>

      {/* Bottom User Profile Card */}
      <div className="mt-5 space-y-2 border-t border-stone-200 pt-4 dark:border-zinc-800">
        <div className="flex items-center gap-2.5 rounded-xl border border-stone-200 bg-stone-50/80 p-2.5 dark:border-zinc-800 dark:bg-zinc-900/70">
          <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-indigo-500/20 text-xs font-bold text-indigo-600 dark:text-indigo-300">
            {getInitials(authSession.display_name)}
          </div>
          <div className="min-w-0 flex-1">
            <p className="truncate text-xs font-semibold text-stone-900 dark:text-zinc-100">
              {authSession.display_name}
            </p>
            <p className="truncate text-[11px] text-stone-500 dark:text-zinc-400">
              {authSession.email}
            </p>
            <p className="truncate text-[10px] text-stone-400 dark:text-zinc-500">
              {authSession.organization}
            </p>
          </div>
        </div>

        <div className="grid grid-cols-2 gap-1.5">
          <button
            type="button"
            onClick={onOpenOnboarding}
            className="inline-flex items-center justify-center gap-1 rounded-lg border border-stone-200 bg-white px-2 py-1.5 text-[11px] font-medium text-stone-700 hover:bg-stone-50 dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800"
          >
            <Wand2 className="h-3 w-3 text-indigo-400" aria-hidden="true" />
            {t("sidebar.wizard")}
          </button>
          <button
            type="button"
            onClick={onSignOut}
            className="inline-flex items-center justify-center gap-1 rounded-lg border border-stone-200 bg-white px-2 py-1.5 text-[11px] font-medium text-stone-700 hover:bg-rose-50 hover:text-rose-600 dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-rose-500/10 dark:hover:text-rose-300"
          >
            <LogOut className="h-3 w-3" aria-hidden="true" />
            {t("sidebar.signOut")}
          </button>
        </div>
      </div>
    </aside>
  );
}
