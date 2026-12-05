import {
  Cloud,
  Cpu,
  Mic,
  Moon,
  PhoneCall,
  Search,
  ShieldCheck,
  Square,
  Sun,
  X,
} from "lucide-react";
import type {
  DetectedCallEvent,
  ExecutionMode,
  MeetingStatus,
  ThemeOption,
  ViewTab,
} from "../types";

interface MenuHeaderProps {
  activeTab: ViewTab;
  onSelectTab: (tab: ViewTab) => void;
  status: MeetingStatus;
  isRecording: boolean;
  isBusy: boolean;
  executionMode: ExecutionMode;
  theme: ThemeOption;
  detectedCall: DetectedCallEvent | null;
  onStartMeeting: (title?: string | null) => void;
  onStopMeeting: () => void;
  onOpenCommandPalette: () => void;
  onToggleTheme: () => void;
  onDismissDetectedCall: (appName: string) => void;
}

const STATUS_BADGE_STYLES: Record<MeetingStatus, string> = {
  IDLE: "border-stone-200 bg-stone-100 text-stone-700 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-300",
  RECORDING:
    "border-rose-300 bg-rose-50 text-rose-700 dark:border-rose-500/40 dark:bg-rose-500/15 dark:text-rose-300",
  FINALIZING_TRANSCRIPT:
    "border-amber-300 bg-amber-50 text-amber-700 dark:border-amber-500/40 dark:bg-amber-500/15 dark:text-amber-300",
  GENERATING_INSIGHTS:
    "border-indigo-300 bg-indigo-50 text-indigo-700 dark:border-indigo-500/40 dark:bg-indigo-500/15 dark:text-indigo-300",
  READY_FOR_REVIEW:
    "border-emerald-300 bg-emerald-50 text-emerald-700 dark:border-emerald-500/40 dark:bg-emerald-500/15 dark:text-emerald-300",
  DISPATCHING:
    "border-indigo-300 bg-indigo-50 text-indigo-700 dark:border-indigo-500/40 dark:bg-indigo-500/15 dark:text-indigo-300",
  COMPLETED:
    "border-stone-900 bg-stone-900 text-white dark:border-emerald-500/30 dark:bg-emerald-500/20 dark:text-emerald-200",
  FAILED:
    "border-red-300 bg-red-50 text-red-700 dark:border-red-500/40 dark:bg-red-500/15 dark:text-red-300",
};

const TABS: { id: ViewTab; label: string }[] = [
  { id: "meeting", label: "Meeting" },
  { id: "insights", label: "Insights" },
  { id: "history", label: "History & Settings" },
];

const MODE_LABELS: Record<ExecutionMode, string> = {
  local: "Local",
  cloud: "Cloud",
  hybrid: "Hybrid",
};

