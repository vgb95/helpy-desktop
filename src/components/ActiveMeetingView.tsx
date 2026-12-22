import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  Calendar,
  Check,
  ChevronDown,
  ChevronUp,
  FilePlus2,
  FileText,
  MessageSquareText,
  Mic,
  Plus,
  Save,
  Sparkles,
  Square,
  Trash2,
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
  isAiGenerating?: boolean;
  settings: AppSettings;
  runtimeStatus?: LocalRuntimeStatus | null;
  upcomingEvent: CalendarEvent | null;
  preMeetingBrief: PreMeetingBrief | null;
  memoryRecall?: MemoryRecallResponse | null;
  onUpdateManualNotes: (meetingId: string, notes: string) => void;
  onSaveNoteSession?: (
    meetingId: string,
    title: string,
    notes: string
  ) => Promise<void> | void;
  onStartMeeting: (title?: string | null) => void;
  onStopMeeting?: () => void;
  onCreateSoloNote?: (title?: string | null) => void;
  onStartDictation?: (meetingId?: string | null) => void;
  onStopDictation?: (meetingId?: string | null) => void;
  onGenerateNoteInsights?: (meetingId: string) => void;
  onOpenInsights?: () => void;
  onDeleteMeeting?: (meetingId: string) => void | Promise<void>;
  onDeleteTranscriptSegment?: (
    meetingId: string,
    segmentId: number
  ) => void | Promise<void>;
  onClearTranscript?: (meetingId: string) => void | Promise<void>;
}

function RecordingTimer({
  startedAt,
  endedAt,
  isRecording,
  className = "font-mono text-2xl font-bold tracking-tight text-ink dark:text-zinc-100",
  testId,
}: {
  startedAt: number;
  endedAt: number | null;
  isRecording: boolean;
  className?: string;
  testId?: string;
}) {
  const [nowSec, setNowSec] = useState(() => Math.floor(Date.now() / 1000));

  useEffect(() => {
    if (!isRecording) {
      return;
    }
    setNowSec(Math.floor(Date.now() / 1000));
    const timer = window.setInterval(() => {
      setNowSec(Math.floor(Date.now() / 1000));
    }, 1000);
    return () => window.clearInterval(timer);
  }, [isRecording, startedAt]);

  return (
    <span data-testid={testId} className={className}>
      {formatTimer(startedAt, endedAt, nowSec)}
    </span>
  );
}

