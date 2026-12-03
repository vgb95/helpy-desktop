import { useEffect, useState } from "react";
import { ChevronDown, ChevronUp, Cpu, FileText, Mic, Volume2 } from "lucide-react";
import type {
  AppSettings,
  AudioLevels,
  Meeting,
  TranscriptSegment,
} from "../types";

interface ActiveMeetingViewProps {
  meeting: Meeting | null;
  segments: TranscriptSegment[];
  audioLevels: AudioLevels;
  isRecording: boolean;
  settings: AppSettings;
  onUpdateManualNotes: (meetingId: string, notes: string) => void;
  onStartMeeting: () => void;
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
  const scaled = Math.round(Math.min(1, Math.max(0, rms * 3.5)) * 100);
  return scaled;
}

export function ActiveMeetingView({
  meeting,
  segments,
  audioLevels,
  isRecording,
  settings,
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

  if (!meeting) {
    return (
      <section className="rounded-2xl border border-stone-200 bg-white p-8 text-center shadow-xs">
        <div className="mx-auto mb-3 flex h-12 w-12 items-center justify-center rounded-full bg-stone-100 text-stone-700">
          <Mic className="h-5 w-5" aria-hidden="true" />
        </div>
        <h2 className="text-base font-semibold text-stone-900">Ready to capture a meeting</h2>
        <p className="mx-auto mt-1 max-w-md text-sm text-stone-600">
          Helpy captures your microphone and system audio locally without joining as a bot.
          Your manual notes take priority when insights are generated after Stop.
        </p>
        <button
          type="button"
          onClick={onStartMeeting}
          className="mt-5 inline-flex items-center gap-2 rounded-lg bg-stone-900 px-4 py-2 text-sm font-medium text-white hover:bg-stone-800"
        >
          <Mic className="h-4 w-4" aria-hidden="true" />
          Start Recording
        </button>
      </section>
    );
  }

  const timerDisplay = formatTimer(meeting.started_at, meeting.ended_at, nowSec);

  return (
    <div className="space-y-4">
      <section className="rounded-2xl border border-stone-200 bg-white p-5 shadow-xs">
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div>
            <div className="flex items-center gap-2.5">
              <span
                data-testid="meeting-timer"
                className="font-mono text-2xl font-semibold tracking-tight text-stone-900"
              >
                {timerDisplay}
              </span>
              <span className="rounded-md bg-stone-100 px-2 py-0.5 text-xs font-medium text-stone-700">
                {meeting.title || "Untitled Meeting"}
              </span>
            </div>
            <div className="mt-2 inline-flex items-center gap-1.5 rounded-full border border-stone-200 bg-stone-50 px-2.5 py-1 text-xs text-stone-600">
              <Cpu className="h-3.5 w-3.5 text-stone-500" aria-hidden="true" />
              <span>
                Silero VAD + {settings.stt_backend} ({settings.stt_model}) · LLM unloaded during call
              </span>
            </div>
          </div>

          <div className="grid w-full gap-3 sm:w-80">
            <div>
              <div className="mb-1 flex items-center justify-between text-xs text-stone-600">
                <span className="inline-flex items-center gap-1 font-medium">
                  <Mic className="h-3.5 w-3.5" aria-hidden="true" />
                  Mic (Me)
                </span>
                <span className="font-mono text-[11px]">
                  {audioLevels.mic_rms.toFixed(3)}
                </span>
              </div>
              <div className="h-2 w-full overflow-hidden rounded-full bg-stone-100">
                <div
                  data-testid="meter-mic"
                  className="h-full rounded-full bg-emerald-500 transition-all duration-150"
                  style={{ width: `${meterWidthPercent(audioLevels.mic_rms)}%` }}
                />
              </div>
            </div>

            <div>
              <div className="mb-1 flex items-center justify-between text-xs text-stone-600">
                <span className="inline-flex items-center gap-1 font-medium">
                  <Volume2 className="h-3.5 w-3.5" aria-hidden="true" />
                  System (Others)
                </span>
                <span className="font-mono text-[11px]">
                  {audioLevels.system_rms.toFixed(3)}
                </span>
              </div>
              <div className="h-2 w-full overflow-hidden rounded-full bg-stone-100">
                <div
                  data-testid="meter-system"
                  className="h-full rounded-full bg-sky-500 transition-all duration-150"
                  style={{ width: `${meterWidthPercent(audioLevels.system_rms)}%` }}
                />
              </div>
            </div>
          </div>
        </div>
      </section>

      <section className="rounded-2xl border border-stone-200 bg-white p-5 shadow-xs">
        <div className="mb-3 flex items-center justify-between">
          <div className="flex items-center gap-2">
            <FileText className="h-4 w-4 text-stone-500" aria-hidden="true" />
            <label
              htmlFor="manual-notes-editor"
              className="text-sm font-semibold text-stone-900"
            >
              Manual Notes (Markdown)
            </label>
          </div>
          <span className="text-xs text-stone-500">{saveLabel}</span>
        </div>
        <textarea
          id="manual-notes-editor"
          aria-label="Manual Notes"
          rows={8}
          value={notesDraft}
          onChange={(e) => handleNotesChange(e.target.value)}
          placeholder="- Capture decisions, owners, and key context. Manual notes override transcript ambiguity."
          className="w-full rounded-xl border border-stone-200 bg-stone-50/70 p-3.5 font-mono text-sm text-stone-800 placeholder:text-stone-400 focus:border-stone-400 focus:bg-white focus:outline-none"
        />
      </section>

      <section className="rounded-2xl border border-stone-200 bg-white shadow-xs">
        <button
          type="button"
          onClick={() => setTranscriptExpanded((prev) => !prev)}
          className="flex w-full items-center justify-between px-5 py-3.5 text-left"
        >
          <div className="flex items-center gap-2">
            <span className="text-sm font-semibold text-stone-900">Live Transcript</span>
            <span className="rounded-full bg-stone-100 px-2 py-0.5 text-xs text-stone-600">
              {segments.length} segments
            </span>
          </div>
          {transcriptExpanded ? (
            <ChevronUp className="h-4 w-4 text-stone-500" aria-hidden="true" />
          ) : (
            <ChevronDown className="h-4 w-4 text-stone-500" aria-hidden="true" />
          )}
        </button>

        {transcriptExpanded && (
          <div className="border-t border-stone-100 px-5 py-4">
            {segments.length === 0 ? (
              <p className="text-sm text-stone-500">
                Waiting for voiced speech chunks (15-30s bursts via Silero VAD)...
              </p>
            ) : (
              <ul className="space-y-2.5">
                {segments.map((seg) => (
                  <li
                    key={seg.id}
                    className="flex items-start gap-3 rounded-xl bg-stone-50 px-3.5 py-2.5"
                  >
                    <span
                      className={`mt-0.5 shrink-0 rounded-md px-2 py-0.5 text-xs font-medium ${
                        seg.speaker === "me"
                          ? "bg-emerald-100 text-emerald-800"
                          : "bg-sky-100 text-sky-800"
                      }`}
                    >
                      {seg.speaker === "me" ? "Me" : "Others"}
                    </span>
                    <div className="min-w-0 flex-1">
                      <span className="mr-2 font-mono text-xs text-stone-400">
                        {formatOffsetMs(seg.start_ms)} - {formatOffsetMs(seg.end_ms)}
                      </span>
                      <span className="text-sm text-stone-800">{seg.text}</span>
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
