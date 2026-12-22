import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { getHelpyClient, type HelpyClient } from "./api";
import { ActiveMeetingView } from "./components/ActiveMeetingView";
import { CommandPalette } from "./components/CommandPalette";
import { GuidedTour } from "./components/GuidedTour";
import { HelpyCompanion } from "./components/HelpyCompanion";
import { HelpyMascot } from "./components/HelpyMascot";
import { HistorySettingsView } from "./components/HistorySettingsView";
import { MenuHeader } from "./components/MenuHeader";
import { OnboardingModal } from "./components/OnboardingModal";
import { PostMeetingView } from "./components/PostMeetingView";
import { Sidebar } from "./components/Sidebar";
import { I18nProvider, t } from "./i18n";
import type {
  ActionCardExecutionReceipt,
  AppSettings,
  AudioLevels,
  CalendarEvent,
  Connector,
  DetectedCallEvent,
  DispatchReceipt,
  LocalRuntimeStatus,
  MacOsPermissionsStatus,
  Meeting,
  MeetingDetail,
  MeetingInsights,
  MeetingStatus,
  MemoryRecallResponse,
  ModelPreset,
  PreMeetingBrief,
  RuntimeProgressEvent,
  TeamAdminOverview,
  ThemeOption,
  UiLanguage,
  ViewTab,
  WorkspaceAnalytics,
} from "./types";

const AdminConsoleView = lazy(() =>
  import("./components/AdminConsoleView").then((m) => ({
    default: m.AdminConsoleView,
  }))
);
const AnalyticsPanel = lazy(() =>
  import("./components/AnalyticsPanel").then((m) => ({
    default: m.AnalyticsPanel,
  }))
);

interface AppProps {
  client?: HelpyClient;
}

const DEFAULT_SETTINGS: AppSettings = {
  stt_model: "large-v3-turbo-q5",
  stt_backend: "whisper_cpp",
  llm_backend: "ollama",
  llm_base_url: "http://127.0.0.1:11434/v1",
  llm_model: "qwen2.5:7b-instruct-q4_K_M",
  byok_secret_key: null,
  vad_model_path: null,
  whisper_binary_path: null,
  whisper_model_path: null,
  auto_dispatch_enabled: true,
  execution_mode: "local",
  onboarding_completed: true,
  stt_cloud_base_url: "https://api.groq.com/openai/v1/audio/transcriptions",
  stt_cloud_model: "whisper-large-v3-turbo",
  stt_secret_key: "groq_api_key",
  call_detector_enabled: true,
  calendar_sync_enabled: true,
  theme: "dark",
  custom_vocabulary: null,
  ui_language: "en",
  stt_language: "auto",
  local_runtime_pack: "auto",
  sync_api_url: "http://127.0.0.1:8787",
  low_impact_mode: true,
  tour_completed: true,
};

const HELPY_THEME_STORAGE_KEY = "helpy_theme";

function readStoredThemePreference(): ThemeOption | null {
  try {
    if (typeof window === "undefined" || !window.localStorage) {
      return null;
    }
    const raw = window.localStorage.getItem(HELPY_THEME_STORAGE_KEY);
    if (raw === "light" || raw === "dark" || raw === "system") {
      return raw;
    }
  } catch {
    // Ignore storage access restrictions
  }
  return null;
}

function persistThemePreference(theme: ThemeOption) {
  try {
    if (typeof window !== "undefined" && window.localStorage) {
      window.localStorage.setItem(HELPY_THEME_STORAGE_KEY, theme);
    }
  } catch {
    // Ignore storage access restrictions
  }
}

function appendDictatedSegmentText(existing: string, segmentText: string): string {
  const cleanAdd = segmentText.trim();
  if (!cleanAdd) {
    return existing;
  }
  const trimmedEnd = existing.trimEnd();
  if (!trimmedEnd) {
    return cleanAdd;
  }
  if (existing.endsWith("\n")) {
    return `${existing}${cleanAdd}`;
  }
  return `${trimmedEnd} ${cleanAdd}`;
}

function parseTrackerKeywords(raw: string): string[] {
  return raw
    .split(",")
    .map((s) => s.trim())
    .filter(Boolean);
}

