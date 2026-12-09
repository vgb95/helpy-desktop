import { useEffect, useState } from "react";
import {
  AlertTriangle,
  Calendar,
  ChevronDown,
  ChevronUp,
  Cpu,
  FilePlus2,
  FileText,
  Mic,
  Play,
  Plus,
  Sparkles,
  Square,
} from "lucide-react";
import type { HelpyClient } from "../api";
import { useI18n } from "../i18n";
import type {
  AppSettings,
  AudioLevels,
  CalendarEvent,
  LocalRuntimeStatus,
  Meeting,
  MemoryRecallResponse,
  PreMeetingBrief,
  SimulationScenario,
  TranscriptSegment,
} from "../types";
import { AudioMeters } from "./AudioMeters";
import { HelpyMascot } from "./HelpyMascot";

interface ActiveMeetingViewProps {
  client: HelpyClient;
  meeting: Meeting | null;
  segments: TranscriptSegment[];
  initialAudioLevels: AudioLevels;
  isRecording: boolean;
  isDictating?: boolean;
  isSimulating: boolean;
  isAiGenerating?: boolean;
  selectedScenario: SimulationScenario;
  settings: AppSettings;
  runtimeStatus?: LocalRuntimeStatus | null;
  upcomingEvent: CalendarEvent | null;
  preMeetingBrief: PreMeetingBrief | null;
  memoryRecall?: MemoryRecallResponse | null;
  onChangeScenario: (scenario: SimulationScenario) => void;
  onUpdateManualNotes: (meetingId: string, notes: string) => void;
  onStartMeeting: (title?: string | null) => void;
  onCreateSoloNote?: (title?: string | null) => void;
  onStartDictation?: (meetingId?: string | null) => void;
  onStopDictation?: (meetingId?: string | null) => void;
  onGenerateNoteInsights?: (meetingId: string) => void;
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

function formatEventTime(epochSec: number): string {
  return new Date(epochSec * 1000).toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function ActiveMeetingView({
  client,
  meeting,
  segments,
  initialAudioLevels,
  isRecording,
  isDictating = false,
  isSimulating,
  isAiGenerating = false,
  selectedScenario,
  settings,
  runtimeStatus = null,
  upcomingEvent,
  preMeetingBrief,
  memoryRecall = null,
  onChangeScenario,
  onUpdateManualNotes,
  onStartMeeting,
  onCreateSoloNote,
  onStartDictation,
  onStopDictation,
  onGenerateNoteInsights,
  onSimulateMeeting,
}: ActiveMeetingViewProps) {
  const { t } = useI18n();
  const [nowSec, setNowSec] = useState(() => Math.floor(Date.now() / 1000));
  const [notesDraft, setNotesDraft] = useState(meeting?.manual_notes ?? "");
  const [liveMicRms, setLiveMicRms] = useState(initialAudioLevels.mic_rms);
  const [transcriptExpanded, setTranscriptExpanded] = useState(true);
  const [saveStatusKey, setSaveStatusKey] = useState<
    "meeting.synced" | "meeting.saving" | "meeting.savedLocally"
  >("meeting.synced");

  useEffect(() => {
    setNotesDraft(meeting?.manual_notes ?? "");
  }, [meeting?.id, meeting?.manual_notes]);

  useEffect(() => {
    if (!isRecording) {
      return;
    }
    let mounted = true;
    const timer = window.setInterval(() => {
      setNowSec(Math.floor(Date.now() / 1000));
    }, 1000);
    let unlisten: (() => void) | undefined;
    void client.onAudioLevels((levels) => {
      if (mounted) {
        setLiveMicRms(levels.mic_rms);
      }
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      mounted = false;
      window.clearInterval(timer);
      if (unlisten) {
        unlisten();
      }
    };
  }, [client, isRecording]);

  const handleNotesChange = (value: string) => {
    setNotesDraft(value);
    if (!meeting) {
      return;
    }
    setSaveStatusKey("meeting.saving");
    onUpdateManualNotes(meeting.id, value);
    window.setTimeout(() => setSaveStatusKey("meeting.savedLocally"), 120);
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
              {t("meeting.calendarPrefix")} · {formatEventTime(upcomingEvent.start_at)} -{" "}
              {formatEventTime(upcomingEvent.end_at)}
            </p>
            <h3 className="mt-0.5 text-sm font-semibold text-stone-900 dark:text-zinc-100">
              {upcomingEvent.title}
            </h3>
            {upcomingEvent.attendees.length > 0 && (
              <p className="mt-0.5 text-xs text-stone-500 dark:text-zinc-400">
                {t("meeting.attendees")}:{" "}
                {upcomingEvent.attendees
                  .map((a) => a.name || a.email || t("meeting.guest"))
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
            {t("meeting.startWithBrief")}
          </button>
        )}
      </div>

      {preMeetingBrief && (
        <div className="mt-3 space-y-2 border-t border-indigo-500/20 pt-3 text-xs">
          {preMeetingBrief.last_summary && (
            <p className="text-stone-700 dark:text-zinc-300">
              <strong className="text-stone-900 dark:text-zinc-100">
                {t("meeting.lastContext")}
              </strong>{" "}
              {preMeetingBrief.last_summary}
            </p>
          )}
          {preMeetingBrief.open_action_items.length > 0 && (
            <div>
              <p className="font-semibold text-stone-800 dark:text-zinc-200">
                {t("meeting.openFollowUps", {
                  count: preMeetingBrief.open_action_items.length,
                })}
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
      <div className="space-y-6">
        {/* Welcoming Greeting Card with Animated Helpy Mascot */}
        <section
          data-testid="welcome-greeting-card"
          className="helpy-animate-fade-up flex flex-wrap items-center justify-between gap-4 rounded-3xl border border-[#E8E6E1] bg-white p-6 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85"
        >
          <div className="flex items-center gap-4">
            <HelpyMascot mood="waving" size="md" showGlow />
            <div>
              <h2 className="text-base font-bold tracking-tight text-[#181613] dark:text-zinc-100">
                {t("meeting.greetingTitle")}
              </h2>
              <p className="mt-1 max-w-xl text-xs leading-relaxed text-[#57544f] dark:text-zinc-400">
                {t("meeting.greetingBody")}
              </p>
            </div>
          </div>
          {onStartDictation && (
            <button
              type="button"
              onClick={() => onStartDictation(null)}
              className="inline-flex items-center gap-2 rounded-full border border-[#0A66FF]/30 bg-[#0A66FF]/10 px-4 py-2 text-xs font-semibold text-[#0A66FF] transition hover:-translate-y-0.5 hover:bg-[#0A66FF]/15 dark:text-sky-300"
            >
              <Mic className="h-3.5 w-3.5" aria-hidden="true" />
              {t("meeting.dictateNoteCta")}
            </button>
          )}
        </section>

        {calendarCard}

        <section className="grid gap-5 lg:grid-cols-3">
          <div className="flex flex-col justify-between rounded-3xl border border-[#E8E6E1] bg-white p-6 shadow-xs transition hover:-translate-y-0.5 hover:shadow-sm dark:border-zinc-800 dark:bg-zinc-900/85">
            <div>
              <div className="flex h-11 w-11 items-center justify-center rounded-2xl bg-[#181613]/8 text-[#181613] dark:bg-indigo-500/15 dark:text-indigo-400">
                <Mic className="h-5 w-5" aria-hidden="true" />
              </div>
              <h2 className="mt-4 text-base font-semibold text-[#181613] dark:text-zinc-100">
                {t("meeting.startLiveTitle")}
              </h2>
              <p className="mt-1.5 text-xs leading-relaxed text-[#57544f] dark:text-zinc-400">
                {t("meeting.startLiveDesc")}
              </p>
            </div>

            <button
              type="button"
              onClick={() => onStartMeeting(null)}
              className="mt-6 inline-flex w-fit items-center gap-2 rounded-full bg-[#181613] px-5 py-2.5 text-xs font-semibold text-white shadow-sm transition hover:bg-stone-800 dark:bg-indigo-600 dark:hover:bg-indigo-500"
            >
              <Mic className="h-4 w-4" aria-hidden="true" />
              {t("meeting.startRecording")}
            </button>
          </div>

          <div className="flex flex-col justify-between rounded-3xl border border-[#0A66FF]/25 bg-white p-6 shadow-xs transition hover:-translate-y-0.5 hover:shadow-sm dark:border-sky-500/30 dark:bg-zinc-900/85">
            <div>
              <div className="flex items-center justify-between gap-2">
                <div className="flex h-11 w-11 items-center justify-center rounded-2xl bg-[#0A66FF]/12 text-[#0A66FF]">
                  <FilePlus2 className="h-5 w-5" aria-hidden="true" />
                </div>
                <span className="rounded-full border border-[#0A66FF]/25 bg-[#0A66FF]/10 px-2.5 py-0.5 text-[11px] font-semibold text-[#0A66FF] dark:text-sky-300">
                  {t("meeting.soloNoteBadge")}
                </span>
              </div>
              <h2 className="mt-4 text-base font-semibold text-[#181613] dark:text-zinc-100">
                {t("meeting.soloNoteTitle")}
              </h2>
              <p className="mt-1.5 text-xs leading-relaxed text-[#57544f] dark:text-zinc-400">
                {t("meeting.soloNoteDesc")}
              </p>
            </div>

            <div className="mt-6 flex flex-wrap items-center gap-2">
              {onCreateSoloNote && (
                <button
                  type="button"
                  onClick={() => onCreateSoloNote(null)}
                  className="inline-flex items-center gap-2 rounded-full bg-[#0A66FF] px-4 py-2.5 text-xs font-semibold text-white shadow-sm transition hover:bg-blue-600"
                >
                  <FilePlus2 className="h-4 w-4" aria-hidden="true" />
                  {t("meeting.soloNoteCta")}
                </button>
              )}
              {onStartDictation && (
                <button
                  type="button"
                  onClick={() => onStartDictation(null)}
                  className="inline-flex items-center gap-1.5 rounded-full border border-[#E8E6E1] bg-[#FAF9F6] px-3.5 py-2.5 text-xs font-semibold text-[#181613] transition hover:bg-[#F1EFEA] dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-200 dark:hover:bg-zinc-800"
                >
                  <Mic className="h-3.5 w-3.5 text-[#0A66FF]" aria-hidden="true" />
                  {t("meeting.dictateNoteCta")}
                </button>
              )}
            </div>
          </div>

          <div className="flex flex-col justify-between rounded-3xl border border-[#E8E6E1] bg-white p-6 shadow-xs transition hover:-translate-y-0.5 hover:shadow-sm dark:border-emerald-500/30 dark:bg-zinc-900/85">
            <div>
              <div className="flex items-center justify-between gap-2">
                <div className="flex h-11 w-11 items-center justify-center rounded-2xl bg-emerald-500/12 text-emerald-600">
                  <Sparkles className="h-5 w-5" aria-hidden="true" />
                </div>
                <span className="rounded-full border border-emerald-500/25 bg-emerald-500/10 px-2.5 py-0.5 text-[11px] font-semibold text-emerald-700 dark:text-emerald-300">
                  {t("meeting.zeroKeysBadge")}
                </span>
              </div>
              <h2 className="mt-4 text-base font-semibold text-[#181613] dark:text-zinc-100">
                {t("meeting.simTitle")}
              </h2>
              <p className="mt-1.5 text-xs leading-relaxed text-[#57544f] dark:text-zinc-400">
                {t("meeting.simDesc")}
              </p>

              <div className="mt-4">
                <label
                  htmlFor="idle-sim-scenario"
                  className="block text-[11px] font-semibold tracking-wide text-stone-500 uppercase dark:text-zinc-400"
                >
                  {t("meeting.simScenarioLabel")}
                </label>
                <select
                  id="idle-sim-scenario"
                  value={selectedScenario}
                  onChange={(e) => onChangeScenario(e.target.value as SimulationScenario)}
                  className="mt-1 w-full rounded-xl border border-[#E8E6E1] bg-[#FAF9F6] px-3 py-2 text-xs text-[#181613] focus:border-[#0A66FF] focus:outline-none dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                >
                  <option value="enterprise_sales">{t("meeting.scenarioSales")}</option>
                  <option value="product_sprint">{t("meeting.scenarioSprint")}</option>
                </select>
              </div>
            </div>

            <button
              type="button"
              disabled={isSimulating}
              onClick={() => onSimulateMeeting(selectedScenario)}
              className="mt-6 inline-flex w-fit items-center gap-2 rounded-full border border-emerald-600/30 bg-emerald-600 px-4 py-2.5 text-xs font-semibold text-white shadow-sm transition hover:bg-emerald-500 disabled:opacity-50"
            >
              <Play className="h-4 w-4" aria-hidden="true" />
              {isSimulating ? t("meeting.runningSim") : t("meeting.launchDemo")}
            </button>
          </div>
        </section>
      </div>
    );
  }

  const timerDisplay = formatTimer(meeting.started_at, meeting.ended_at, nowSec);
  const sttDisplayName =
    settings.stt_backend === "bundled_local"
      ? runtimeStatus?.stt_model_ready
        ? "whisper-metal"
        : "apple-speech"
      : settings.stt_backend;
  const elapsedSec = Math.max(0, nowSec - meeting.started_at);
  const showLowMicWarning =
    isRecording && elapsedSec >= 4 && liveMicRms < 0.0005 && segments.length === 0;
  const canEnhanceNotes =
    !isRecording &&
    !isAiGenerating &&
    (notesDraft.trim().length > 0 || segments.length > 0);

  return (
    <div className="space-y-5">
      {(isRecording || isSimulating) && (
        <div
          className={`flex items-center justify-between rounded-2xl border px-4 py-2.5 text-xs ${
            isDictating
              ? "border-[#0A66FF]/35 bg-[#0A66FF]/10 text-[#0A66FF] dark:text-sky-200"
              : "border-rose-500/40 bg-rose-500/10 text-rose-700 dark:text-rose-200"
          }`}
        >
          <span className="inline-flex items-center gap-2.5 font-semibold">
            <span
              className={`h-2 w-2 animate-pulse rounded-full ${
                isDictating ? "bg-[#0A66FF]" : "bg-rose-500"
              }`}
            />
            {isDictating
              ? t("meeting.dictateHint")
              : isSimulating
                ? t("meeting.simActiveHud")
                : t("meeting.recordingHud")}
          </span>
          <span className="font-mono text-xs">{timerDisplay}</span>
        </div>
      )}

      {calendarCard}

      {/* Split-Pane Active Meeting Studio */}
      <div className="grid gap-5 lg:grid-cols-12">
        {/* Left Pane: Clean Paper-Like Note Sheet + Live Dictation */}
        <section className="flex flex-col rounded-3xl border border-[#E8E6E1] bg-white p-6 shadow-xs lg:col-span-7 dark:border-zinc-800 dark:bg-zinc-900/85">
          <div className="mb-4 flex flex-wrap items-center justify-between gap-2.5">
            <div className="flex items-center gap-2">
              <FileText className="h-4 w-4 text-[#0A66FF]" aria-hidden="true" />
              <label
                htmlFor="manual-notes-editor"
                className="text-sm font-semibold text-[#181613] dark:text-zinc-100"
              >
                {t("meeting.manualNotesHeading")}
              </label>
            </div>
            <div className="flex flex-wrap items-center gap-1.5">
              {(onStartDictation || onStopDictation) && (
                <button
                  type="button"
                  data-testid="note-dictate-button"
                  disabled={isSimulating || (isRecording && !isDictating)}
                  onClick={() =>
                    isDictating
                      ? onStopDictation?.(meeting.id)
                      : onStartDictation?.(meeting.id)
                  }
                  className={`inline-flex items-center gap-1.5 rounded-full px-3.5 py-1.5 text-xs font-semibold shadow-xs transition disabled:opacity-45 ${
                    isDictating
                      ? "bg-rose-600 text-white hover:bg-rose-500"
                      : "border border-[#0A66FF]/35 bg-[#0A66FF]/10 text-[#0A66FF] hover:bg-[#0A66FF]/20 dark:text-sky-300"
                  }`}
                >
                  {isDictating ? (
                    <>
                      <Square className="h-3 w-3 fill-current" aria-hidden="true" />
                      <span>{t("meeting.stopDictatingButton")}</span>
                      <span
                        aria-hidden="true"
                        className="ml-0.5 flex h-3 items-end gap-0.5"
                      >
                        <span className="helpy-eq-bar h-2 w-0.5 rounded-full bg-white" />
                        <span
                          className="helpy-eq-bar h-3 w-0.5 rounded-full bg-white"
                          style={{ animationDelay: "0.2s" }}
                        />
                        <span
                          className="helpy-eq-bar h-2.5 w-0.5 rounded-full bg-white"
                          style={{ animationDelay: "0.35s" }}
                        />
                      </span>
                    </>
                  ) : (
                    <>
                      <Mic className="h-3.5 w-3.5" aria-hidden="true" />
                      <span>{t("meeting.dictateButton")}</span>
                    </>
                  )}
                </button>
              )}

              {isDictating && (
                <span
                  data-testid="dictation-live-badge"
                  className="inline-flex items-center gap-1.5 rounded-full bg-rose-50 px-2.5 py-1 text-[11px] font-semibold text-rose-700 dark:bg-rose-500/15 dark:text-rose-300"
                >
                  <span className="h-1.5 w-1.5 animate-ping rounded-full bg-rose-500" />
                  {t("meeting.dictatingStatus")}
                </span>
              )}

              <button
                type="button"
                onClick={() => handleInsertChip(t("meeting.chipDecision"))}
                className="inline-flex items-center gap-1 rounded-full border border-[#E8E6E1] bg-[#FAF9F6] px-2.5 py-1 text-[11px] font-medium text-[#181613] transition hover:bg-[#F2F0EB] dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-300 dark:hover:bg-zinc-700"
              >
                <Plus className="h-3 w-3" aria-hidden="true" />
                {t("meeting.chipDecision")}
              </button>
              <button
                type="button"
                onClick={() => handleInsertChip(t("meeting.chipAction"))}
                className="inline-flex items-center gap-1 rounded-full border border-[#E8E6E1] bg-[#FAF9F6] px-2.5 py-1 text-[11px] font-medium text-[#181613] transition hover:bg-[#F2F0EB] dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-300 dark:hover:bg-zinc-700"
              >
                <Plus className="h-3 w-3" aria-hidden="true" />
                {t("meeting.chipAction")}
              </button>
              <button
                type="button"
                onClick={() => handleInsertChip(t("meeting.chipRisk"))}
                className="inline-flex items-center gap-1 rounded-full border border-[#E8E6E1] bg-[#FAF9F6] px-2.5 py-1 text-[11px] font-medium text-[#181613] transition hover:bg-[#F2F0EB] dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-300 dark:hover:bg-zinc-700"
              >
                <Plus className="h-3 w-3" aria-hidden="true" />
                {t("meeting.chipRisk")}
              </button>
              <span className="ml-1 text-[11px] text-stone-500 dark:text-zinc-400">
                {t(saveStatusKey)}
              </span>
              {!isRecording && onGenerateNoteInsights && (
                <button
                  type="button"
                  disabled={!canEnhanceNotes}
                  onClick={() => onGenerateNoteInsights(meeting.id)}
                  className="ml-1 inline-flex items-center gap-1.5 rounded-full bg-[#0A66FF] px-3.5 py-1.5 text-[11px] font-semibold text-white shadow-xs transition hover:bg-blue-600 disabled:opacity-45"
                >
                  <Sparkles className="h-3 w-3" aria-hidden="true" />
                  {isAiGenerating
                    ? t("meeting.enhancingWithAi")
                    : t("meeting.enhanceWithAi")}
                </button>
              )}
            </div>
          </div>

          <textarea
            id="manual-notes-editor"
            aria-label={t("meeting.manualNotesAria")}
            rows={14}
            value={notesDraft}
            onChange={(e) => handleNotesChange(e.target.value)}
            placeholder={t("meeting.manualNotesPlaceholder")}
            className="min-h-[320px] w-full flex-1 rounded-2xl border border-[#E8E6E1] bg-[#FAF9F6] p-5 font-sans text-[15px] leading-relaxed text-[#181613] placeholder:text-stone-400 focus:border-[#0A66FF] focus:bg-white focus:outline-none dark:border-zinc-800 dark:bg-zinc-950/70 dark:text-zinc-100 dark:placeholder:text-zinc-500 dark:focus:bg-zinc-950"
          />
        </section>

        {/* Right Pane: Telemetry HUD + Live Transcript */}
        <div className="space-y-5 lg:col-span-5">
          <section className="rounded-3xl border border-[#E8E6E1] bg-white p-6 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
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
                    {meeting.title || t("meeting.untitledMeeting")}
                  </span>
                </div>
              </div>
            </div>

            <div className="mt-3 inline-flex items-center gap-1.5 rounded-full border border-stone-200 bg-stone-50 px-2.5 py-1 text-[11px] text-stone-600 dark:border-zinc-800 dark:bg-zinc-950/60 dark:text-zinc-400">
              <Cpu className="h-3.5 w-3.5 text-emerald-500" aria-hidden="true" />
              <span>
                {t("meeting.llmUnloadedBadge", {
                  backend: sttDisplayName,
                  model: settings.stt_model,
                })}
              </span>
            </div>

            {showLowMicWarning && (
              <div
                role="status"
                className="mt-3 flex items-start gap-2 rounded-xl border border-amber-500/40 bg-amber-500/10 px-3 py-2 text-[11px] text-amber-800 dark:text-amber-200"
              >
                <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                <span>{t("meeting.lowMicWarning")}</span>
              </div>
            )}

            <div className="mt-3">
              <AudioMeters
                client={client}
                initialLevels={initialAudioLevels}
                isRecording={isRecording}
                isSimulating={isSimulating}
              />
            </div>
          </section>

          <section className="rounded-3xl border border-[#E8E6E1] bg-white shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
            <button
              type="button"
              onClick={() => setTranscriptExpanded((prev) => !prev)}
              className="flex w-full items-center justify-between px-5 py-3.5 text-left"
            >
              <div className="flex items-center gap-2">
                <span className="text-sm font-semibold text-stone-900 dark:text-zinc-100">
                  {t("meeting.liveTranscript")}
                </span>
                <span className="rounded-full bg-stone-100 px-2 py-0.5 text-xs text-stone-600 dark:bg-zinc-800 dark:text-zinc-300">
                  {t("meeting.segmentsCount", { count: segments.length })}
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
                    {t("meeting.waitingSpeech")}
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
                          {seg.speaker === "me"
                            ? t("meeting.speakerMe")
                            : t("meeting.speakerOthers")}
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

          {memoryRecall && memoryRecall.matches.length > 0 && (
            <section
              data-testid="active-memory-card"
              className="rounded-3xl border border-[#0A66FF]/20 bg-[#0A66FF]/5 p-5 shadow-xs dark:bg-zinc-900/80"
            >
              <div className="flex items-center gap-2">
                <Sparkles className="h-3.5 w-3.5 text-indigo-400" aria-hidden="true" />
                <h3 className="text-xs font-semibold text-stone-900 dark:text-zinc-100">
                  {t("meeting.memoryTitle")}
                </h3>
              </div>
              <ul className="mt-2.5 space-y-2">
                {memoryRecall.matches.slice(0, 2).map((match) => (
                  <li
                    key={match.meeting_id}
                    className="rounded-xl border border-stone-200/80 bg-white/80 p-2.5 text-xs dark:border-zinc-800 dark:bg-zinc-950/60"
                  >
                    <p className="font-semibold text-stone-900 dark:text-zinc-100">
                      {match.title}
                    </p>
                    {match.key_decisions[0] && (
                      <p className="mt-1 text-[11px] text-emerald-700 dark:text-emerald-300">
                        {match.key_decisions[0]}
                      </p>
                    )}
                    {match.open_action_items[0] && (
                      <p className="mt-0.5 text-[11px] text-amber-700 dark:text-amber-300">
                        {match.open_action_items[0]}
                      </p>
                    )}
                  </li>
                ))}
              </ul>
            </section>
          )}
        </div>
      </div>
    </div>
  );
}