export function MenuHeader({
  activeTab,
  onSelectTab,
  status,
  isRecording,
  isBusy,
  executionMode,
  theme,
  detectedCall,
  onStartMeeting,
  onStopMeeting,
  onOpenCommandPalette,
  onToggleTheme,
  onDismissDetectedCall,
}: MenuHeaderProps) {
  const isProcessing =
    status === "FINALIZING_TRANSCRIPT" ||
    status === "GENERATING_INSIGHTS" ||
    status === "DISPATCHING";

  const isDarkActive = theme !== "light";

  return (
    <header className="sticky top-0 z-20 border-b border-stone-200 bg-white/95 backdrop-blur dark:border-zinc-800 dark:bg-zinc-950/90">
      <div className="mx-auto flex max-w-5xl flex-wrap items-center justify-between gap-3 px-4 py-3 sm:px-6">
        <div className="flex items-center gap-3">
          <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-indigo-600 text-white shadow-xs">
            <ShieldCheck className="h-4 w-4" aria-hidden="true" />
          </div>
          <div>
            <div className="flex items-center gap-2">
              <span className="text-sm font-semibold tracking-tight text-stone-900 dark:text-zinc-100">
                Helpy
              </span>
              <span
                data-testid="status-pill"
                className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-xs font-medium ${STATUS_BADGE_STYLES[status]}`}
              >
                <span
                  data-testid="status-dot"
                  className={`h-2 w-2 rounded-full ${
                    isRecording
                      ? "animate-pulse bg-rose-500"
                      : isProcessing
                        ? "animate-pulse bg-amber-500"
                        : status === "FAILED"
                          ? "bg-red-500"
                          : "bg-emerald-500"
                  }`}
                />
                {status}
              </span>
              <span
                data-testid="execution-mode-pill"
                className="hidden items-center gap-1 rounded-full border border-stone-200 bg-stone-100 px-2 py-0.5 text-[11px] font-medium text-stone-700 sm:inline-flex dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-300"
              >
                {executionMode === "cloud" ? (
                  <Cloud className="h-3 w-3 text-indigo-400" aria-hidden="true" />
                ) : (
                  <Cpu className="h-3 w-3 text-emerald-400" aria-hidden="true" />
                )}
                {MODE_LABELS[executionMode]}
              </span>
            </div>
            <p className="text-xs text-stone-500 dark:text-zinc-400">
              Private meeting capture &amp; insights
            </p>
          </div>
        </div>

        <nav
          aria-label="Primary views"
          className="flex items-center gap-1 rounded-lg bg-stone-100 p-1 dark:bg-zinc-900"
        >
          {TABS.map((tab) => {
            const active = activeTab === tab.id;
            return (
              <button
                key={tab.id}
                type="button"
                onClick={() => onSelectTab(tab.id)}
                className={`rounded-md px-3 py-1.5 text-xs font-medium transition-colors ${
                  active
                    ? "bg-white text-stone-900 shadow-xs dark:bg-zinc-800 dark:text-zinc-100"
                    : "text-stone-600 hover:text-stone-900 dark:text-zinc-400 dark:hover:text-zinc-100"
                }`}
              >
                {tab.label}
              </button>
            );
          })}
        </nav>

        <div className="flex items-center gap-2">
          <button
            type="button"
            aria-label="Search command palette"
            onClick={onOpenCommandPalette}
            className="inline-flex items-center gap-1.5 rounded-lg border border-stone-200 bg-stone-50 px-2.5 py-1.5 text-xs font-medium text-stone-600 hover:bg-stone-100 dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800"
          >
            <Search className="h-3.5 w-3.5" aria-hidden="true" />
            <span className="font-mono text-[11px]">⌘K</span>
          </button>

          <button
            type="button"
            aria-label={isDarkActive ? "Switch to Light theme" : "Switch to Dark theme"}
            onClick={onToggleTheme}
            className="inline-flex items-center gap-1 rounded-lg border border-stone-200 bg-stone-50 px-2.5 py-1.5 text-xs font-medium text-stone-600 hover:bg-stone-100 dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800"
          >
            {isDarkActive ? (
              <>
                <Sun className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
                <span>Light</span>
              </>
            ) : (
              <>
                <Moon className="h-3.5 w-3.5 text-indigo-500" aria-hidden="true" />
                <span>Dark</span>
              </>
            )}
          </button>

          {isRecording ? (
            <button
              type="button"
              disabled={isBusy}
              onClick={onStopMeeting}
              className="inline-flex items-center gap-1.5 rounded-lg bg-rose-600 px-3.5 py-2 text-xs font-semibold text-white shadow-xs transition hover:bg-rose-500 disabled:opacity-50"
            >
              <Square className="h-3.5 w-3.5 fill-current" aria-hidden="true" />
              Stop Meeting
            </button>
          ) : (
            <button
              type="button"
              disabled={isBusy || isProcessing}
              onClick={() => onStartMeeting(null)}
              className="inline-flex items-center gap-1.5 rounded-lg bg-indigo-600 px-3.5 py-2 text-xs font-semibold text-white shadow-xs transition hover:bg-indigo-500 disabled:opacity-50"
            >
              <Mic className="h-3.5 w-3.5" aria-hidden="true" />
              Start Meeting
            </button>
          )}
        </div>
      </div>

      {detectedCall && !isRecording && (
        <div
          data-testid="call-detected-banner"
          className="border-t border-amber-500/30 bg-amber-500/10 px-4 py-2 sm:px-6"
        >
          <div className="mx-auto flex max-w-5xl flex-wrap items-center justify-between gap-3">
            <div className="flex items-center gap-2 text-xs text-amber-800 dark:text-amber-200">
              <PhoneCall className="h-4 w-4 shrink-0 text-amber-500" aria-hidden="true" />
              <span>
                Active call detected in <strong>{detectedCall.app_name}</strong> — ready to record &ldquo;{detectedCall.suggested_title}&rdquo;?
              </span>
            </div>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => onStartMeeting(detectedCall.suggested_title)}
                className="rounded-md bg-amber-500 px-2.5 py-1 text-xs font-semibold text-zinc-950 hover:bg-amber-400"
              >
                Start Recording
              </button>
              <button
                type="button"
                onClick={() => onDismissDetectedCall(detectedCall.app_name)}
                className="inline-flex items-center gap-1 rounded-md border border-amber-500/40 px-2.5 py-1 text-xs font-medium text-amber-800 hover:bg-amber-500/20 dark:text-amber-200"
              >
                <X className="h-3 w-3" aria-hidden="true" />
                Dismiss
              </button>
            </div>
          </div>
        </div>
      )}
    </header>
  );
}