export function App({ client: injectedClient }: AppProps) {
  const client = useMemo(
    () => injectedClient ?? getHelpyClient(),
    [injectedClient]
  );

  const [isHydrating, setIsHydrating] = useState(true);

  const [activeTab, setActiveTab] = useState<ViewTab>("meeting");
  const activeTabRef = useRef<ViewTab>("meeting");
  activeTabRef.current = activeTab;
  const analyticsDirtyRef = useRef(true);
  const adminDirtyRef = useRef(true);
  const [meetings, setMeetings] = useState<Meeting[]>([]);
  const [activeDetail, setActiveDetail] = useState<MeetingDetail | null>(null);
  const [connectors, setConnectors] = useState<Connector[]>([]);
  const [settings, setSettings] = useState<AppSettings>(() => ({
    ...DEFAULT_SETTINGS,
    theme: readStoredThemePreference() ?? DEFAULT_SETTINGS.theme,
  }));
  const [systemPrefersDark, setSystemPrefersDark] = useState<boolean>(() =>
    typeof window !== "undefined" && typeof window.matchMedia === "function"
      ? window.matchMedia("(prefers-color-scheme: dark)").matches
      : true
  );
  const [permissionsStatus, setPermissionsStatus] =
    useState<MacOsPermissionsStatus | null>(null);
  const [initialAudioLevels, setInitialAudioLevels] = useState<AudioLevels>({
    mic_rms: 0,
    system_rms: 0,
    system_audio_active: false,
  });
  const [isRecording, setIsRecording] = useState(false);
  const [isDictating, setIsDictating] = useState(false);
  const [isBusy, setIsBusy] = useState(false);
  const [isAiGenerating, setIsAiGenerating] = useState(false);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);

  const [presets, setPresets] = useState<ModelPreset[]>([]);
  const [runtimeStatus, setRuntimeStatus] = useState<LocalRuntimeStatus | null>(null);
  const [runtimeProgress, setRuntimeProgress] = useState<RuntimeProgressEvent | null>(null);
  const [onboardingOpen, setOnboardingOpen] = useState(false);
  const [tourOpen, setTourOpen] = useState(false);
  const [tourTarget, setTourTarget] = useState<string | null>(null);
  const [companionOpen, setCompanionOpen] = useState(false);
  const [commandPaletteOpen, setCommandPaletteOpen] = useState(false);
  const [detectedCall, setDetectedCall] = useState<DetectedCallEvent | null>(null);
  const [upcomingEvent, setUpcomingEvent] = useState<CalendarEvent | null>(null);
  const [preMeetingBrief, setPreMeetingBrief] = useState<PreMeetingBrief | null>(null);
  const [analytics, setAnalytics] = useState<WorkspaceAnalytics | null>(null);
  const [trackerInput, setTrackerInput] = useState("pricing, competitor, timeline");

  const [teamOverview, setTeamOverview] = useState<TeamAdminOverview | null>(null);
  const [teamOverviewLoading, setTeamOverviewLoading] = useState(false);
  const [adminTrackerInput, setAdminTrackerInput] = useState(
    "pricing, competitor, timeline, budget, delivery"
  );
  const [memoryRecall, setMemoryRecall] = useState<MemoryRecallResponse | null>(null);

  const selectionSeqRef = useRef<number>(0);
  const tabSelectionSeqRef = useRef<number>(0);
  const activeMeetingIdRef = useRef<string | null>(null);
  const pendingNotesWriteRef = useRef<Map<string, Promise<unknown>>>(new Map());

  const activeDictationIdRef = useRef<string | null>(null);
  const mergedDictationSegIdsRef = useRef<Set<number>>(new Set());

  useEffect(() => {
    activeMeetingIdRef.current = activeDetail?.meeting.id ?? null;
  }, [activeDetail?.meeting.id]);

  const trackerKeywordsRef = useRef<string[]>(parseTrackerKeywords(trackerInput));
  trackerKeywordsRef.current = parseTrackerKeywords(trackerInput);

  const adminKeywordsRef = useRef<string[]>(parseTrackerKeywords(adminTrackerInput));
  adminKeywordsRef.current = parseTrackerKeywords(adminTrackerInput);

  const latestSettingsRef = useRef<AppSettings>(settings);
  latestSettingsRef.current = settings;

  const refreshAnalytics = useCallback(
    async (keywords: string[] = trackerKeywordsRef.current) => {
      try {
        analyticsDirtyRef.current = false;
        const data = await client.getWorkspaceAnalytics(keywords);
        setAnalytics(data);
      } catch {
        // Ignore non-fatal analytics refresh errors
      }
    },
    [client]
  );

  const refreshTeamOverview = useCallback(
    async (keywords: string[] = adminKeywordsRef.current) => {
      setTeamOverviewLoading(true);
      try {
        adminDirtyRef.current = false;
        const data = await client.getTeamAdminOverview(keywords);
        setTeamOverview(data);
      } catch {
        // Ignore non-fatal overview refresh errors
      } finally {
        setTeamOverviewLoading(false);
      }
    },
    [client]
  );

  const markAnalyticsDirty = useCallback(() => {
    analyticsDirtyRef.current = true;
    adminDirtyRef.current = true;
    if (activeTabRef.current === "analytics") {
      void refreshAnalytics();
    } else if (activeTabRef.current === "admin") {
      void refreshTeamOverview();
      void refreshAnalytics();
    }
  }, [refreshAnalytics, refreshTeamOverview]);

  const refreshRuntimeStatus = useCallback(async () => {
    try {
      const status = await client.getLocalRuntimeStatus();
      setRuntimeStatus(status);
    } catch {
      // Ignore non-fatal runtime probe errors
    }
  }, [client]);

  const refreshPermissionsStatus = useCallback(async () => {
    try {
      const perms = await client.getMacOsPermissionsStatus();
      setPermissionsStatus(perms);
    } catch {
      // Ignore non-fatal permission probe errors
    }
  }, [client]);

  const refreshCalendarBrief = useCallback(async () => {
    try {
      const resp = await client.getUpcomingCalendarEvents();
      const first = resp.events[0] ?? null;
      setUpcomingEvent(first);
      if (first) {
        const brief = await client.getPreMeetingBrief(first);
        setPreMeetingBrief(brief);
      } else {
        setPreMeetingBrief(null);
      }
    } catch {
      setUpcomingEvent(null);
      setPreMeetingBrief(null);
    }
  }, [client]);

  const refreshSnapshot = useCallback(async () => {
    const snap = await client.getAppSnapshot();
    setMeetings(snap.meetings);
    setActiveDetail(snap.active_meeting);
    setConnectors(snap.connectors);
    const storedTheme = readStoredThemePreference();
    const resolvedTheme = storedTheme ?? snap.settings.theme ?? DEFAULT_SETTINGS.theme;
    persistThemePreference(resolvedTheme);
    setSettings({
      ...DEFAULT_SETTINGS,
      ...snap.settings,
      theme: resolvedTheme,
      ui_language: snap.settings.ui_language ?? "en",
      stt_language: snap.settings.stt_language ?? "auto",
      local_runtime_pack: snap.settings.local_runtime_pack ?? "auto",
      sync_api_url:
        snap.settings.sync_api_url !== undefined
          ? snap.settings.sync_api_url
          : DEFAULT_SETTINGS.sync_api_url,
      low_impact_mode: snap.settings.low_impact_mode ?? true,
      tour_completed: snap.settings.tour_completed ?? true,
    });
    setInitialAudioLevels(snap.audio_levels);
    setIsRecording(snap.is_recording);
    if (snap.is_recording) {
      setActiveTab("meeting");
    }
    if (!snap.settings.onboarding_completed) {
      setOnboardingOpen(true);
    } else if (
      snap.settings.onboarding_completed &&
      snap.settings.tour_completed === false
    ) {
      setTourOpen(true);
    }
    return snap;
  }, [client]);

  useEffect(() => {
    let active = true;
    const unlisteners: Array<() => void> = [];

    void (async () => {
      try {
        await refreshSnapshot();
        if (!active) {
          return;
        }
        void client.getModelPresets().then((list) => {
          if (active) {
            setPresets(list);
          }
        });
        void refreshRuntimeStatus();
        void refreshPermissionsStatus();
        void refreshCalendarBrief();
        if (activeTabRef.current === "analytics") {
          void refreshAnalytics();
        } else if (activeTabRef.current === "admin") {
          void refreshTeamOverview();
          void refreshAnalytics();
        }
        void client.checkActiveCall().then((evt) => {
          if (active && evt) {
            setDetectedCall(evt);
          }
        });

        unlisteners.push(
          await client.onMeetingStateChanged((meeting) => {
            setMeetings((prev) => {
              const exists = prev.some((m) => m.id === meeting.id);
              return exists
                ? prev.map((m) => (m.id === meeting.id ? meeting : m))
                : [meeting, ...prev];
            });
            setIsRecording(meeting.status === "RECORDING");
            if (meeting.status !== "RECORDING" && activeDictationIdRef.current === meeting.id) {
              activeDictationIdRef.current = null;
              setIsDictating(false);
            }

            const isLiveDictationUpdate =
              activeDictationIdRef.current === meeting.id &&
              meeting.status === "RECORDING";
            if (
              !isLiveDictationUpdate &&
              (activeMeetingIdRef.current === meeting.id ||
                (!activeMeetingIdRef.current && meeting.status === "RECORDING"))
            ) {
              const requestedForId = meeting.id;
              const capturedSeq = selectionSeqRef.current;
              void client.getMeetingDetail(requestedForId).then((detail) => {
                if (
                  capturedSeq === selectionSeqRef.current &&
                  (activeMeetingIdRef.current === detail.meeting.id ||
                    (!activeMeetingIdRef.current && detail.meeting.status === "RECORDING"))
                ) {
                  activeMeetingIdRef.current = detail.meeting.id;
                  setActiveDetail(detail);
                }
              });
            }
          }),
          await client.onTranscriptSegment((segment) => {
            if (
              activeMeetingIdRef.current &&
              activeMeetingIdRef.current !== segment.meeting_id
            ) {
              return;
            }
            const shouldAppendLiveToNote =
              activeDictationIdRef.current === segment.meeting_id &&
              !mergedDictationSegIdsRef.current.has(segment.id) &&
              segment.text.trim().length > 0;
            if (shouldAppendLiveToNote) {
              mergedDictationSegIdsRef.current.add(segment.id);
            }
            setActiveDetail((prev) => {
              if (!prev || prev.meeting.id !== segment.meeting_id) {
                return prev;
              }
              const nextSegments = prev.segments.some((s) => s.id === segment.id)
                ? prev.segments
                : [...prev.segments, segment];
              const nextManualNotes = shouldAppendLiveToNote
                ? appendDictatedSegmentText(prev.meeting.manual_notes, segment.text)
                : prev.meeting.manual_notes;
              return {
                ...prev,
                meeting:
                  nextManualNotes !== prev.meeting.manual_notes
                    ? { ...prev.meeting, manual_notes: nextManualNotes }
                    : prev.meeting,
                segments: nextSegments,
              };
            });
          }),
          await client.onDispatchUpdated((evt) => {
            setActiveDetail((prev) => {
              if (!prev || prev.meeting.id !== evt.meeting_id) {
                return prev;
              }
              return {
                ...prev,
                dispatch_logs: evt.dispatch_logs,
              };
            });
          }),
          await client.onTrayStartMeeting(() => {
            setActiveTab("meeting");
          }),
          await client.onTrayStopMeeting(() => {
            setActiveTab("insights");
          }),
          await client.onCallDetected((evt) => {
            setDetectedCall(evt);
          }),
          await client.onRuntimeProgress((evt) => {
            setRuntimeProgress(evt);
          })
        );
      } catch (err) {
        if (active) {
          setErrorBanner(err instanceof Error ? err.message : String(err));
        }
      } finally {
        if (active) {
          setIsHydrating(false);
        }
      }
    })();

    return () => {
      active = false;
      unlisteners.forEach((fn) => fn());
    };
  }, [
    client,
    refreshAnalytics,
    refreshCalendarBrief,
    refreshPermissionsStatus,
    refreshRuntimeStatus,
    refreshSnapshot,
    refreshTeamOverview,
  ]);

  // Fetch cross-meeting hybrid memory recall whenever the active meeting or its insights update
  useEffect(() => {
    const meetingId = activeDetail?.meeting.id;
    if (!meetingId) {
      setMemoryRecall(null);
      return;
    }
    let cancelled = false;
    void client
      .getMeetingMemory(meetingId, null, 4)
      .then((res) => {
        if (!cancelled) {
          setMemoryRecall(res);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setMemoryRecall(null);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [
    activeDetail?.meeting.id,
    activeDetail?.meeting.status,
    activeDetail?.meeting.insights_json,
    client,
  ]);

  // Global Cmd+K / Ctrl+K shortcut for Command Palette
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setCommandPaletteOpen((prev) => !prev);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  useEffect(() => {
    if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
      return;
    }
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const listener = (evt: MediaQueryListEvent) => {
      setSystemPrefersDark(evt.matches);
    };
    mq.addEventListener("change", listener);
    return () => mq.removeEventListener("change", listener);
  }, []);

  const isDarkTheme = useMemo(() => {
    if (settings.theme === "light") {
      return false;
    }
    if (settings.theme === "dark") {
      return true;
    }
    return systemPrefersDark;
  }, [settings.theme, systemPrefersDark]);

  useEffect(() => {
    if (typeof document !== "undefined") {
      document.documentElement.classList.toggle("dark", isDarkTheme);
    }
  }, [isDarkTheme]);

  const uiLanguage: UiLanguage = settings.ui_language ?? "en";

  const handleChangeLanguage = useCallback(
    (nextLang: UiLanguage) => {
      const nextSettings: AppSettings = { ...settings, ui_language: nextLang };
      setSettings(nextSettings);
      void client.saveSettings(nextSettings).catch(() => {
        // Ignore non-fatal save errors
      });
    },
    [client, settings]
  );

  const handleStartMeeting = async (title?: string | null) => {
    setErrorBanner(null);
    setIsBusy(true);
    selectionSeqRef.current += 1;
    try {
      setMemoryRecall(null);
      const detail = await client.startMeeting(title ?? null, false);
      activeMeetingIdRef.current = detail.meeting.id;
      setActiveDetail(detail);
      setIsRecording(true);
      setDetectedCall(null);
      setActiveTab("meeting");
      const list = await client.listMeetings();
      setMeetings(list);
      markAnalyticsDirty();
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
    } finally {
      setIsBusy(false);
    }
  };

  const handleStartDictation = async (meetingId?: string | null) => {
    setErrorBanner(null);
    setIsBusy(true);
    selectionSeqRef.current += 1;
    try {
      let targetId = meetingId ?? null;
      if (!targetId) {
        setMemoryRecall(null);
        const created = await client.createSoloNote(null);
        targetId = created.meeting.id;
        activeMeetingIdRef.current = targetId;
        setActiveDetail(created);
      } else {
        const pendingWrite = pendingNotesWriteRef.current.get(targetId);
        if (pendingWrite) {
          await pendingWrite.catch(() => undefined);
        }
      }
      mergedDictationSegIdsRef.current = new Set();
      activeDictationIdRef.current = targetId;
      activeMeetingIdRef.current = targetId;
      const detail = await client.startNoteDictation(targetId, false);
      setActiveDetail(detail);
      setIsDictating(true);
      setIsRecording(true);
      setActiveTab("meeting");
      setMeetings(await client.listMeetings());
    } catch (err) {
      activeDictationIdRef.current = null;
      setIsDictating(false);
      setErrorBanner(err instanceof Error ? err.message : String(err));
    } finally {
      setIsBusy(false);
    }
  };

  const handleStopDictation = async (meetingId?: string | null) => {
    setErrorBanner(null);
    setIsBusy(true);
    selectionSeqRef.current += 1;
    if (typeof window !== "undefined") {
      window.dispatchEvent(new Event("helpy:flush-notes"));
    }
    try {
      const targetId =
        meetingId ?? activeDictationIdRef.current ?? activeDetail?.meeting.id ?? null;
      if (targetId) {
        const pendingWrite = pendingNotesWriteRef.current.get(targetId);
        if (pendingWrite) {
          await pendingWrite.catch(() => undefined);
        }
      }
      const detail = await client.stopNoteDictation(targetId);
      activeDictationIdRef.current = null;
      mergedDictationSegIdsRef.current = new Set();
      activeMeetingIdRef.current = detail.meeting.id;
      setActiveDetail(detail);
      setIsDictating(false);
      setIsRecording(false);
      setMeetings(await client.listMeetings());
    } catch (err) {
      activeDictationIdRef.current = null;
      mergedDictationSegIdsRef.current = new Set();
      setIsDictating(false);
      setIsRecording(false);
      setErrorBanner(err instanceof Error ? err.message : String(err));
      await refreshSnapshot();
    } finally {
      setIsBusy(false);
    }
  };

  const handleStopMeeting = async () => {
    if (isDictating) {
      await handleStopDictation(activeDetail?.meeting.id ?? null);
      return;
    }
    setErrorBanner(null);
    setIsBusy(true);
    selectionSeqRef.current += 1;
    if (typeof window !== "undefined") {
      window.dispatchEvent(new Event("helpy:flush-notes"));
    }
    try {
      const targetId = activeDetail?.meeting.id ?? null;
      if (targetId) {
        const pendingWrite = pendingNotesWriteRef.current.get(targetId);
        if (pendingWrite) {
          await pendingWrite.catch(() => undefined);
        }
      }
      const detail = await client.stopMeeting(targetId);
      setActiveDetail(detail);
      setIsRecording(false);
      setActiveTab("insights");
      const list = await client.listMeetings();
      setMeetings(list);
      markAnalyticsDirty();
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
      await refreshSnapshot();
    } finally {
      setIsBusy(false);
    }
  };

  const handleCreateSoloNote = async (title?: string | null) => {
    setErrorBanner(null);
    setIsBusy(true);
    selectionSeqRef.current += 1;
    try {
      setMemoryRecall(null);
      const detail = await client.createSoloNote(title ?? null);
      activeMeetingIdRef.current = detail.meeting.id;
      setActiveDetail(detail);
      setActiveTab("meeting");
      setMeetings(await client.listMeetings());
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
    } finally {
      setIsBusy(false);
    }
  };

  const handleGenerateNoteInsights = async (meetingId: string) => {
    setErrorBanner(null);
    setIsAiGenerating(true);
    selectionSeqRef.current += 1;
    try {
      const pendingWrite = pendingNotesWriteRef.current.get(meetingId);
      if (pendingWrite) {
        await pendingWrite.catch(() => undefined);
      }
      const detail = await client.generateNoteInsights(meetingId);
      activeMeetingIdRef.current = detail.meeting.id;
      setActiveDetail(detail);
      setMeetings(await client.listMeetings());
      setActiveTab("insights");
      markAnalyticsDirty();
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
    } finally {
      setIsAiGenerating(false);
    }
  };

  const handleFactoryReset = async () => {
    setErrorBanner(null);
    setIsBusy(true);
    try {
      if (typeof window !== "undefined" && window.localStorage) {
        window.localStorage.removeItem(HELPY_THEME_STORAGE_KEY);
      }
      const snap = await client.factoryResetWorkspace();
      setMeetings(snap.meetings);
      setActiveDetail(snap.active_meeting);
      setConnectors(snap.connectors);
      latestSettingsRef.current = snap.settings;
      setSettings(snap.settings);
      activeDictationIdRef.current = null;
      setIsDictating(false);
      setIsRecording(false);
      setOnboardingOpen(true);
      setTourOpen(false);
      setRuntimeStatus(null);
      setAnalytics(null);
      setTeamOverview(null);
      setActiveTab("meeting");
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
    } finally {
      setIsBusy(false);
    }
  };

  const handleUpdateManualNotes = (meetingId: string, notes: string) => {
    const req = client
      .updateManualNotes(meetingId, notes)
      .then((updated) => {
        setActiveDetail((prev) =>
          prev && prev.meeting.id === updated.id
            ? { ...prev, meeting: updated }
            : prev
        );
        setMeetings((prev) =>
          prev.map((m) => (m.id === updated.id ? updated : m))
        );
      })
      .catch((err) => {
        setErrorBanner(err instanceof Error ? err.message : String(err));
      })
      .finally(() => {
        if (pendingNotesWriteRef.current.get(meetingId) === req) {
          pendingNotesWriteRef.current.delete(meetingId);
        }
      });
    pendingNotesWriteRef.current.set(meetingId, req);
  };

  const handleSaveNoteSession = async (
    meetingId: string,
    title: string,
    notes: string
  ) => {
    setErrorBanner(null);
    try {
      await client.updateMeetingTitle(meetingId, title);
      const updated = await client.updateManualNotes(meetingId, notes);
      setActiveDetail((prev) =>
        prev && prev.meeting.id === updated.id
          ? { ...prev, meeting: updated }
          : prev
      );
      const list = await client.listMeetings();
      setMeetings(list);
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
      throw err;
    }
  };

  const handleDeleteMeeting = async (meetingId: string) => {
    setErrorBanner(null);
    selectionSeqRef.current += 1;
    try {
      await client.deleteMeeting(meetingId);
      const list = await client.listMeetings();
      setMeetings(list);
      if (activeDetail?.meeting.id === meetingId) {
        activeMeetingIdRef.current = null;
        setActiveDetail(null);
        setMemoryRecall(null);
        if (activeTab !== "history") {
          setActiveTab("meeting");
        }
      }
      markAnalyticsDirty();
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
    }
  };

  const handleDeleteTranscriptSegment = async (
    meetingId: string,
    segmentId: number
  ) => {
    setErrorBanner(null);
    try {
      const detail = await client.deleteTranscriptSegment(meetingId, segmentId);
      setActiveDetail(detail);
      setMeetings(await client.listMeetings());
      markAnalyticsDirty();
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
    }
  };

  const handleClearTranscript = async (meetingId: string) => {
    setErrorBanner(null);
    try {
      const detail = await client.clearTranscript(meetingId);
      setActiveDetail(detail);
      setMeetings(await client.listMeetings());
      markAnalyticsDirty();
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
    }
  };

  const handleClearMeetingInsights = async (meetingId: string) => {
    setErrorBanner(null);
    try {
      const detail = await client.clearMeetingInsights(meetingId);
      setActiveDetail(detail);
      setMeetings(await client.listMeetings());
      markAnalyticsDirty();
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
    }
  };

  const handleRequestPermission = async (kind: keyof MacOsPermissionsStatus) => {
    setErrorBanner(null);
    try {
      const nextPerms = await client.requestMacOsPermission(kind);
      setPermissionsStatus(nextPerms);
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
    }
  };

  const handleUpdateInsights = async (
    meetingId: string,
    insights: MeetingInsights,
    actionChecks: boolean[]
  ) => {
    setErrorBanner(null);
    try {
      const detail = await client.updateInsights(meetingId, insights, actionChecks);
      setActiveDetail(detail);
      setMeetings(await client.listMeetings());
      markAnalyticsDirty();
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
      throw err;
    }
  };

  const handleDispatchMeeting = async (params: {
    meetingId: string;
    connectorId: string;
    renderedOverride?: string | null;
    dryRun: boolean;
    force: boolean;
  }): Promise<DispatchReceipt> => {
    const receipt = await client.dispatchMeeting(params);
    if (!params.dryRun) {
      const detail = await client.getMeetingDetail(params.meetingId);
      setActiveDetail(detail);
      setMeetings(await client.listMeetings());
      markAnalyticsDirty();
    }
    return receipt;
  };

  const handleExecuteActionCard = async (params: {
    meetingId: string;
    target: string;
    title: string;
    body: string;
    priority?: string | null;
  }): Promise<ActionCardExecutionReceipt> => {
    const receipt = await client.executeActionCard({
      ...params,
      openInBrowser:
        typeof window !== "undefined" && "__TAURI_INTERNALS__" in window,
    });
    if (receipt.mode === "connector") {
      const detail = await client.getMeetingDetail(params.meetingId);
      setActiveDetail(detail);
      markAnalyticsDirty();
    }
    return receipt;
  };

  const handleSetMeetingProject = async (
    meetingId: string,
    projectName: string
  ): Promise<string> => {
    const saved = await client.setMeetingProject(meetingId, projectName);
    markAnalyticsDirty();
    return saved;
  };

  const handleRetryMeeting = async (meetingId: string) => {
    setErrorBanner(null);
    setIsBusy(true);
    try {
      const detail = await client.retryMeeting(meetingId);
      setActiveDetail(detail);
      setMeetings(await client.listMeetings());
      markAnalyticsDirty();
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
    } finally {
      setIsBusy(false);
    }
  };

  const handleSelectMeeting = async (meetingId: string, preferredTab?: ViewTab) => {
    const seq = ++selectionSeqRef.current;
    const capturedTabSeq = tabSelectionSeqRef.current;
    const previousMeetingId = activeMeetingIdRef.current;
    setMemoryRecall(null);
    setErrorBanner(null);
    try {
      const detail = await client.getMeetingDetail(meetingId);
      if (seq !== selectionSeqRef.current) {
        return;
      }
      activeMeetingIdRef.current = detail.meeting.id;
      setActiveDetail(detail);
      if (capturedTabSeq !== tabSelectionSeqRef.current) {
        return;
      }
      if (preferredTab) {
        setActiveTab(preferredTab);
        return;
      }
      const openOnNotes =
        !detail.meeting.insights_json || detail.meeting.id.startsWith("note-");
      setActiveTab(openOnNotes ? "meeting" : "insights");
    } catch (err) {
      if (seq === selectionSeqRef.current) {
        activeMeetingIdRef.current = previousMeetingId;
        setErrorBanner(err instanceof Error ? err.message : String(err));
      }
    }
  };

  const handleSaveSettings = async (next: AppSettings) => {
    persistThemePreference(next.theme);
    try {
      const saved = await client.saveSettings(next);
      latestSettingsRef.current = saved;
      setSettings(saved);
      void refreshRuntimeStatus();
      void refreshCalendarBrief();
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
      throw err;
    }
  };

  const handleCloseOnboarding = () => {
    setOnboardingOpen(false);
    if (!latestSettingsRef.current.tour_completed) {
      setTourOpen(true);
    }
  };

  const handleDismissOnboarding = () => {
    setOnboardingOpen(false);
  };

  const handleRetrySnapshot = () => {
    setErrorBanner(null);
    void refreshSnapshot().catch((err) => {
      setErrorBanner(err instanceof Error ? err.message : String(err));
    });
  };

  const handleCompleteTour = async () => {
    setTourOpen(false);
    if (!latestSettingsRef.current.tour_completed) {
      try {
        await handleSaveSettings({
          ...latestSettingsRef.current,
          tour_completed: true,
        });
      } catch {
        // The error banner is already shown by handleSaveSettings.
      }
    }
  };

  const handleCompanionAction = (actionType: string) => {
    if (actionType === "start_meeting") {
      setCompanionOpen(false);
      setActiveTab("meeting");
      void handleStartMeeting(null);
    } else if (actionType === "open_insights") {
      setCompanionOpen(false);
      setActiveTab("insights");
    } else if (actionType === "prepare_bundle") {
      setCompanionOpen(false);
      setOnboardingOpen(true);
    } else if (actionType === "open_tour") {
      setCompanionOpen(false);
      setTourOpen(true);
    }
  };

  const handleProvisionLocalRuntime = async (
    packId?: string | null
  ): Promise<LocalRuntimeStatus> => {
    const updated = await client.provisionLocalRuntime(packId);
    setRuntimeStatus(updated);
    if (packId) {
      setSettings((prev) => ({ ...prev, local_runtime_pack: packId }));
    }
    return updated;
  };

  const handleUninstallLocalRuntime = async () => {
    const receipt = await client.uninstallLocalAiRuntime();
    setRuntimeStatus(receipt.runtime_status);
    setSettings((prev) => ({ ...prev, local_runtime_pack: "auto" }));
    return receipt;
  };

  const handleToggleTheme = () => {
    const nextTheme = isDarkTheme ? "light" : "dark";
    persistThemePreference(nextTheme);
    const nextSettings: AppSettings = { ...latestSettingsRef.current, theme: nextTheme };
    latestSettingsRef.current = nextSettings;
    setSettings(nextSettings);
    void client.saveSettings(nextSettings).catch(() => {
      // Ignore pre-auth theme save errors; stored locally via helpy_theme
    });
  };

  const handleDismissDetectedCall = async (appName: string) => {
    setDetectedCall(null);
    await client.dismissDetectedCall(appName);
  };

  const openActionItemsCount = useMemo(() => {
    if (!activeDetail?.meeting.insights_json) {
      return 0;
    }
    try {
      const parsed = JSON.parse(activeDetail.meeting.insights_json) as MeetingInsights;
      return (parsed.action_items ?? []).filter(
        (_, idx) => !activeDetail.action_checks?.[idx]
      ).length;
    } catch {
      return 0;
    }
  }, [activeDetail?.meeting.insights_json, activeDetail?.action_checks]);

  const currentStatus: MeetingStatus = activeDetail?.meeting.status ?? "IDLE";
  const viewFallback = (
    <div className="rounded-3xl border border-line bg-white p-6 text-xs text-stone-500 dark:border-zinc-800 dark:bg-zinc-900/80 dark:text-zinc-400">
      {t("app.loadingView", undefined, uiLanguage)}
    </div>
  );

  return (
    <I18nProvider language={uiLanguage} onChangeLanguage={handleChangeLanguage}>
      {isHydrating ? (
        <div
          className={`${isDarkTheme ? "dark" : ""} helpy-workspace-glow flex min-h-screen items-center justify-center bg-paper text-ink dark:bg-zinc-950 dark:text-zinc-100`}
        >
          <div role="status" className="flex flex-col items-center gap-3 text-center">
            <HelpyMascot mood="waving" size="lg" showGlow />
            <p className="text-sm font-semibold">
              {t("app.starting", undefined, uiLanguage)}
            </p>
          </div>
        </div>
      ) : (
        <div
          className={`${isDarkTheme ? "dark" : ""} helpy-workspace-glow min-h-screen bg-paper text-ink dark:bg-zinc-950 dark:text-zinc-100`}
        >
          <div className="flex min-h-screen flex-col md:flex-row">
            <Sidebar
              activeTab={activeTab}
              onSelectTab={(tab) => {
                tabSelectionSeqRef.current += 1;
                setActiveTab(tab);
                if (tab === "admin") {
                  void refreshTeamOverview();
                  void refreshAnalytics();
                } else if (tab === "analytics") {
                  void refreshAnalytics();
                }
              }}
              meetings={meetings}
              activeMeetingId={activeDetail?.meeting.id ?? null}
              status={currentStatus}
              isRecording={isRecording}
              isDictating={isDictating}
              isBusy={isBusy}
              executionMode={settings.execution_mode}
              openActionItemsCount={openActionItemsCount}
              isHighlighted={tourTarget === "sidebar"}
              onStartMeeting={(title) => void handleStartMeeting(title)}
              onStopMeeting={() => void handleStopMeeting()}
              onStopDictation={() => void handleStopDictation()}
              onCreateSoloNote={(title) => void handleCreateSoloNote(title)}
              onSelectMeeting={(id) => void handleSelectMeeting(id)}
              onDeleteMeeting={(id) => void handleDeleteMeeting(id)}
              onOpenOnboarding={() => setOnboardingOpen(true)}
              onOpenCompanion={() => setCompanionOpen(true)}
              onOpenAuthorProfile={() => void client.openAuthorProfile()}
            />

            <div className="flex min-w-0 flex-1 flex-col bg-paper dark:bg-zinc-950">
              <MenuHeader
                activeTab={activeTab}
                status={currentStatus}
                isRecording={isRecording}
                theme={settings.theme}
                detectedCall={detectedCall}
                onStartMeeting={(title) => void handleStartMeeting(title)}
                onOpenCommandPalette={() => setCommandPaletteOpen(true)}
                onToggleTheme={handleToggleTheme}
                onDismissDetectedCall={(appName) => void handleDismissDetectedCall(appName)}
              />

              <main
                className={`mx-auto w-full max-w-6xl flex-1 px-4 py-6 sm:px-7 ${
                  tourTarget === "main" ? "helpy-tour-spotlight" : ""
                }`}
              >
                {errorBanner && (
                  <div
                    role="alert"
                    className="mb-5 flex items-center justify-between rounded-2xl border border-red-200 bg-red-50 px-5 py-3.5 text-xs text-red-800 dark:border-red-500/40 dark:bg-red-500/10 dark:text-red-200"
                  >
                    <span>{errorBanner}</span>
                    <button
                      type="button"
                      data-testid="retry-snapshot"
                      onClick={handleRetrySnapshot}
                      className="ml-auto mr-4 font-semibold underline"
                    >
                      {t("app.retry", undefined, uiLanguage)}
                    </button>
                    <button
                      type="button"
                      onClick={() => setErrorBanner(null)}
                      className="font-semibold underline"
                    >
                      {t("app.dismiss", undefined, uiLanguage)}
                    </button>
                  </div>
                )}

                {activeTab === "meeting" && (
                  <ActiveMeetingView
                    client={client}
                    meeting={activeDetail?.meeting ?? null}
                    segments={activeDetail?.segments ?? []}
                    initialAudioLevels={initialAudioLevels}
                    isRecording={isRecording}
                    isDictating={isDictating}
                    isAiGenerating={isAiGenerating}
                    settings={settings}
                    runtimeStatus={runtimeStatus}
                    upcomingEvent={upcomingEvent}
                    preMeetingBrief={preMeetingBrief}
                    memoryRecall={memoryRecall}
                    onUpdateManualNotes={handleUpdateManualNotes}
                    onSaveNoteSession={handleSaveNoteSession}
                    onStartMeeting={(title) => void handleStartMeeting(title)}
                    onStopMeeting={() => void handleStopMeeting()}
                    onCreateSoloNote={(title) => void handleCreateSoloNote(title)}
                    onStartDictation={(id) => void handleStartDictation(id)}
                    onStopDictation={(id) => void handleStopDictation(id)}
                    onGenerateNoteInsights={(id) => void handleGenerateNoteInsights(id)}
                    onOpenInsights={() => setActiveTab("insights")}
                    onDeleteMeeting={(id) => void handleDeleteMeeting(id)}
                    onDeleteTranscriptSegment={(mId, sId) =>
                      void handleDeleteTranscriptSegment(mId, sId)
                    }
                    onClearTranscript={(mId) => void handleClearTranscript(mId)}
                  />
                )}

                {activeTab === "insights" && (
                  <PostMeetingView
                    meeting={activeDetail?.meeting ?? null}
                    projectName={activeDetail?.project_name ?? null}
                    segments={activeDetail?.segments ?? []}
                    actionChecks={activeDetail?.action_checks ?? []}
                    dispatchLogs={activeDetail?.dispatch_logs ?? []}
                    connectors={connectors}
                    memoryRecall={memoryRecall}
                    onRetryMeeting={handleRetryMeeting}
                    onUpdateInsights={handleUpdateInsights}
                    onDispatchMeeting={handleDispatchMeeting}
                    onPublishShareLink={(meetingId) =>
                      client.publishShareableSummary(meetingId)
                    }
                    onExecuteActionCard={handleExecuteActionCard}
                    onSearchContacts={(query) => client.searchContacts(query)}
                    onSaveContact={(displayName, email, organization) =>
                      client.saveContact(displayName, email, organization)
                    }
                    onSyncMacOsContacts={() => client.syncMacOsContacts()}
                    onExecuteEmailAction={async (request) => {
                      const receipt = await client.executeEmailAction(request);
                      if (receipt.mode === "connector" && request.meeting_id) {
                        const detail = await client.getMeetingDetail(request.meeting_id);
                        setActiveDetail(detail);
                      }
                      return receipt;
                    }}
                    onExecuteCalendarAction={(request) =>
                      client.executeCalendarAction(request)
                    }
                    onExecuteReminderAction={(request) =>
                      client.executeReminderAction(request)
                    }
                    onOpenOnboarding={() => setOnboardingOpen(true)}
                    onSetMeetingProject={handleSetMeetingProject}
                    onBackToNotes={() => setActiveTab("meeting")}
                    onGenerateNoteInsights={(id) => void handleGenerateNoteInsights(id)}
                    onClearInsights={(id) => void handleClearMeetingInsights(id)}
                    onDeleteMeeting={(id) => void handleDeleteMeeting(id)}
                    isAiGenerating={isAiGenerating}
                  />
                )}

                {activeTab === "analytics" && (
                  <Suspense fallback={viewFallback}>
                    <AnalyticsPanel
                      analytics={analytics}
                      trackerInput={trackerInput}
                      onChangeTrackerInput={setTrackerInput}
                      onApplyTrackers={() =>
                        void refreshAnalytics(parseTrackerKeywords(trackerInput))
                      }
                      onExportTelemetry={() =>
                        client.exportTelemetrySummary(parseTrackerKeywords(trackerInput))
                      }
                    />
                  </Suspense>
                )}

                {activeTab === "admin" && (
                  <Suspense fallback={viewFallback}>
                    <AdminConsoleView
                      overview={teamOverview}
                      projectRollups={analytics?.project_rollups ?? []}
                      trackerInput={adminTrackerInput}
                      isLoading={teamOverviewLoading}
                      onChangeTrackerInput={setAdminTrackerInput}
                      onRefreshOverview={() =>
                        void refreshTeamOverview(parseTrackerKeywords(adminTrackerInput))
                      }
                      onSyncTelemetry={() =>
                        client.syncTelemetryToWebapp(
                          parseTrackerKeywords(adminTrackerInput)
                        )
                      }
                    />
                  </Suspense>
                )}

                {activeTab === "history" && (
                  <HistorySettingsView
                    meetings={meetings}
                    connectors={connectors}
                    settings={settings}
                    presets={presets}
                    runtimeStatus={runtimeStatus}
                    runtimeProgress={runtimeProgress}
                    onSelectMeeting={(id) => void handleSelectMeeting(id, "insights")}
                    onSearchMeetings={(q) => client.searchMeetings(q)}
                    onSaveSettings={handleSaveSettings}
                    onSaveSecret={(k, v) => client.saveSecret(k, v)}
                    onSaveConnector={async (c) => {
                      const saved = await client.saveConnector(c);
                      setConnectors((prev) => {
                        const exists = prev.some((item) => item.id === saved.id);
                        return exists
                          ? prev.map((item) => (item.id === saved.id ? saved : item))
                          : [...prev, saved];
                      });
                    }}
                    onDeleteConnector={async (id) => {
                      await client.deleteConnector(id);
                      setConnectors((prev) => prev.filter((item) => item.id !== id));
                    }}
                    onTestConnector={async (id) => {
                      const receipt = await client.testConnector(
                        id,
                        activeDetail?.meeting.id ?? null
                      );
                      return receipt.summary;
                    }}
                    onTestAudio={() => client.testAudioCapture()}
                    onTestLlm={() => client.testLlmConnection()}
                    onProvisionLocalRuntime={handleProvisionLocalRuntime}
                    onUninstallLocalRuntime={handleUninstallLocalRuntime}
                    onFactoryReset={handleFactoryReset}
                    onDeleteMeeting={handleDeleteMeeting}
                    permissionsStatus={permissionsStatus}
                    onRequestPermission={handleRequestPermission}
                    onOpenOnboarding={() => setOnboardingOpen(true)}
                    onOpenTour={() => setTourOpen(true)}
                  />
                )}
              </main>
            </div>
          </div>

          <OnboardingModal
            isOpen={onboardingOpen}
            settings={settings}
            presets={presets}
            runtimeStatus={runtimeStatus}
            runtimeProgress={runtimeProgress}
            onClose={handleCloseOnboarding}
            onDismiss={handleDismissOnboarding}
            onSaveSettings={handleSaveSettings}
            onSaveSecret={(k, v) => client.saveSecret(k, v)}
            onProvisionLocalRuntime={handleProvisionLocalRuntime}
            onTestAudio={() => client.testAudioCapture()}
            permissionsStatus={permissionsStatus}
            onRequestPermission={handleRequestPermission}
          />

          <GuidedTour
            isOpen={tourOpen}
            onNavigateTab={(tab) => {
              setActiveTab(tab);
              if (tab === "admin") {
                void refreshTeamOverview();
                void refreshAnalytics();
              } else if (tab === "analytics") {
                void refreshAnalytics();
              }
            }}
            onHighlightTarget={setTourTarget}
            onComplete={handleCompleteTour}
          />

          <HelpyCompanion
            isOpen={companionOpen}
            isRecording={isRecording}
            activeMeetingId={activeDetail?.meeting.id ?? null}
            meetings={meetings}
            onToggleOpen={() => setCompanionOpen((prev) => !prev)}
            onClose={() => setCompanionOpen(false)}
            onAskCompanion={(q, id) => client.askHelpyCompanion(q, id)}
            onSelectMeeting={(id) => {
              setCompanionOpen(false);
              void handleSelectMeeting(id);
            }}
            onTriggerAction={handleCompanionAction}
          />

          <CommandPalette
            isOpen={commandPaletteOpen}
            isRecording={isRecording}
            onClose={() => setCommandPaletteOpen(false)}
            onSearchMeetings={(q) => client.searchMeetings(q)}
            onSelectMeeting={(id) => void handleSelectMeeting(id, "insights")}
            onNavigateTab={(tab) => {
              setActiveTab(tab);
              if (tab === "admin") {
                void refreshTeamOverview();
                void refreshAnalytics();
              } else if (tab === "analytics") {
                void refreshAnalytics();
              }
            }}
            onToggleRecording={() => {
              if (isRecording) {
                void handleStopMeeting();
              } else {
                void handleStartMeeting(null);
              }
            }}
            onOpenOnboarding={() => setOnboardingOpen(true)}
            onRunAudioTest={() => void client.testAudioCapture()}
          />
        </div>
      )}
    </I18nProvider>
  );
}

export default App;
