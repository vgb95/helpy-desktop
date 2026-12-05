import {
  Moon,
  PhoneCall,
  Play,
  Search,
  Sun,
  X,
} from "lucide-react";
import type {
  DetectedCallEvent,
  MeetingStatus,
  ThemeOption,
  ViewTab,
} from "../types";

interface MenuHeaderProps {
  activeTab: ViewTab;
  status: MeetingStatus;
  isRecording: boolean;
  isSimulating: boolean;
  isBusy: boolean;
  theme: ThemeOption;
  detectedCall: DetectedCallEvent | null;
  onStartMeeting: (title?: string | null) => void;
  onSimulateMeeting: () => void;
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

const VIEW_TITLES: Record<ViewTab, { title: string; subtitle: string }> = {
  meeting: {
    title: "Active Meeting Studio",
    subtitle: "Dual-channel capture, priority Markdown notes & live diarization",
  },
  insights: {
    title: "Executive Insights & Dispatch",
    subtitle: "Action items, follow-up drafts & idempotent connector exports",
  },
  analytics: {
    title: "Conversation & Management Analytics",
    subtitle: "Local talk ratios, completion rates & Level 1 edge telemetry",
  },
  admin: {
    title: "Team Admin Console",
    subtitle: "Tier 1 edge telemetry rollup & organization governance",
  },
  history: {
    title: "History, Models & Settings",
    subtitle: "FTS5 meeting search, AI presets, connectors & OS Keychain",
  },
};

export function MenuHeader({
  activeTab,
  status,
  isRecording,
  isSimulating,
  isBusy,
  theme,
  detectedCall,
  onStartMeeting,
  onSimulateMeeting,
  onOpenCommandPalette,
  onToggleTheme,
  onDismissDetectedCall,
}: MenuHeaderProps) {
  const isProcessing =
    status === "FINALIZING_TRANSCRIPT" ||
    status === "GENERATING_INSIGHTS" ||
    status === "DISPATCHING";

  const isDarkActive = theme !== "light";
  const headerCopy = VIEW_TITLES[activeTab];

  return (
    <header className="sticky top-0 z-20 border-b border-stone-200 bg-white/90 backdrop-blur dark:border-zinc-800 dark:bg-zinc-950/90">
      <div className="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-3 px-4 py-3 sm:px-6">
        <div className="min-w-0">
          <div className="flex flex-wrap items-center gap-2.5">
            <h1 className="text-sm font-semibold tracking-tight text-stone-900 sm:text-base dark:text-zinc-100">
              {headerCopy.title}
            </h1>
            <span
              data-testid="status-pill"
              className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[11px] font-medium ${STATUS_BADGE_STYLES[status]}`}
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
          </div>
          <p className="truncate text-xs text-stone-500 dark:text-zinc-400">
            {headerCopy.subtitle}
          </p>
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            disabled={isRecording || isProcessing || isSimulating || isBusy}
            onClick={onSimulateMeeting}
            className="hidden items-center gap-1.5 rounded-lg border border-emerald-500/35 bg-emerald-500/10 px-2.5 py-1.5 text-xs font-medium text-emerald-700 hover:bg-emerald-500/20 disabled:opacity-50 sm:inline-flex dark:text-emerald-300"
          >
            <Play className="h-3 w-3" aria-hidden="true" />
            <span>2-Min Demo</span>
          </button>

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
        </div>
      </div>

      {detectedCall && !isRecording && (
        <div
          data-testid="call-detected-banner"
          className="border-t border-amber-500/30 bg-amber-500/10 px-4 py-2 sm:px-6"
        >
          <div className="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-3">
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
