import { useEffect, useState } from "react";
import {
  Calendar,
  ChevronDown,
  ChevronUp,
  Cpu,
  FileText,
  Mic,
  Plus,
  Volume2,
} from "lucide-react";
import type {
  AppSettings,
  AudioLevels,
  CalendarEvent,
  Meeting,
  PreMeetingBrief,
  TranscriptSegment,
} from "../types";

interface ActiveMeetingViewProps {
  meeting: Meeting | null;
  segments: TranscriptSegment[];
  audioLevels: AudioLevels;
  isRecording: boolean;
  settings: AppSettings;
  upcomingEvent: CalendarEvent | null;
  preMeetingBrief: PreMeetingBrief | null;
  onUpdateManualNotes: (meetingId: string, notes: string) => void;
  onStartMeeting: (title?: string | null) => void;
}

function formatTimer(startedAtSec: number, endedAtSec: number | null, nowSec: number): string {
  const end = endedAtSec ?? nowSec;
  const elapsed = Math.max(0, end - startedAtSec);
  const mins = Math.floor(elapsed / 60);
  const secs = elapsed % 60;
  return `${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
}

function formatOffsetMs(ms: number): string {
  const totalSec = Math.max(0, Math.floor(ms / 1000));
  const mins = Math.floor(totalSec / 60);
  const secs = totalSec % 60;
  return `${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
}

function meterWidthPercent(rms: number): number {
  return Math.round(Math.min(1, Math.max(0, rms * 3.5)) * 100);
}

function formatEventTime(epochSec: number): string {
  return new Date(epochSec * 1000).toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function ActiveMeetingView({
  meeting,
  segments,
  audioLevels,
  isRecording,
  settings,
  upcomingEvent,
  preMeetingBrief,
  onUpdateManualNotes,
  onStartMeeting,
}: ActiveMeetingViewProps) {
  const [nowSec, setNowSec] = useState(() => Math.floor(Date.now() / 1000));
  const [notesDraft, setNotesDraft] = useState(meeting?.manual_notes ?? "");
  const [transcriptExpanded, setTranscriptExpanded] = useState(true);
  const [saveLabel, setSaveLabel] = useState("Synced");

  useEffect(() => {
    setNotesDraft(meeting?.manual_notes ?? "");
  }, [meeting?.id, meeting?.manual_notes]);

  useEffect(() => {
    if (!isRecording) {
      return;
    }
    const timer = window.setInterval(() => {
      setNowSec(Math.floor(Date.now() / 1000));
    }, 1000);
    return () => window.clearInterval(timer);
  }, [isRecording]);

  const handleNotesChange = (value: string) => {
    setNotesDraft(value);
    if (!meeting) {
      return;
    }
    setSaveLabel("Saving...");
    onUpdateManualNotes(meeting.id, value);
    window.setTimeout(() => setSaveLabel("Saved locally"), 120);
  };

  const handleInsertChip = (prefix: string) => {
    const line = `${notesDraft.trim() ? "\n" : ""}- ${prefix}: `;
    handleNotesChange(`${notesDraft}${line}`);
  };

  const calendarCard = upcomingEvent && (
    <section
      data-testid="calendar-brief-card"
      className="rounded-2xl border border-indigo-500/30 bg-indigo-500/5 p-5 shadow-xs dark:border-indigo-500/30 dark:bg-zinc-900/80"
    >
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex items-start gap-3">
          <div className="mt-0.5 flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-indigo-500/15 text-indigo-400">
            <Calendar className="h-4 w-4" aria-hidden="true" />
          </div>
          <div>
            <p className="text-[11px] font-semibold tracking-wide text-indigo-500 uppercase dark:text-indigo-400">
              Upcoming Calendar Brief · {formatEventTime(upcomingEvent.start_at)} -{" "}
              {formatEventTime(upcomingEvent.end_at)}
            </p>
            <h3 className="mt-0.5 text-sm font-semibold text-stone-900 dark:text-zinc-100">
              {upcomingEvent.title}
            </h3>
            {upcomingEvent.attendees.length > 0 && (
              <p className="mt-0.5 text-xs text-stone-500 dark:text-zinc-400">
                Attendees:{" "}
                {upcomingEvent.attendees
                  .map((a) => a.name || a.email || "Guest")
                  .join(", ")}
              </p>
            )}
          </div>
        </div>
        {!isRecording && (
          <button
            type="button"
            onClick={() => onStartMeeting(upcomingEvent.title)}
            className="inline-flex items-center gap-1.5 rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-indigo-500"
          >
            <Mic className="h-3.5 w-3.5" aria-hidden="true" />
            Start with Brief
          </button>
        )}
      </div>

      {preMeetingBrief && (
        <div className="mt-3 space-y-2 border-t border-indigo-500/20 pt-3 text-xs">
          {preMeetingBrief.last_summary && (
            <p className="text-stone-700 dark:text-zinc-300">
              <strong className="text-stone-900 dark:text-zinc-100">Last context:</strong>{" "}
              {preMeetingBrief.last_summary}
            </p>
          )}
          {preMeetingBrief.open_action_items.length > 0 && (
            <div>
              <p className="font-semibold text-stone-800 dark:text-zinc-200">
                Open follow-ups ({preMeetingBrief.open_action_items.length}):
              </p>
              <ul className="mt-1 list-disc space-y-0.5 pl-4 text-stone-600 dark:text-zinc-400">
                {preMeetingBrief.open_action_items.slice(0, 3).map((item, idx) => (
                  <li key={`${item}-${idx}`}>{item}</li>
                ))}
              </ul>
            </div>
          )}
        </div>
      )}
    </section>
  );

  if (!meeting) {
    return (
      <div className="space-y-4">
        {calendarCard}
        <section className="rounded-2xl border border-stone-200 bg-white p-8 text-center shadow-xs dark:border-zinc-800 dark:bg-zinc-900/80">
          <div className="mx-auto mb-3 flex h-12 w-12 items-center justify-center rounded-full bg-indigo-500/15 text-indigo-400">
            <Mic className="h-5 w-5" aria-hidden="true" />
          </div>
          <h2 className="text-base font-semibold text-stone-900 dark:text-zinc-100">
            Ready to capture a meeting
          </h2>
          <p className="mx-auto mt-1 max-w-md text-sm text-stone-600 dark:text-zinc-400">
            Helpy captures your microphone and system audio locally without joining as a bot.
            Your manual notes take priority when insights are generated after Stop.
          </p>
          <button
            type="button"
            onClick={() => onStartMeeting(null)}
            className="mt-5 inline-flex items-center gap-2 rounded-lg bg-indigo-600 px-4 py-2 text-sm font-medium text-white hover:bg-indigo-500"
          >
            <Mic className="h-4 w-4" aria-hidden="true" />
            Start Recording
          </button>
        </section>
      </div>
    );
  }

  const timerDisplay = formatTimer(meeting.started_at, meeting.ended_at, nowSec);

  return (
    <div className="space-y-4">
      {isRecording && (
        <div className="flex items-center justify-between rounded-xl border border-rose-500/40 bg-rose-500/10 px-4 py-2 text-xs text-rose-700 dark:text-rose-200">
          <span className="inline-flex items-center gap-2 font-semibold">
            <span className="h-2 w-2 animate-pulse rounded-full bg-rose-500" />
            Recording Live HUD · Dual-channel capture active
          </span>
          <span className="font-mono text-xs">{timerDisplay}</span>
        </div>
      )}

      {calendarCard}

      <section className="rounded-2xl border border-stone-200 bg-white p-5 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/80">
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div>
            <div className="flex items-center gap-2.5">
              <span
                data-testid="meeting-timer"
                className="font-mono text-2xl font-semibold tracking-tight text-stone-900 dark:text-zinc-100"
              >
                {timerDisplay}
              </span>
              <span className="rounded-md bg-stone-100 px-2 py-0.5 text-xs font-medium text-stone-700 dark:bg-zinc-800 dark:text-zinc-300">
                {meeting.title || "Untitled Meeting"}
              </span>
            </div>
            <div className="mt-2 inline-flex items-center gap-1.5 rounded-full border border-stone-200 bg-stone-50 px-2.5 py-1 text-xs text-stone-600 dark:border-zinc-800 dark:bg-zinc-950/60 dark:text-zinc-400">
              <Cpu className="h-3.5 w-3.5 text-emerald-500" aria-hidden="true" />
              <span>
                Silero VAD + {settings.stt_backend} ({settings.stt_model}) · LLM unloaded during call
              </span>
            </div>
          </div>

          <div className="grid w-full gap-3 sm:w-80">
            <div>
              <div className="mb-1 flex items-center justify-between text-xs text-stone-600 dark:text-zinc-400">
                <span className="inline-flex items-center gap-1 font-medium">
                  <Mic className="h-3.5 w-3.5 text-emerald-500" aria-hidden="true" />
                  Mic (Me)
                </span>
                <span className="font-mono text-[11px]">
                  {audioLevels.mic_rms.toFixed(3)}
                </span>
              </div>
              <div className="h-2 w-full overflow-hidden rounded-full bg-stone-100 dark:bg-zinc-800">
                <div
                  data-testid="meter-mic"
                  className="h-full rounded-full bg-emerald-500 transition-all duration-150"
                  style={{ width: `${meterWidthPercent(audioLevels.mic_rms)}%` }}
                />
              </div>
            </div>

            <div>
              <div className="mb-1 flex items-center justify-between text-xs text-stone-600 dark:text-zinc-400">
                <span className="inline-flex items-center gap-1 font-medium">
                  <Volume2 className="h-3.5 w-3.5 text-indigo-400" aria-hidden="true" />
                  System (Others)
                </span>
                <span className="font-mono text-[11px]">
                  {audioLevels.system_rms.toFixed(3)}
                </span>
              </div>
              <div className="h-2 w-full overflow-hidden rounded-full bg-stone-100 dark:bg-zinc-800">
                <div
                  data-testid="meter-system"
                  className="h-full rounded-full bg-indigo-500 transition-all duration-150"
                  style={{ width: `${meterWidthPercent(audioLevels.system_rms)}%` }}
                />
              </div>
            </div>
          </div>
        </div>
      </section>

      <section className="rounded-2xl border border-stone-200 bg-white p-5 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/80">
        <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <FileText className="h-4 w-4 text-indigo-400" aria-hidden="true" />
            <label
              htmlFor="manual-notes-editor"
              className="text-sm font-semibold text-stone-900 dark:text-zinc-100"
            >
              Manual Notes (Markdown)
            </label>
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => handleInsertChip("Decision")}
              className="inline-flex items-center gap-1 rounded-md border border-stone-200 bg-stone-50 px-2 py-1 text-[11px] font-medium text-stone-700 hover:bg-stone-100 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-300 dark:hover:bg-zinc-700"
            >
              <Plus className="h-3 w-3" aria-hidden="true" />
              Decision
            </button>
            <button
              type="button"
              onClick={() => handleInsertChip("Action")}
              className="inline-flex items-center gap-1 rounded-md border border-stone-200 bg-stone-50 px-2 py-1 text-[11px] font-medium text-stone-700 hover:bg-stone-100 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-300 dark:hover:bg-zinc-700"
            >
              <Plus className="h-3 w-3" aria-hidden="true" />
              Action
            </button>
            <button
              type="button"
              onClick={() => handleInsertChip("Risk")}
              className="inline-flex items-center gap-1 rounded-md border border-stone-200 bg-stone-50 px-2 py-1 text-[11px] font-medium text-stone-700 hover:bg-stone-100 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-300 dark:hover:bg-zinc-700"
            >
              <Plus className="h-3 w-3" aria-hidden="true" />
              Risk
            </button>
            <span className="text-xs text-stone-500 dark:text-zinc-400">{saveLabel}</span>
          </div>
        </div>
        <textarea
          id="manual-notes-editor"
          aria-label="Manual Notes"
          rows={8}
          value={notesDraft}
          onChange={(e) => handleNotesChange(e.target.value)}
          placeholder="- Capture decisions, owners, and key context. Manual notes override transcript ambiguity."
          className="w-full rounded-xl border border-stone-200 bg-stone-50/70 p-3.5 font-mono text-sm text-stone-800 placeholder:text-stone-400 focus:border-indigo-500 focus:bg-white focus:outline-none dark:border-zinc-800 dark:bg-zinc-950/70 dark:text-zinc-100 dark:placeholder:text-zinc-500 dark:focus:bg-zinc-950"
        />
      </section>

      <section className="rounded-2xl border border-stone-200 bg-white shadow-xs dark:border-zinc-800 dark:bg-zinc-900/80">
        <button
          type="button"
          onClick={() => setTranscriptExpanded((prev) => !prev)}
          className="flex w-full items-center justify-between px-5 py-3.5 text-left"
        >
          <div className="flex items-center gap-2">
            <span className="text-sm font-semibold text-stone-900 dark:text-zinc-100">
              Live Transcript
            </span>
            <span className="rounded-full bg-stone-100 px-2 py-0.5 text-xs text-stone-600 dark:bg-zinc-800 dark:text-zinc-300">
              {segments.length} segments
            </span>
          </div>
          {transcriptExpanded ? (
            <ChevronUp className="h-4 w-4 text-stone-500 dark:text-zinc-400" aria-hidden="true" />
          ) : (
            <ChevronDown className="h-4 w-4 text-stone-500 dark:text-zinc-400" aria-hidden="true" />
          )}
        </button>

        {transcriptExpanded && (
          <div className="border-t border-stone-100 px-5 py-4 dark:border-zinc-800">
            {segments.length === 0 ? (
              <p className="text-sm text-stone-500 dark:text-zinc-400">
                Waiting for voiced speech chunks (15-30s bursts via Silero VAD)...
              </p>
            ) : (
              <ul className="space-y-2.5">
                {segments.map((seg) => (
                  <li
                    key={seg.id}
                    className="flex items-start gap-3 rounded-xl bg-stone-50 px-3.5 py-2.5 dark:bg-zinc-950/60"
                  >
                    <span
                      className={`mt-0.5 shrink-0 rounded-md px-2 py-0.5 text-xs font-medium ${
                        seg.speaker === "me"
                          ? "bg-emerald-100 text-emerald-800 dark:bg-emerald-500/15 dark:text-emerald-300"
                          : "bg-indigo-100 text-indigo-800 dark:bg-indigo-500/15 dark:text-indigo-300"
                      }`}
                    >
                      {seg.speaker === "me" ? "Me" : "Others"}
                    </span>
                    <div className="min-w-0 flex-1">
                      <span className="mr-2 font-mono text-xs text-stone-400 dark:text-zinc-500">
                        {formatOffsetMs(seg.start_ms)} - {formatOffsetMs(seg.end_ms)}
                      </span>
                      <span className="text-sm text-stone-800 dark:text-zinc-200">{seg.text}</span>
                    </div>
                  </li>
                ))}
              </ul>
            )}
          </div>
        )}
      </section>
    </div>
  );
}
