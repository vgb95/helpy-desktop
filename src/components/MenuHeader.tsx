import { Mic, ShieldCheck, Square } from "lucide-react";
import type { MeetingStatus, ViewTab } from "../types";

interface MenuHeaderProps {
  activeTab: ViewTab;
  onSelectTab: (tab: ViewTab) => void;
  status: MeetingStatus;
  isRecording: boolean;
  isBusy: boolean;
  onStartMeeting: () => void;
  onStopMeeting: () => void;
}

const STATUS_BADGE_STYLES: Record<MeetingStatus, string> = {
  IDLE: "bg-stone-100 text-stone-700 border-stone-200",
  RECORDING: "bg-rose-50 text-rose-700 border-rose-200",
  FINALIZING_TRANSCRIPT: "bg-amber-50 text-amber-700 border-amber-200",
  GENERATING_INSIGHTS: "bg-sky-50 text-sky-700 border-sky-200",
  READY_FOR_REVIEW: "bg-emerald-50 text-emerald-700 border-emerald-200",
  DISPATCHING: "bg-indigo-50 text-indigo-700 border-indigo-200",
  COMPLETED: "bg-stone-900 text-white border-stone-900",
  FAILED: "bg-red-50 text-red-700 border-red-200",
};

const TABS: { id: ViewTab; label: string }[] = [
  { id: "meeting", label: "Meeting" },
  { id: "insights", label: "Insights" },
  { id: "history", label: "History & Settings" },
];

export function MenuHeader({
  activeTab,
  onSelectTab,
  status,
  isRecording,
  isBusy,
  onStartMeeting,
  onStopMeeting,
}: MenuHeaderProps) {
  const isProcessing =
    status === "FINALIZING_TRANSCRIPT" ||
    status === "GENERATING_INSIGHTS" ||
    status === "DISPATCHING";

  return (
    <header className="sticky top-0 z-20 border-b border-stone-200 bg-white/95 backdrop-blur">
      <div className="mx-auto flex max-w-5xl flex-wrap items-center justify-between gap-3 px-4 py-3 sm:px-6">
        <div className="flex items-center gap-3">
          <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-stone-900 text-white">
            <ShieldCheck className="h-4 w-4" aria-hidden="true" />
          </div>
          <div>
            <div className="flex items-center gap-2">
              <span className="text-sm font-semibold tracking-tight text-stone-900">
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
                          : "bg-stone-400"
                  }`}
                />
                {status}
              </span>
            </div>
            <p className="text-xs text-stone-500">Local-first meeting assistant</p>
          </div>
        </div>

        <nav aria-label="Primary views" className="flex items-center gap-1 rounded-lg bg-stone-100 p-1">
          {TABS.map((tab) => {
            const active = activeTab === tab.id;
            return (
              <button
                key={tab.id}
                type="button"
                onClick={() => onSelectTab(tab.id)}
                className={`rounded-md px-3 py-1.5 text-xs font-medium transition-colors ${
                  active
                    ? "bg-white text-stone-900 shadow-xs"
                    : "text-stone-600 hover:text-stone-900"
                }`}
              >
                {tab.label}
              </button>
            );
          })}
        </nav>

        <div className="flex items-center gap-2">
          {isRecording ? (
            <button
              type="button"
              disabled={isBusy}
              onClick={onStopMeeting}
              className="inline-flex items-center gap-1.5 rounded-lg bg-rose-600 px-3.5 py-2 text-xs font-semibold text-white shadow-xs transition hover:bg-rose-700 disabled:opacity-50"
            >
              <Square className="h-3.5 w-3.5 fill-current" aria-hidden="true" />
              Stop Meeting
            </button>
          ) : (
            <button
              type="button"
              disabled={isBusy || isProcessing}
              onClick={onStartMeeting}
              className="inline-flex items-center gap-1.5 rounded-lg bg-stone-900 px-3.5 py-2 text-xs font-semibold text-white shadow-xs transition hover:bg-stone-800 disabled:opacity-50"
            >
              <Mic className="h-3.5 w-3.5" aria-hidden="true" />
              Start Meeting
            </button>
          )}
        </div>
      </div>
    </header>
  );
}
