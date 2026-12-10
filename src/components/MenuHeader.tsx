import { Moon, PhoneCall, Search, Sun, X } from "lucide-react";
import { useI18n } from "../i18n";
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
  theme: ThemeOption;
  detectedCall: DetectedCallEvent | null;
  onStartMeeting: (title?: string | null) => void;
  onOpenCommandPalette: () => void;
  onToggleTheme: () => void;
  onDismissDetectedCall: (appName: string) => void;
}

const STATUS_BADGE_STYLES: Record<MeetingStatus, string> = {
  IDLE: "border-[#E8E6E1] bg-white text-[#57544f] dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-300",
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
    "border-[#181613] bg-[#181613] text-white dark:border-emerald-500/30 dark:bg-emerald-500/20 dark:text-emerald-200",
  FAILED:
    "border-red-300 bg-red-50 text-red-700 dark:border-red-500/40 dark:bg-red-500/15 dark:text-red-300",
};

export function MenuHeader({
  activeTab,
  status,
  isRecording,
  theme,
  detectedCall,
  onStartMeeting,
  onOpenCommandPalette,
  onToggleTheme,
  onDismissDetectedCall,
}: MenuHeaderProps) {
  const { language, setLanguage, t } = useI18n();
  const isProcessing =
    status === "FINALIZING_TRANSCRIPT" ||
    status === "GENERATING_INSIGHTS" ||
    status === "DISPATCHING";

  const isDarkActive =
    theme === "dark" ||
    (theme === "system" &&
      typeof window !== "undefined" &&
      typeof window.matchMedia === "function" &&
      window.matchMedia("(prefers-color-scheme: dark)").matches);

  const viewTitles: Record<ViewTab, { title: string; subtitle: string }> = {
    meeting: {
      title: t("header.meetingTitle"),
      subtitle: t("header.meetingSubtitle"),
    },
    insights: {
      title: t("header.insightsTitle"),
      subtitle: t("header.insightsSubtitle"),
    },
    analytics: {
      title: t("header.analyticsTitle"),
      subtitle: t("header.analyticsSubtitle"),
    },
    admin: {
      title: t("header.adminTitle"),
      subtitle: t("header.adminSubtitle"),
    },
    history: {
      title: t("header.historyTitle"),
      subtitle: t("header.historySubtitle"),
    },
  };
  const headerCopy = viewTitles[activeTab];

  return (
    <header
      data-tauri-drag-region
      className="sticky top-0 z-20 border-b border-[#E8E6E1] bg-[#FAF9F6]/90 backdrop-blur-md dark:border-zinc-800 dark:bg-zinc-950/90"
    >
      <div
        data-tauri-drag-region
        className="mx-auto flex max-w-6xl items-center justify-between gap-3 px-4 py-2.5 sm:px-7"
      >
        <div data-tauri-drag-region className="flex min-w-0 items-center gap-2.5">
          <h1 className="truncate text-sm font-semibold tracking-tight text-[#181613] dark:text-zinc-100">
            {headerCopy.title}
          </h1>
          <span
            data-testid="status-pill"
            className={`inline-flex shrink-0 items-center gap-1.5 rounded-full border px-2 py-0.5 text-[11px] font-medium ${STATUS_BADGE_STYLES[status]}`}
          >
            <span
              data-testid="status-dot"
              className={`h-1.5 w-1.5 rounded-full ${
                isRecording
                  ? "animate-pulse bg-rose-500"
                  : isProcessing
                    ? "animate-pulse bg-amber-500"
                    : status === "FAILED"
                      ? "bg-red-500"
                      : "bg-emerald-500"
              }`}
            />
            <span>{t(`status.${status}`)}</span>
            <span className="sr-only"> {status}</span>
          </span>
        </div>

        <div className="flex shrink-0 items-center gap-1.5">
          <button
            type="button"
            aria-label={t("header.commandPaletteAria")}
            onClick={onOpenCommandPalette}
            className="inline-flex items-center gap-1.5 rounded-full border border-[#E8E6E1] bg-white px-2.5 py-1 text-xs font-medium text-[#57544f] transition hover:bg-[#F2F0EB] dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800"
          >
            <Search className="h-3.5 w-3.5" aria-hidden="true" />
            <span className="font-mono text-[11px]">⌘K</span>
          </button>

          <div
            data-testid="header-language-switcher"
            className="inline-flex items-center gap-0.5 rounded-full border border-[#E8E6E1] bg-white p-0.5 dark:border-zinc-800 dark:bg-zinc-900"
          >
            {(["en", "es"] as const).map((lang) => (
              <button
                key={lang}
                type="button"
                aria-pressed={language === lang}
                onClick={() => setLanguage(lang)}
                className={`rounded-full px-2 py-0.5 text-[11px] font-semibold uppercase transition ${
                  language === lang
                    ? "bg-[#181613] text-white dark:bg-indigo-600"
                    : "text-[#6f6c66] hover:text-[#181613] dark:text-zinc-400 dark:hover:text-zinc-100"
                }`}
              >
                {lang.toUpperCase()}
              </button>
            ))}
          </div>

          <button
            type="button"
            aria-label={isDarkActive ? t("header.switchLight") : t("header.switchDark")}
            onClick={onToggleTheme}
            className="inline-flex items-center gap-1 rounded-full border border-[#E8E6E1] bg-white px-2.5 py-1 text-xs font-medium text-[#57544f] transition hover:bg-[#F2F0EB] dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800"
          >
            {isDarkActive ? (
              <>
                <Sun className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
                <span>{t("header.light")}</span>
              </>
            ) : (
              <>
                <Moon className="h-3.5 w-3.5 text-indigo-500" aria-hidden="true" />
                <span>{t("header.dark")}</span>
              </>
            )}
          </button>
        </div>
      </div>

      {detectedCall && !isRecording && (
        <div
          data-testid="call-detected-banner"
          className="border-t border-amber-500/30 bg-amber-500/10 px-4 py-2 sm:px-7"
        >
          <div className="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-3">
            <div className="flex items-center gap-2 text-xs text-amber-800 dark:text-amber-200">
              <PhoneCall className="h-4 w-4 shrink-0 text-amber-500" aria-hidden="true" />
              <span>
                {t("header.callDetectedPrefix")}{" "}
                <strong>{detectedCall.app_name}</strong> - {t("header.callDetectedSuffix")}{" "}
                &ldquo;{detectedCall.suggested_title}&rdquo;?
              </span>
            </div>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => onStartMeeting(detectedCall.suggested_title)}
                className="rounded-md bg-amber-500 px-2.5 py-1 text-xs font-semibold text-zinc-950 hover:bg-amber-400"
              >
                {t("header.startRecording")}
              </button>
              <button
                type="button"
                onClick={() => onDismissDetectedCall(detectedCall.app_name)}
                className="inline-flex items-center gap-1 rounded-md border border-amber-500/40 px-2.5 py-1 text-xs font-medium text-amber-800 hover:bg-amber-500/20 dark:text-amber-200"
              >
                <X className="h-3 w-3" aria-hidden="true" />
                {t("header.dismiss")}
              </button>
            </div>
          </div>
        </div>
      )}
    </header>
  );
}
