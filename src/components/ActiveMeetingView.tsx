import { useEffect, useState } from "react";
import {
  Calendar,
  ChevronDown,
  ChevronUp,
  Cpu,
  FileText,
  Mic,
  Play,
  Plus,
  Sparkles,
  Volume2,
} from "lucide-react";
import type {
  AppSettings,
  AudioLevels,
  CalendarEvent,
  Meeting,
  PreMeetingBrief,
  SimulationScenario,
  TranscriptSegment,
} from "../types";

interface ActiveMeetingViewProps {
  meeting: Meeting | null;
  segments: TranscriptSegment[];
  audioLevels: AudioLevels;
  isRecording: boolean;
  isSimulating: boolean;
  selectedScenario: SimulationScenario;
  settings: AppSettings;
  upcomingEvent: CalendarEvent | null;
  preMeetingBrief: PreMeetingBrief | null;
  onChangeScenario: (scenario: SimulationScenario) => void;
  onUpdateManualNotes: (meetingId: string, notes: string) => void;
  onStartMeeting: (title?: string | null) => void;
  onSimulateMeeting: (scenario: SimulationScenario) => void;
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

const EQ_BAR_DELAYS = ["0ms", "120ms", "240ms", "360ms", "180ms", "90ms", "270ms"];

export function ActiveMeetingView({
  meeting,
  segments,
  audioLevels,
  isRecording,
  isSimulating,
  selectedScenario,
  settings,
  upcomingEvent,
  preMeetingBrief,
  onChangeScenario,
  onUpdateManualNotes,
  onStartMeeting,
  onSimulateMeeting,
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
      <div className="space-y-5">
        {calendarCard}

        <section className="grid gap-4 lg:grid-cols-2">
          <div className="flex flex-col justify-between rounded-2xl border border-stone-200 bg-white p-6 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
            <div>
              <div className="flex h-11 w-11 items-center justify-center rounded-2xl bg-indigo-500/15 text-indigo-500">
                <Mic className="h-5 w-5" aria-hidden="true" />
              </div>
              <h2 className="mt-4 text-base font-semibold text-stone-900 dark:text-zinc-100">
                Start Live Recording
              </h2>
              <p className="mt-1.5 text-xs leading-relaxed text-stone-600 dark:text-zinc-400">
                Helpy captures your microphone and system audio locally without joining as a bot.
                Your manual notes take priority when insights are generated after Stop.
              </p>
            </div>

            <button
              type="button"
              onClick={() => onStartMeeting(null)}
              className="mt-5 inline-flex w-fit items-center gap-2 rounded-xl bg-indigo-600 px-4 py-2.5 text-xs font-semibold text-white shadow-sm hover:bg-indigo-500"
            >
              <Mic className="h-4 w-4" aria-hidden="true" />
              Start Recording
            </button>
          </div>

          <div className="flex flex-col justify-between rounded-2xl border border-emerald-500/30 bg-emerald-500/5 p-6 shadow-xs dark:bg-zinc-900/85">
            <div>
              <div className="flex items-center justify-between gap-2">
                <div className="flex h-11 w-11 items-center justify-center rounded-2xl bg-emerald-500/15 text-emerald-500">
                  <Sparkles className="h-5 w-5" aria-hidden="true" />
                </div>
                <span className="rounded-full border border-emerald-500/30 bg-emerald-500/15 px-2.5 py-0.5 text-[11px] font-semibold text-emerald-700 dark:text-emerald-300">
                  Zero API Keys Required
                </span>
              </div>
              <h2 className="mt-4 text-base font-semibold text-stone-900 dark:text-zinc-100">
                Simulate 2-Min Call (No Keys Needed)
              </h2>
              <p className="mt-1.5 text-xs leading-relaxed text-stone-600 dark:text-zinc-400">
                Experience dual-speaker diarization, executive insights, and Markdown vault export
                with a 2-minute interactive simulation.
              </p>

              <div className="mt-4">
                <label
                  htmlFor="idle-sim-scenario"
                  className="block text-[11px] font-semibold tracking-wide text-stone-500 uppercase dark:text-zinc-400"
                >
                  Simulation Scenario
                </label>
                <select
                  id="idle-sim-scenario"
                  value={selectedScenario}
                  onChange={(e) => onChangeScenario(e.target.value as SimulationScenario)}
                  className="mt-1 w-full rounded-xl border border-stone-200 bg-white px-3 py-2 text-xs text-stone-900 focus:border-emerald-500 focus:outline-none dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                >
                  <option value="enterprise_sales">Enterprise Sales Discovery (2m)</option>
                  <option value="product_sprint">Product Sprint Review (2m)</option>
                </select>
              </div>
            </div>

            <button
              type="button"
              disabled={isSimulating}
              onClick={() => onSimulateMeeting(selectedScenario)}
              className="mt-5 inline-flex w-fit items-center gap-2 rounded-xl bg-emerald-600 px-4 py-2.5 text-xs font-semibold text-white shadow-sm hover:bg-emerald-500 disabled:opacity-50"
            >
              <Play className="h-4 w-4" aria-hidden="true" />
              {isSimulating ? "Running 2-Min Simulation..." : "Launch 2-Min Demo Call"}
            </button>
          </div>
        </section>
      </div>
    );
  }

  const timerDisplay = formatTimer(meeting.started_at, meeting.ended_at, nowSec);
  const eqActive = isRecording || isSimulating;