function formatTimer(
  startedAtSec: number,
  endedAtSec: number | null,
  nowSec: number
): string {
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
  isAiGenerating = false,
  settings: _settings,
  runtimeStatus: _runtimeStatus = null,
  upcomingEvent,
  preMeetingBrief,
  memoryRecall = null,
  onUpdateManualNotes,
  onSaveNoteSession,
  onStartMeeting,
  onStopMeeting,
  onCreateSoloNote,
  onStartDictation,
  onStopDictation,
  onGenerateNoteInsights,
  onOpenInsights,
  onDeleteMeeting,
  onDeleteTranscriptSegment,
  onClearTranscript,
}: ActiveMeetingViewProps) {
  const { t } = useI18n();
  const [titleDraft, setTitleDraft] = useState(meeting?.title ?? "");
  const [titleDirty, setTitleDirty] = useState(false);
  const [notesDraft, setNotesDraft] = useState(meeting?.manual_notes ?? "");
  const [hasMicSignal, setHasMicSignal] = useState(initialAudioLevels.mic_rms >= 0.0005);
  const [systemAudioActive, setSystemAudioActive] = useState(
    initialAudioLevels.system_audio_active
  );
  const [micCheckElapsed, setMicCheckElapsed] = useState(false);
  const [transcriptDrawerOpen, setTranscriptDrawerOpen] = useState(false);
  const [transcriptExpanded, setTranscriptExpanded] = useState(true);
  const [isSavingExplicit, setIsSavingExplicit] = useState(false);
  const [confirmDeleteNote, setConfirmDeleteNote] = useState(false);
  const [confirmClearTranscript, setConfirmClearTranscript] = useState(false);
  const [saveStatusKey, setSaveStatusKey] = useState<
    "meeting.synced" | "meeting.saving" | "meeting.saved" | "meeting.savedLocally"
  >("meeting.synced");

  const prevMeetingIdRef = useRef<string | null>(meeting?.id ?? null);
  const titleDraftRef = useRef(titleDraft);
  titleDraftRef.current = titleDraft;
  const notesDraftRef = useRef(notesDraft);
  notesDraftRef.current = notesDraft;
  const notesDebounceRef = useRef<number | null>(null);
  const titleDebounceRef = useRef<number | null>(null);
  const lastLocalSentNotesRef = useRef<string>(meeting?.manual_notes ?? "");
  const lastServerNotesRef = useRef<string>(meeting?.manual_notes ?? "");
  const notesTextareaRef = useRef<HTMLTextAreaElement | null>(null);
  const meetingIdRef = useRef<string | null>(meeting?.id ?? null);
  meetingIdRef.current = meeting?.id ?? null;
  const pendingNotesRef = useRef<{ meetingId: string; value: string } | null>(null);
  const pendingTitleRef = useRef<{ meetingId: string; value: string } | null>(null);
  const onUpdateManualNotesRef = useRef(onUpdateManualNotes);
  onUpdateManualNotesRef.current = onUpdateManualNotes;
  const onSaveNoteSessionRef = useRef(onSaveNoteSession);
  onSaveNoteSessionRef.current = onSaveNoteSession;
  const flushPendingWritesRef = useRef<() => void>(() => {});

  useEffect(() => {
    const currentId = meeting?.id ?? null;
    if (prevMeetingIdRef.current !== currentId) {
      flushPendingWritesRef.current();
      prevMeetingIdRef.current = currentId;
      setTitleDraft(meeting?.title ?? "");
      setTitleDirty(false);
      setConfirmDeleteNote(false);
      setTranscriptDrawerOpen(false);
      const nextNotes = meeting?.manual_notes ?? "";
      lastLocalSentNotesRef.current = nextNotes;
      lastServerNotesRef.current = nextNotes;
      setNotesDraft(nextNotes);
    } else if (!titleDirty) {
      setTitleDraft(meeting?.title ?? "");
    }
  }, [meeting?.id, meeting?.title, meeting?.manual_notes, titleDirty]);

  useEffect(() => {
    const incomingNotes = meeting?.manual_notes ?? "";
    const prevServerNotes = lastServerNotesRef.current;
    lastServerNotesRef.current = incomingNotes;

    if (incomingNotes === notesDraftRef.current) {
      return;
    }
    if (incomingNotes === lastLocalSentNotesRef.current) {
      return;
    }
    if (isDictating) {
      const hasPendingUserEdit =
        notesDebounceRef.current !== null ||
        notesDraftRef.current !== lastLocalSentNotesRef.current;
      if (!hasPendingUserEdit) {
        notesDraftRef.current = incomingNotes;
        lastLocalSentNotesRef.current = incomingNotes;
        setNotesDraft(incomingNotes);
        const el = notesTextareaRef.current;
        if (el) {
          el.scrollTop = el.scrollHeight;
        }
        return;
      }
      // Preserve live typing while appending only newly dictated speech delta.
      const delta = incomingNotes.startsWith(prevServerNotes)
        ? incomingNotes.slice(prevServerNotes.length).trim()
        : "";
      if (delta && !notesDraftRef.current.includes(delta)) {
        const trimmed = notesDraftRef.current.trimEnd();
        const combined = trimmed ? `${trimmed} ${delta}` : delta;
        notesDraftRef.current = combined;
        setNotesDraft(combined);
        const el = notesTextareaRef.current;
        if (el) {
          el.scrollTop = el.scrollHeight;
        }
      }
      return;
    }
    if (notesDebounceRef.current === null) {
      notesDraftRef.current = incomingNotes;
      lastLocalSentNotesRef.current = incomingNotes;
      setNotesDraft(incomingNotes);
    }
  }, [meeting?.id, meeting?.manual_notes, isDictating]);

  useEffect(() => {
    return () => {
      flushPendingWritesRef.current();
    };
  }, []);

  useEffect(() => {
    if (!isRecording) {
      setMicCheckElapsed(false);
      setHasMicSignal(initialAudioLevels.mic_rms >= 0.0005);
      setSystemAudioActive(initialAudioLevels.system_audio_active);
      return;
    }
    setHasMicSignal(initialAudioLevels.mic_rms >= 0.0005);
    setSystemAudioActive(initialAudioLevels.system_audio_active);
    setMicCheckElapsed(false);
    const warnTimer = window.setTimeout(() => {
      setMicCheckElapsed(true);
    }, 4000);
    let mounted = true;
    let unlisten: (() => void) | undefined;
    void client
      .onAudioLevels((levels) => {
        if (!mounted) {
          return;
        }
        if (levels.mic_rms >= 0.0005) {
          setHasMicSignal(true);
        }
        setSystemAudioActive(levels.system_audio_active);
      })
      .then((fn) => {
        unlisten = fn;
      });
    return () => {
      mounted = false;
      window.clearTimeout(warnTimer);
      if (unlisten) {
        unlisten();
      }
    };
  }, [
    client,
    initialAudioLevels.mic_rms,
    initialAudioLevels.system_audio_active,
    isRecording,
  ]);

  const flushPendingNotes = useCallback(() => {
    const pending = pendingNotesRef.current;
    if (!pending) {
      return;
    }
    pendingNotesRef.current = null;
    if (notesDebounceRef.current !== null) {
      window.clearTimeout(notesDebounceRef.current);
      notesDebounceRef.current = null;
    }
    lastLocalSentNotesRef.current = pending.value;
    onUpdateManualNotesRef.current(pending.meetingId, pending.value);
    if (meetingIdRef.current === pending.meetingId) {
      setSaveStatusKey("meeting.savedLocally");
    }
  }, []);

  const flushPendingTitle = useCallback(() => {
    const pending = pendingTitleRef.current;
    if (!pending) {
      return;
    }
    pendingTitleRef.current = null;
    if (titleDebounceRef.current !== null) {
      window.clearTimeout(titleDebounceRef.current);
      titleDebounceRef.current = null;
    }
    const save = onSaveNoteSessionRef.current;
    if (!save) {
      if (meetingIdRef.current === pending.meetingId) {
        setTitleDirty(false);
        setSaveStatusKey("meeting.savedLocally");
      }
      return;
    }
    void Promise.resolve(save(pending.meetingId, pending.value, notesDraftRef.current))
      .then(() => {
        if (
          meetingIdRef.current === pending.meetingId &&
          pendingTitleRef.current === null
        ) {
          setTitleDirty(false);
          setSaveStatusKey("meeting.saved");
        }
      })
      .catch(() => {
        // The App error banner reports the failed write; never claim it was saved.
      });
  }, []);

  flushPendingWritesRef.current = () => {
    flushPendingNotes();
    flushPendingTitle();
  };

  const handleExplicitSave = useCallback(async () => {
    if (!meeting) {
      return;
    }
    pendingNotesRef.current = null;
    pendingTitleRef.current = null;
    if (notesDebounceRef.current !== null) {
      window.clearTimeout(notesDebounceRef.current);
      notesDebounceRef.current = null;
    }
    if (titleDebounceRef.current !== null) {
      window.clearTimeout(titleDebounceRef.current);
      titleDebounceRef.current = null;
    }
    setIsSavingExplicit(true);
    setSaveStatusKey("meeting.saving");
    try {
      const latestTitle = titleDraftRef.current;
      const latestNotes = notesDraftRef.current;
      lastLocalSentNotesRef.current = latestNotes;
      if (onSaveNoteSession) {
        await onSaveNoteSession(meeting.id, latestTitle, latestNotes);
      } else {
        onUpdateManualNotes(meeting.id, latestNotes);
      }
      setTitleDirty(false);
      setSaveStatusKey("meeting.saved");
    } catch {
      // The App error banner reports the failed write; keep the editing state.
    } finally {
      setIsSavingExplicit(false);
    }
  }, [meeting, onSaveNoteSession, onUpdateManualNotes]);

  // Cmd/Ctrl+S keyboard shortcut for explicit Save
  useEffect(() => {
    if (!meeting) {
      return;
    }
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "s") {
        e.preventDefault();
        void handleExplicitSave();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [handleExplicitSave, meeting]);

  const handleNotesChange = (value: string) => {
    notesDraftRef.current = value;
    setNotesDraft(value);
    if (!meeting) {
      return;
    }
    setSaveStatusKey("meeting.saving");
    if (notesDebounceRef.current !== null) {
      window.clearTimeout(notesDebounceRef.current);
    }
    pendingNotesRef.current = { meetingId: meeting.id, value };
    notesDebounceRef.current = window.setTimeout(() => {
      notesDebounceRef.current = null;
      flushPendingNotes();
    }, 650);
  };

  const handleTitleChange = (nextTitle: string) => {
    titleDraftRef.current = nextTitle;
    setTitleDraft(nextTitle);
    setTitleDirty(true);
    if (!meeting) {
      return;
    }
    setSaveStatusKey("meeting.saving");
    if (titleDebounceRef.current !== null) {
      window.clearTimeout(titleDebounceRef.current);
    }
    pendingTitleRef.current = { meetingId: meeting.id, value: nextTitle };
    titleDebounceRef.current = window.setTimeout(() => {
      titleDebounceRef.current = null;
      flushPendingTitle();
    }, 650);
  };

  useEffect(() => {
    const handleFlushSignal = () => {
      flushPendingWritesRef.current();
    };
    window.addEventListener("helpy:flush-notes", handleFlushSignal);
    return () => window.removeEventListener("helpy:flush-notes", handleFlushSignal);
  }, []);

  const handleInsertChip = (prefix: string) => {
    const line = `${notesDraft.trim() ? "\n" : ""}- ${prefix}: `;
    handleNotesChange(`${notesDraft}${line}`);
  };

  const eventAttendees = upcomingEvent?.attendees ?? [];
  const briefOpenItems = preMeetingBrief?.open_action_items ?? [];

  const calendarCard = upcomingEvent && (
    <section
      data-testid="calendar-brief-card"
      className="rounded-2xl border border-indigo-500/25 bg-indigo-500/5 p-5 shadow-2xs dark:border-indigo-500/30 dark:bg-zinc-900/80"
    >
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex items-start gap-3">
          <div className="mt-0.5 flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-indigo-500/15 text-indigo-500">
            <Calendar className="h-4 w-4" aria-hidden="true" />
          </div>
          <div>
            <p className="text-[11px] font-semibold tracking-wide text-indigo-500 uppercase dark:text-indigo-400">
              {t("meeting.calendarPrefix")} · {formatEventTime(upcomingEvent.start_at)} -{" "}
              {formatEventTime(upcomingEvent.end_at)}
            </p>
            <h3 className="mt-0.5 text-sm font-semibold text-ink dark:text-zinc-100">
              {upcomingEvent.title}
            </h3>
            {eventAttendees.length > 0 && (
              <p className="mt-0.5 text-xs text-muted dark:text-zinc-400">
                {t("meeting.attendees")}:{" "}
                {eventAttendees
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
            <p className="text-[#37352f] dark:text-zinc-300">
              <strong className="text-ink dark:text-zinc-100">
                {t("meeting.lastContext")}
              </strong>{" "}
              {preMeetingBrief.last_summary}
            </p>
          )}
          {briefOpenItems.length > 0 && (
            <div>
              <p className="font-semibold text-ink dark:text-zinc-200">
                {t("meeting.openFollowUps", {
                  count: briefOpenItems.length,
                })}
              </p>
              <ul className="mt-1 list-disc space-y-0.5 pl-4 text-subtle dark:text-zinc-400">
                {briefOpenItems.slice(0, 3).map((item, idx) => (
                  <li key={`${item}-${idx}`}>{item}</li>
                ))}
              </ul>
            </div>
          )}
        </div>
      )}
    </section>
  );

  const wordCount = useMemo(() => {
    const trimmed = notesDraft.trim();
    return trimmed ? trimmed.split(/\s+/).length : 0;
  }, [notesDraft]);

  if (!meeting) {
    return (
      <div className="space-y-6">
        {/* Welcoming Greeting Card with Animated Helpy Mascot */}
        <section
          data-testid="welcome-greeting-card"
          className="helpy-animate-fade-up flex flex-wrap items-center justify-between gap-4 rounded-3xl border border-line bg-white p-6 shadow-2xs dark:border-zinc-800 dark:bg-zinc-900/85"
        >
          <div className="flex items-center gap-4">
            <HelpyMascot mood="waving" size="md" showGlow />
            <div>
              <h2 className="text-base font-bold tracking-tight text-ink dark:text-zinc-100">
                {t("meeting.greetingTitle")}
              </h2>
              <p className="mt-1 max-w-xl text-xs leading-relaxed text-subtle dark:text-zinc-400">
                {t("meeting.greetingBody")}
              </p>
            </div>
          </div>
        </section>

        {calendarCard}

        <section className="grid gap-5 md:grid-cols-2">
          <div className="flex flex-col justify-between rounded-3xl border border-line bg-white p-6 shadow-2xs transition hover:-translate-y-0.5 hover:shadow-sm dark:border-zinc-800 dark:bg-zinc-900/85">
            <div>
              <div className="flex h-11 w-11 items-center justify-center rounded-2xl bg-ink/8 text-ink dark:bg-indigo-500/15 dark:text-indigo-400">
                <Mic className="h-5 w-5" aria-hidden="true" />
              </div>
              <h2 className="mt-4 text-base font-semibold text-ink dark:text-zinc-100">
                {t("meeting.startLiveTitle")}
              </h2>
              <p className="mt-1.5 text-xs leading-relaxed text-subtle dark:text-zinc-400">
                {t("meeting.startLiveDesc")}
              </p>
            </div>

            <button
              type="button"
              onClick={() => onStartMeeting(null)}
              className="mt-6 inline-flex w-fit items-center gap-2 rounded-full bg-ink px-5 py-2.5 text-xs font-semibold text-white shadow-xs transition hover:bg-stone-800 dark:bg-indigo-600 dark:hover:bg-indigo-500"
            >
              <Mic className="h-4 w-4" aria-hidden="true" />
              {t("meeting.startRecording")}
            </button>
          </div>

          <div className="flex flex-col justify-between rounded-3xl border border-brand/25 bg-white p-6 shadow-2xs transition hover:-translate-y-0.5 hover:shadow-sm dark:border-sky-500/30 dark:bg-zinc-900/85">
            <div>
              <div className="flex items-center justify-between gap-2">
                <div className="flex h-11 w-11 items-center justify-center rounded-2xl bg-brand/12 text-brand">
                  <FilePlus2 className="h-5 w-5" aria-hidden="true" />
                </div>
                <span className="rounded-full border border-brand/25 bg-brand/10 px-2.5 py-0.5 text-[11px] font-semibold text-brand dark:text-sky-300">
                  {t("meeting.soloNoteBadge")}
                </span>
              </div>
              <h2 className="mt-4 text-base font-semibold text-ink dark:text-zinc-100">
                {t("meeting.soloNoteTitle")}
              </h2>
              <p className="mt-1.5 text-xs leading-relaxed text-subtle dark:text-zinc-400">
                {t("meeting.soloNoteDesc")}
              </p>
            </div>

            <div className="mt-6 flex flex-wrap items-center gap-2">
              {onCreateSoloNote && (
                <button
                  type="button"
                  onClick={() => onCreateSoloNote(null)}
                  className="inline-flex items-center gap-2 rounded-full bg-brand px-4 py-2.5 text-xs font-semibold text-white shadow-xs transition hover:bg-blue-600"
                >
                  <FilePlus2 className="h-4 w-4" aria-hidden="true" />
                  {t("meeting.soloNoteCta")}
                </button>
              )}
              {onStartDictation && (
                <button
                  type="button"
                  onClick={() => onStartDictation(null)}
                  className="inline-flex items-center gap-1.5 rounded-full border border-line bg-paper px-3.5 py-2.5 text-xs font-semibold text-ink transition hover:bg-paper-hover dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-200 dark:hover:bg-zinc-800"
                >
                  <Mic className="h-3.5 w-3.5 text-brand" aria-hidden="true" />
                  {t("meeting.dictateNoteCta")}
                </button>
              )}
            </div>
          </div>
        </section>
      </div>
    );
  }

  const safeSegments = segments ?? [];
  const showLowMicWarning =
    isRecording && micCheckElapsed && !hasMicSignal && safeSegments.length === 0;
  const canEnhanceNotes =
    !isRecording &&
    !isAiGenerating &&
    (notesDraft.trim().length > 0 || safeSegments.length > 0);
  const memoryMatches = memoryRecall?.matches ?? [];
  const hasInsights = Boolean(meeting.insights_json);
  const showRightRail =
    isRecording ||
    isAiGenerating ||
    safeSegments.length > 0 ||
    memoryMatches.length > 0 ||
    transcriptDrawerOpen;

  const applyStarterTemplate = (body: string) => {
    handleNotesChange(body);
    notesTextareaRef.current?.focus();
  };

  return (
    <div className="space-y-5">
      {isRecording && (
        <div
          className={`flex flex-wrap items-center justify-between gap-3 rounded-2xl border px-4 py-2.5 text-xs ${
            isDictating
              ? "border-brand/35 bg-brand/10 text-brand dark:text-sky-200"
              : "border-rose-500/40 bg-rose-500/10 text-rose-700 dark:text-rose-200"
          }`}
        >
          <span className="inline-flex items-center gap-2.5 font-semibold">
            <span
              className={`h-2 w-2 animate-pulse rounded-full motion-reduce:animate-none ${
                isDictating ? "bg-brand" : "bg-rose-500"
              }`}
            />
            {isDictating ? t("meeting.dictateHint") : t("meeting.recordingHud")}
          </span>
          <div className="flex items-center gap-3">
            <RecordingTimer
              startedAt={meeting.started_at}
              endedAt={meeting.ended_at}
              isRecording={isRecording}
              className="font-mono text-xs font-semibold"
            />
            {!isDictating && onStopMeeting && (
              <button
                type="button"
                data-testid="active-stop-summarize-button"
                onClick={onStopMeeting}
                className="inline-flex items-center gap-1.5 rounded-full bg-rose-600 px-3 py-1 text-[11px] font-semibold text-white shadow-2xs transition hover:bg-rose-500"
              >
                <Square className="h-3 w-3 fill-current" aria-hidden="true" />
                {t("meeting.stopAndSummarize")}
              </button>
            )}
          </div>
        </div>
      )}

      {isRecording && !isDictating && !systemAudioActive && (
        <div
          role="status"
          data-testid="system-audio-warning"
          className="flex items-start gap-2 rounded-2xl border border-amber-500/40 bg-amber-500/10 px-4 py-2.5 text-xs text-amber-800 dark:text-amber-200"
        >
          <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
          <span>{t("meeting.systemAudioWarning")}</span>
        </div>
      )}

      {calendarCard}

      {/* Adaptive Focus Workspace: Single centered sheet when quiet, split-pane when active */}
      <div className={showRightRail ? "grid gap-5 lg:grid-cols-12" : "mx-auto max-w-3xl"}>
        {/* Left/Primary Pane: Notion-Style Editable Title + Sheet + Explicit Save + Dictation */}
        <section
          className={`flex flex-col rounded-3xl border border-line bg-white p-7 shadow-2xs dark:border-zinc-800 dark:bg-zinc-900/85 ${
            showRightRail ? "lg:col-span-8" : "w-full"
          }`}
        >
          {/* Document Header: Title Input + Segmented Notes/Summary Switcher + Explicit Save */}
          <div className="mb-4 flex flex-wrap items-start justify-between gap-3 border-b border-line pb-3.5 dark:border-zinc-800">
            <div className="min-w-0 flex-1">
              <input
                type="text"
                data-testid="note-title-input"
                aria-label={t("meeting.titlePlaceholder")}
                value={titleDraft}
                onChange={(e) => handleTitleChange(e.target.value)}
                onBlur={flushPendingTitle}
                placeholder={t("meeting.titlePlaceholder")}
                className="w-full bg-transparent text-2xl font-bold tracking-tight text-ink placeholder:text-stone-300 focus:outline-none dark:text-zinc-100 dark:placeholder:text-zinc-600"
              />
            </div>

            <div className="flex shrink-0 flex-wrap items-center gap-2">
              {!showRightRail && (
                <button
                  type="button"
                  data-testid="toggle-transcript-drawer-button"
                  onClick={() => setTranscriptDrawerOpen(true)}
                  className="inline-flex items-center gap-1.5 rounded-full border border-line bg-white px-3 py-1.5 text-xs font-medium text-subtle transition hover:bg-paper dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800"
                >
                  <MessageSquareText className="h-3.5 w-3.5 text-brand" aria-hidden="true" />
                  <span>{t("meeting.transcriptToggle")}</span>
                </button>
              )}
              {hasInsights && onOpenInsights && (
                <div
                  data-testid="session-view-switcher"
                  className="inline-flex items-center gap-0.5 rounded-full border border-line bg-paper p-0.5 dark:border-zinc-800 dark:bg-zinc-950"
                >
                  <button
                    type="button"
                    aria-pressed="true"
                    className="rounded-full bg-white px-2.5 py-1 text-[11px] font-semibold text-ink shadow-2xs dark:bg-zinc-800 dark:text-zinc-100"
                  >
                    {t("meeting.viewNotes")}
                  </button>
                  <button
                    type="button"
                    aria-pressed="false"
                    onClick={onOpenInsights}
                    className="rounded-full px-2.5 py-1 text-[11px] font-medium text-muted hover:text-ink dark:text-zinc-400 dark:hover:text-zinc-100"
                  >
                    {t("meeting.viewSummary")}
                  </button>
                </div>
              )}

              <button
                type="button"
                data-testid="save-note-button"
                disabled={isSavingExplicit}
                onClick={() => void handleExplicitSave()}
                className="inline-flex items-center gap-1.5 rounded-full border border-line bg-paper px-3 py-1.5 text-xs font-semibold text-ink transition hover:bg-[#EFECE6] disabled:opacity-50 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100 dark:hover:bg-zinc-700"
              >
                {saveStatusKey === "meeting.saved" ? (
                  <Check className="h-3.5 w-3.5 text-emerald-500" aria-hidden="true" />
                ) : (
                  <Save className="h-3.5 w-3.5 text-brand" aria-hidden="true" />
                )}
                <span>{t("meeting.saveButton")}</span>
              </button>

              {onCreateSoloNote && (
                <button
                  type="button"
                  data-testid="workspace-new-note-button"
                  disabled={isRecording}
                  onClick={() => onCreateSoloNote(null)}
                  className="inline-flex items-center gap-1 rounded-full border border-line bg-white px-3 py-1.5 text-xs font-semibold text-ink transition hover:bg-paper disabled:opacity-45 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100 dark:hover:bg-zinc-800"
                >
                  <FilePlus2 className="h-3.5 w-3.5 text-brand" aria-hidden="true" />
                  <span>{t("meeting.newNoteButton")}</span>
                </button>
              )}

              {onDeleteMeeting && (
                confirmDeleteNote ? (
                  <div className="inline-flex items-center gap-1">
                    <button
                      type="button"
                      data-testid="confirm-delete-note-button"
                      disabled={isRecording}
                      onClick={() => {
                        setConfirmDeleteNote(false);
                        void onDeleteMeeting(meeting.id);
                      }}
                      className="rounded-full bg-rose-600 px-2.5 py-1 text-[11px] font-semibold text-white transition hover:bg-rose-500 disabled:opacity-45"
                    >
                      {t("meeting.confirmDeleteNote")}
                    </button>
                    <button
                      type="button"
                      onClick={() => setConfirmDeleteNote(false)}
                      className="rounded-full border border-line px-2.5 py-1 text-[11px] font-medium text-muted hover:bg-paper-hover hover:text-ink dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-zinc-800 dark:hover:text-zinc-100"
                    >
                      {t("meeting.cancelDelete")}
                    </button>
                  </div>
                ) : (
                  <button
                    type="button"
                    data-testid="delete-note-button"
                    disabled={isRecording}
                    onClick={() => setConfirmDeleteNote(true)}
                    className="inline-flex items-center gap-1 rounded-full border border-line bg-white px-2.5 py-1.5 text-xs font-medium text-rose-600 transition hover:bg-rose-50 disabled:opacity-45 dark:border-zinc-700 dark:bg-zinc-900 dark:text-rose-400 dark:hover:bg-rose-500/15"
                  >
                    <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                    <span>{t("meeting.deleteNoteButton")}</span>
                  </button>
                )
              )}
            </div>
          </div>

          {isDictating && (
            <div
              data-testid="live-dictation-stream-pill"
              className="mb-3 inline-flex w-fit items-center gap-2 rounded-full border border-brand/30 bg-brand/10 px-3 py-1 text-[11px] font-semibold text-brand dark:text-sky-300"
            >
              <span className="h-2 w-2 animate-pulse rounded-full bg-brand motion-reduce:animate-none" />
              <span>{t("meeting.dictatingLivePill")}</span>
            </div>
          )}

          {/* Formatting & Dictation Toolbar */}
          <div className="mb-3.5 flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-1.5">
              <FileText className="h-3.5 w-3.5 text-brand" aria-hidden="true" />
              <label
                htmlFor="manual-notes-editor"
                className="text-xs font-semibold text-subtle dark:text-zinc-300"
              >
                {t("meeting.manualNotesHeading")}
              </label>
              <span
                data-testid="save-status-label"
                aria-live="polite"
                className={`ml-1 text-[11px] font-medium ${
                  saveStatusKey === "meeting.saved"
                    ? "text-emerald-600 dark:text-emerald-400"
                    : "text-muted dark:text-zinc-400"
                }`}
              >
                {t(saveStatusKey)}
              </span>
            </div>

            <div className="flex flex-wrap items-center gap-1.5">
              {(onStartDictation || onStopDictation) && (
                <button
                  type="button"
                  data-testid="note-dictate-button"
                  disabled={isRecording && !isDictating}
                  onClick={() => {
                    flushPendingNotes();
                    if (isDictating) {
                      onStopDictation?.(meeting.id);
                    } else {
                      onStartDictation?.(meeting.id);
                    }
                  }}
                  className={`inline-flex items-center gap-1.5 rounded-full px-3 py-1 text-xs font-semibold shadow-2xs transition disabled:opacity-45 ${
                    isDictating
                      ? "bg-rose-600 text-white hover:bg-rose-500"
                      : "border border-brand/35 bg-brand/10 text-brand hover:bg-brand/20 dark:text-sky-300"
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
                  <span className="h-1.5 w-1.5 animate-ping rounded-full bg-rose-500 motion-reduce:animate-none" />
                  {t("meeting.dictatingStatus")}
                </span>
              )}

              <button
                type="button"
                onClick={() => handleInsertChip(t("meeting.chipDecision"))}
                className="inline-flex items-center gap-1 rounded-full border border-line bg-paper px-2.5 py-1 text-[11px] font-medium text-ink transition hover:bg-paper-hover dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-300 dark:hover:bg-zinc-700"
              >
                <Plus className="h-3 w-3" aria-hidden="true" />
                {t("meeting.chipDecision")}
              </button>
              <button
                type="button"
                onClick={() => handleInsertChip(t("meeting.chipAction"))}
                className="inline-flex items-center gap-1 rounded-full border border-line bg-paper px-2.5 py-1 text-[11px] font-medium text-ink transition hover:bg-paper-hover dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-300 dark:hover:bg-zinc-700"
              >
                <Plus className="h-3 w-3" aria-hidden="true" />
                {t("meeting.chipAction")}
              </button>
              <button
                type="button"
                onClick={() => handleInsertChip(t("meeting.chipRisk"))}
                className="inline-flex items-center gap-1 rounded-full border border-line bg-paper px-2.5 py-1 text-[11px] font-medium text-ink transition hover:bg-paper-hover dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-300 dark:hover:bg-zinc-700"
              >
                <Plus className="h-3 w-3" aria-hidden="true" />
                {t("meeting.chipRisk")}
              </button>

              {!isRecording && onGenerateNoteInsights && (
                <button
                  type="button"
                  disabled={!canEnhanceNotes}
                  onClick={() => {
                    flushPendingNotes();
                    onGenerateNoteInsights(meeting.id);
                  }}
                  className="inline-flex items-center gap-1.5 rounded-full bg-brand px-3.5 py-1 text-[11px] font-semibold text-white shadow-2xs transition hover:bg-blue-600 disabled:opacity-45"
                >
                  <Sparkles className="h-3 w-3" aria-hidden="true" />
                  {isAiGenerating
                    ? t("meeting.enhancingWithAi")
                    : t("meeting.enhanceWithAi")}
                </button>
              )}
            </div>
          </div>

          {!notesDraft.trim() && !isRecording && !isDictating && (
            <div
              data-testid="quick-starters-row"
              className="mb-3 flex flex-wrap items-center gap-1.5"
            >
              <span className="text-[11px] font-medium text-muted dark:text-zinc-400">
                {t("meeting.quickStartersTitle")}
              </span>
              <button
                type="button"
                onClick={() => applyStarterTemplate(t("meeting.starterClientCallBody"))}
                className="rounded-full border border-line bg-paper px-2.5 py-1 text-[11px] font-medium text-ink transition hover:border-brand/40 hover:text-brand dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-300"
              >
                {t("meeting.starterClientCall")}
              </button>
              <button
                type="button"
                onClick={() => applyStarterTemplate(t("meeting.starterOneOnOneBody"))}
                className="rounded-full border border-line bg-paper px-2.5 py-1 text-[11px] font-medium text-ink transition hover:border-brand/40 hover:text-brand dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-300"
              >
                {t("meeting.starterOneOnOne")}
              </button>
              <button
                type="button"
                onClick={() => applyStarterTemplate(t("meeting.starterMemoBody"))}
                className="rounded-full border border-line bg-paper px-2.5 py-1 text-[11px] font-medium text-ink transition hover:border-brand/40 hover:text-brand dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-300"
              >
                {t("meeting.starterMemo")}
              </button>
            </div>
          )}

          <textarea
            ref={notesTextareaRef}
            id="manual-notes-editor"
            aria-label={t("meeting.manualNotesAria")}
            rows={14}
            value={notesDraft}
            onChange={(e) => handleNotesChange(e.target.value)}
            onBlur={flushPendingNotes}
            placeholder={t("meeting.manualNotesPlaceholder")}
            className="min-h-[340px] w-full flex-1 rounded-2xl border border-line bg-paper p-5 font-sans text-[15px] leading-relaxed text-ink placeholder:text-stone-400 focus:border-brand focus:bg-white focus:outline-none dark:border-zinc-800 dark:bg-zinc-950/70 dark:text-zinc-100 dark:placeholder:text-zinc-500 dark:focus:bg-zinc-950"
          />

          <div className="mt-2.5 flex items-center justify-between text-[11px] text-muted dark:text-zinc-500">
            <span>{t("meeting.wordsCount", { count: wordCount })}</span>
            {isAiGenerating && (
              <span className="inline-flex items-center gap-1.5 font-medium text-brand">
                <Sparkles className="h-3 w-3 animate-pulse" aria-hidden="true" />
                {t("meeting.generatingCardTitle")}
              </span>
            )}
          </div>
        </section>

        {/* Right Pane: Shown when recording, transcript has content, memory recalled, or toggled open */}
        {showRightRail && (
          <div className="space-y-5 lg:col-span-4">
            {isAiGenerating && (
              <section
                data-testid="ai-generating-shimmer"
                className="rounded-3xl border border-brand/25 bg-brand/5 p-5 dark:bg-zinc-900/85"
              >
                <div className="flex items-center gap-2 text-xs font-semibold text-brand dark:text-sky-300">
                  <Sparkles className="h-4 w-4 animate-pulse" aria-hidden="true" />
                  <span>{t("meeting.generatingCardTitle")}</span>
                </div>
                <p className="mt-1.5 text-[11px] leading-relaxed text-subtle dark:text-zinc-400">
                  {t("meeting.generatingCardSubtitle")}
                </p>
                <div className="mt-3 space-y-2">
                  <div className="h-2.5 w-3/4 animate-pulse rounded-full bg-brand/15" />
                  <div className="h-2.5 w-full animate-pulse rounded-full bg-brand/10" />
                </div>
              </section>
            )}

            {(isRecording || safeSegments.length > 0) && (
              <section className="rounded-3xl border border-line bg-white p-5 shadow-2xs dark:border-zinc-800 dark:bg-zinc-900/85">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-2.5">
                    <RecordingTimer
                      testId="meeting-timer"
                      startedAt={meeting.started_at}
                      endedAt={meeting.ended_at}
                      isRecording={isRecording}
                    />
                    <span className="max-w-[160px] truncate rounded-md bg-paper px-2 py-0.5 text-xs font-medium text-subtle dark:bg-zinc-800 dark:text-zinc-300">
                      {titleDraft.trim() || meeting.title || t("meeting.untitledMeeting")}
                    </span>
                  </div>
                  {!isRecording && transcriptDrawerOpen && safeSegments.length === 0 && (
                    <button
                      type="button"
                      onClick={() => setTranscriptDrawerOpen(false)}
                      className="text-[11px] font-medium text-muted hover:text-ink dark:text-zinc-400"
                    >
                      {t("common.close")}
                    </button>
                  )}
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
                    compact
                  />
                </div>
              </section>
            )}

          <section className="rounded-3xl border border-line bg-white shadow-2xs dark:border-zinc-800 dark:bg-zinc-900/85">
            <div className="flex items-center justify-between px-5 py-3.5">
              <button
                type="button"
                onClick={() => setTranscriptExpanded((prev) => !prev)}
                aria-expanded={transcriptExpanded}
                aria-controls="live-transcript-panel"
                className="flex flex-1 items-center gap-2 text-left"
              >
                <span className="text-sm font-semibold text-ink dark:text-zinc-100">
                  {t("meeting.liveTranscript")}
                </span>
                <span className="rounded-full bg-paper px-2 py-0.5 text-xs text-subtle dark:bg-zinc-800 dark:text-zinc-300">
                  {t("meeting.segmentsCount", { count: safeSegments.length })}
                </span>
              </button>
              <div className="flex items-center gap-2">
                {onClearTranscript && safeSegments.length > 0 && (
                  confirmClearTranscript ? (
                    <div className="flex items-center gap-1">
                      <button
                        type="button"
                        data-testid="confirm-clear-transcript-button"
                        disabled={isRecording}
                        onClick={() => {
                          setConfirmClearTranscript(false);
                          void onClearTranscript(meeting.id);
                        }}
                        className="rounded-full bg-rose-600 px-2.5 py-1 text-[11px] font-semibold text-white transition hover:bg-rose-500 disabled:opacity-45"
                      >
                        {t("meeting.confirmClearTranscript")}
                      </button>
                      <button
                        type="button"
                        onClick={() => setConfirmClearTranscript(false)}
                        className="rounded-full border border-line px-2.5 py-1 text-[11px] font-medium text-muted hover:bg-paper-hover hover:text-ink dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-zinc-800 dark:hover:text-zinc-100"
                      >
                        {t("common.cancel")}
                      </button>
                    </div>
                  ) : (
                    <button
                      type="button"
                      data-testid="clear-transcript-button"
                      disabled={isRecording}
                      onClick={() => setConfirmClearTranscript(true)}
                      className="rounded-full border border-line px-2.5 py-1 text-[11px] font-medium text-rose-600 transition hover:bg-rose-50 disabled:opacity-45 dark:border-zinc-700 dark:text-rose-400 dark:hover:bg-rose-500/15"
                    >
                      {t("meeting.clearTranscript")}
                    </button>
                  )
                )}
                <button
                  type="button"
                  onClick={() => setTranscriptExpanded((prev) => !prev)}
                  aria-expanded={transcriptExpanded}
                  aria-controls="live-transcript-panel"
                  aria-label={t("meeting.liveTranscript")}
                  className="p-0.5 text-stone-500 dark:text-zinc-400"
                >
                  {transcriptExpanded ? (
                    <ChevronUp className="h-4 w-4" aria-hidden="true" />
                  ) : (
                    <ChevronDown className="h-4 w-4" aria-hidden="true" />
                  )}
                </button>
              </div>
            </div>

            {transcriptExpanded && (
              <div
                id="live-transcript-panel"
                aria-live="polite"
                className="max-h-72 overflow-y-auto border-t border-line px-4 py-3.5 dark:border-zinc-800"
              >
                {safeSegments.length === 0 ? (
                  <p className="text-xs text-muted dark:text-zinc-400">
                    {t("meeting.waitingSpeech")}
                  </p>
                ) : (
                  <ul className="space-y-2">
                    {safeSegments.map((seg) => (
                      <li
                        key={seg.id}
                        className="flex items-start gap-2.5 rounded-xl bg-paper px-3 py-2 dark:bg-zinc-950/60"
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
                          <button
                            type="button"
                            onClick={() =>
                              handleNotesChange(
                                `${notesDraft.trim() ? `${notesDraft}\n` : ""}> ${seg.text}`
                              )
                            }
                            title={t("meeting.clickToInsertQuote")}
                            className="text-left text-xs leading-relaxed text-ink transition hover:text-brand dark:text-zinc-200 dark:hover:text-sky-300"
                          >
                            {seg.text}
                          </button>
                        </div>
                        {onDeleteTranscriptSegment && (
                          <button
                            type="button"
                            disabled={isRecording}
                            data-testid={`delete-segment-${seg.id}`}
                            aria-label={t("meeting.deleteSegmentAria")}
                            onClick={() =>
                              void onDeleteTranscriptSegment(meeting.id, seg.id)
                            }
                            className="shrink-0 rounded-md p-1 text-stone-400 transition hover:bg-rose-50 hover:text-rose-600 disabled:opacity-35 dark:text-zinc-500 dark:hover:bg-rose-500/15 dark:hover:text-rose-300"
                          >
                            <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                          </button>
                        )}
                      </li>
                    ))}
                  </ul>
                )}
              </div>
            )}
          </section>

          {memoryMatches.length > 0 && (
            <section
              data-testid="active-memory-card"
              className="rounded-3xl border border-brand/20 bg-brand/5 p-5 shadow-2xs dark:bg-zinc-900/80"
            >
              <div className="flex items-center gap-2">
                <Sparkles className="h-3.5 w-3.5 text-brand" aria-hidden="true" />
                <h3 className="text-xs font-semibold text-ink dark:text-zinc-100">
                  {t("meeting.memoryTitle")}
                </h3>
              </div>
              <ul className="mt-2.5 space-y-2">
                {memoryMatches.slice(0, 2).map((match) => {
                  const decisions = match.key_decisions ?? match.past_decisions ?? [];
                  const openItems = match.open_action_items ?? [];
                  return (
                    <li
                      key={match.meeting_id}
                      className="rounded-xl border border-line bg-white/90 p-2.5 text-xs dark:border-zinc-800 dark:bg-zinc-950/60"
                    >
                      <p className="font-semibold text-ink dark:text-zinc-100">
                        {match.title}
                      </p>
                      {decisions[0] && (
                        <p className="mt-1 text-[11px] text-emerald-700 dark:text-emerald-300">
                          {decisions[0]}
                        </p>
                      )}
                      {openItems[0] && (
                        <p className="mt-0.5 text-[11px] text-amber-700 dark:text-amber-300">
                          {openItems[0]}
                        </p>
                      )}
                    </li>
                  );
                })}
              </ul>
            </section>
          )}
        </div>
        )}
      </div>
    </div>
  );
}