  return (
    <div className="space-y-4">
      {(isRecording || isSimulating) && (
        <div className="flex items-center justify-between rounded-xl border border-rose-500/40 bg-rose-500/10 px-4 py-2 text-xs text-rose-700 dark:text-rose-200">
          <span className="inline-flex items-center gap-2 font-semibold">
            <span className="h-2 w-2 animate-pulse rounded-full bg-rose-500" />
            {isSimulating
              ? "Interactive 2-Min Call Simulation Active · Streaming Dual-Channel Audio"
              : "Recording Live HUD · Dual-channel capture active"}
          </span>
          <span className="font-mono text-xs">{timerDisplay}</span>
        </div>
      )}

      {calendarCard}

      {/* Split-Pane Active Meeting Studio */}
      <div className="grid gap-4 lg:grid-cols-12">
        {/* Left Pane: Priority Manual Notes */}
        <section className="flex flex-col rounded-2xl border border-stone-200 bg-white p-5 shadow-xs lg:col-span-7 dark:border-zinc-800 dark:bg-zinc-900/85">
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
            <div className="flex flex-wrap items-center gap-1.5">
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
              <span className="ml-1 text-[11px] text-stone-500 dark:text-zinc-400">
                {saveLabel}
              </span>
            </div>
          </div>

          <textarea
            id="manual-notes-editor"
            aria-label="Manual Notes"
            rows={14}
            value={notesDraft}
            onChange={(e) => handleNotesChange(e.target.value)}
            placeholder="- Capture decisions, owners, and key context. Manual notes override transcript ambiguity."
            className="min-h-[300px] w-full flex-1 rounded-xl border border-stone-200 bg-stone-50/70 p-4 font-mono text-sm text-stone-800 placeholder:text-stone-400 focus:border-indigo-500 focus:bg-white focus:outline-none dark:border-zinc-800 dark:bg-zinc-950/70 dark:text-zinc-100 dark:placeholder:text-zinc-500 dark:focus:bg-zinc-950"
          />
        </section>

        {/* Right Pane: Telemetry HUD + Live Transcript */}
        <div className="space-y-4 lg:col-span-5">
          <section className="rounded-2xl border border-stone-200 bg-white p-5 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div>
                <div className="flex items-center gap-2.5">
                  <span
                    data-testid="meeting-timer"
                    className="font-mono text-2xl font-bold tracking-tight text-stone-900 dark:text-zinc-100"
                  >
                    {timerDisplay}
                  </span>
                  <span className="max-w-[180px] truncate rounded-md bg-stone-100 px-2 py-0.5 text-xs font-medium text-stone-700 dark:bg-zinc-800 dark:text-zinc-300">
                    {meeting.title || "Untitled Meeting"}
                  </span>
                </div>
              </div>

              {/* Animated Dual-Channel Equalizer */}
              <div
                aria-hidden="true"
                className="flex h-7 items-end gap-1 rounded-lg border border-stone-200 bg-stone-50 px-2.5 py-1.5 dark:border-zinc-800 dark:bg-zinc-950"
              >
                {EQ_BAR_DELAYS.map((delay, idx) => (
                  <span
                    key={idx}
                    className={`w-1 rounded-full ${
                      eqActive
                        ? "helpy-eq-bar h-4 bg-gradient-to-t from-emerald-500 to-indigo-500"
                        : "h-1.5 bg-stone-300 dark:bg-zinc-700"
                    }`}
                    style={eqActive ? { animationDelay: delay } : undefined}
                  />
                ))}
              </div>
            </div>

            <div className="mt-3 inline-flex items-center gap-1.5 rounded-full border border-stone-200 bg-stone-50 px-2.5 py-1 text-[11px] text-stone-600 dark:border-zinc-800 dark:bg-zinc-950/60 dark:text-zinc-400">
              <Cpu className="h-3.5 w-3.5 text-emerald-500" aria-hidden="true" />
              <span>
                Silero VAD + {settings.stt_backend} ({settings.stt_model}) · LLM unloaded during call
              </span>
            </div>

            <div className="mt-4 space-y-3">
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
          </section>

          <section className="rounded-2xl border border-stone-200 bg-white shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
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
              <div className="max-h-72 overflow-y-auto border-t border-stone-100 px-4 py-3.5 dark:border-zinc-800">
                {segments.length === 0 ? (
                  <p className="text-xs text-stone-500 dark:text-zinc-400">
                    Waiting for voiced speech chunks (15-30s bursts via Silero VAD)...
                  </p>
                ) : (
                  <ul className="space-y-2">
                    {segments.map((seg) => (
                      <li
                        key={seg.id}
                        className="flex items-start gap-2.5 rounded-xl bg-stone-50 px-3 py-2 dark:bg-zinc-950/60"
                      >
                        <span
                          className={`mt-0.5 shrink-0 rounded-md px-2 py-0.5 text-[11px] font-semibold ${
                            seg.speaker === "me"
                              ? "bg-emerald-100 text-emerald-800 dark:bg-emerald-500/15 dark:text-emerald-300"
                              : "bg-indigo-100 text-indigo-800 dark:bg-indigo-500/15 dark:text-indigo-300"
                          }`}
                        >
                          {seg.speaker === "me" ? "Me" : "Others"}
                        </span>
                        <div className="min-w-0 flex-1">
                          <span className="mr-2 font-mono text-[11px] text-stone-400 dark:text-zinc-500">
                            {formatOffsetMs(seg.start_ms)} - {formatOffsetMs(seg.end_ms)}
                          </span>
                          <span className="text-xs leading-relaxed text-stone-800 dark:text-zinc-200">
                            {seg.text}
                          </span>
                        </div>
                      </li>
                    ))}
                  </ul>
                )}
              </div>
            )}
          </section>
        </div>
      </div>
    </div>
  );
}
