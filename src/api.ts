import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { buildLocalDateKey } from "./utils/format";
import type {
  AccountPlan,
  AccountRole,
  ActionCardExecutionReceipt,
  AppSettings,
  AppSnapshot,
  AudioDiagnosticReport,
  AudioLevels,
  AuthSession,
  CalendarActionRequest,
  CalendarEvent,
  CalendarQueryResponse,
  CompanionReply,
  Connector,
  DailyMeetingStat,
  DetectedCallEvent,
  DispatchReceipt,
  DispatchUpdatedEvent,
  EmailActionRequest,
  HardwareProfile,
  LocalModelPack,
  LocalRuntimeStatus,
  MacOsPermissionsStatus,
  Meeting,
  MeetingAnalytics,
  MeetingDetail,
  MeetingInsights,
  MeetingSearchResult,
  MemoryMatch,
  MemoryRecallResponse,
  ModelPreset,
  PreMeetingBrief,
  ProjectTelemetryRollup,
  ReminderActionRequest,
  ResolvedContact,
  RuntimeProgressEvent,
  ShareLinkReceipt,
  SignInRequest,
  SimulationScenario,
  SubscriptionStatus,
  SyncReceipt,
  TeamAdminOverview,
  TeamMemberTelemetry,
  TrackerHit,
  TrackerKeywordCount,
  TranscriptSegment,
  UninstallRuntimeReceipt,
  WorkspaceAnalytics,
} from "./types";

export interface HelpyClient {
  getAppSnapshot(): Promise<AppSnapshot>;
  getAuthSession(): Promise<AuthSession | null>;
  signIn(request: SignInRequest): Promise<AuthSession>;
  refreshAuthSession(): Promise<AuthSession | null>;
  signOut(): Promise<void>;
  runSimulatedMeeting(
    scenario?: SimulationScenario,
    instant?: boolean
  ): Promise<MeetingDetail>;
  getTeamAdminOverview(trackerKeywords?: string[]): Promise<TeamAdminOverview>;
  startMeeting(title?: string | null, useFixtureAudio?: boolean): Promise<MeetingDetail>;
  stopMeeting(meetingId?: string | null): Promise<MeetingDetail>;
  retryMeeting(meetingId: string): Promise<MeetingDetail>;
  updateManualNotes(meetingId: string, manualNotes: string): Promise<Meeting>;
  updateMeetingTitle(meetingId: string, title: string): Promise<Meeting>;
  deleteMeeting(meetingId: string): Promise<void>;
  deleteTranscriptSegment(meetingId: string, segmentId: number): Promise<MeetingDetail>;
  clearTranscript(meetingId: string): Promise<MeetingDetail>;
  clearMeetingInsights(meetingId: string): Promise<MeetingDetail>;
  syncMacOsContacts(): Promise<ResolvedContact[]>;
  getMacOsPermissionsStatus(): Promise<MacOsPermissionsStatus>;
  requestMacOsPermission(
    kind: keyof MacOsPermissionsStatus
  ): Promise<MacOsPermissionsStatus>;
  updateInsights(
    meetingId: string,
    insights: MeetingInsights,
    actionChecks?: boolean[]
  ): Promise<MeetingDetail>;
  listMeetings(): Promise<Meeting[]>;
  searchMeetings(query: string): Promise<MeetingSearchResult[]>;
  getMeetingDetail(meetingId: string): Promise<MeetingDetail>;
  saveConnector(connector: Connector): Promise<Connector>;
  deleteConnector(connectorId: string): Promise<void>;
  testConnector(connectorId: string, meetingId?: string | null): Promise<DispatchReceipt>;
  dispatchMeeting(params: {
    meetingId: string;
    connectorId: string;
    renderedOverride?: string | null;
    dryRun: boolean;
    force: boolean;
  }): Promise<DispatchReceipt>;
  getSettings(): Promise<AppSettings>;
  saveSettings(settings: AppSettings): Promise<AppSettings>;
  saveSecret(key: string, value: string): Promise<void>;
  testAudioCapture(): Promise<AudioDiagnosticReport>;
  getModelPresets(): Promise<ModelPreset[]>;
  testLlmConnection(): Promise<string>;
  getUpcomingCalendarEvents(): Promise<CalendarQueryResponse>;
  getPreMeetingBrief(event: CalendarEvent): Promise<PreMeetingBrief>;
  checkActiveCall(): Promise<DetectedCallEvent | null>;
  dismissDetectedCall(appName: string): Promise<void>;
  getWorkspaceAnalytics(trackerKeywords?: string[]): Promise<WorkspaceAnalytics>;
  exportTelemetrySummary(trackerKeywords?: string[]): Promise<string>;
  getLocalRuntimeStatus(): Promise<LocalRuntimeStatus>;
  provisionLocalRuntime(packId?: string | null): Promise<LocalRuntimeStatus>;
  uninstallLocalAiRuntime(): Promise<UninstallRuntimeReceipt>;
  syncTelemetryToWebapp(trackerKeywords?: string[]): Promise<SyncReceipt>;
  publishShareableSummary(meetingId: string): Promise<ShareLinkReceipt>;
  askHelpyCompanion(question: string, meetingId?: string | null): Promise<CompanionReply>;
  createSoloNote(title?: string | null): Promise<MeetingDetail>;
  startNoteDictation(meetingId: string, useFixtureAudio?: boolean): Promise<MeetingDetail>;
  stopNoteDictation(meetingId?: string | null): Promise<MeetingDetail>;
  generateNoteInsights(meetingId: string): Promise<MeetingDetail>;
  factoryResetWorkspace(): Promise<AppSnapshot>;
  getMeetingMemory(
    meetingId?: string | null,
    query?: string | null,
    limit?: number | null
  ): Promise<MemoryRecallResponse>;
  executeActionCard(params: {
    meetingId: string;
    target: string;
    title: string;
    body: string;
    priority?: string | null;
    openInBrowser?: boolean | null;
  }): Promise<ActionCardExecutionReceipt>;
  searchContacts(query: string): Promise<ResolvedContact[]>;
  saveContact(
    displayName: string,
    email: string,
    organization?: string | null
  ): Promise<ResolvedContact>;
  executeEmailAction(request: EmailActionRequest): Promise<ActionCardExecutionReceipt>;
  executeCalendarAction(
    request: CalendarActionRequest
  ): Promise<ActionCardExecutionReceipt>;
  executeReminderAction(
    request: ReminderActionRequest
  ): Promise<ActionCardExecutionReceipt>;
  setMeetingProject(meetingId: string, projectName: string): Promise<string>;
  onMeetingStateChanged(cb: (meeting: Meeting) => void): Promise<() => void>;
  onAudioLevels(cb: (levels: AudioLevels) => void): Promise<() => void>;
  onTranscriptSegment(cb: (segment: TranscriptSegment) => void): Promise<() => void>;
  onDispatchUpdated(cb: (event: DispatchUpdatedEvent) => void): Promise<() => void>;
  onTrayStartMeeting(cb: () => void): Promise<() => void>;
  onTrayStopMeeting(cb: () => void): Promise<() => void>;
  onCallDetected(cb: (evt: DetectedCallEvent) => void): Promise<() => void>;
  onRuntimeProgress(cb: (evt: RuntimeProgressEvent) => void): Promise<() => void>;
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

class TauriHelpyClient implements HelpyClient {
  getAppSnapshot(): Promise<AppSnapshot> {
    return invoke<AppSnapshot>("get_app_snapshot");
  }

  getAuthSession(): Promise<AuthSession | null> {
    return invoke<AuthSession | null>("get_auth_session");
  }

  signIn(request: SignInRequest): Promise<AuthSession> {
    return invoke<AuthSession>("sign_in", { request });
  }

  refreshAuthSession(): Promise<AuthSession | null> {
    return invoke<AuthSession | null>("refresh_auth_session");
  }

  signOut(): Promise<void> {
    return invoke<void>("sign_out");
  }

  runSimulatedMeeting(
    scenario?: SimulationScenario,
    instant?: boolean
  ): Promise<MeetingDetail> {
    return invoke<MeetingDetail>("run_simulated_meeting", {
      scenario: scenario ?? null,
      instant: instant ?? false,
    });
  }

  getTeamAdminOverview(trackerKeywords?: string[]): Promise<TeamAdminOverview> {
    return invoke<TeamAdminOverview>("get_team_admin_overview", {
      trackerKeywords: trackerKeywords ?? null,
    });
  }

  startMeeting(title?: string | null, useFixtureAudio?: boolean): Promise<MeetingDetail> {
    return invoke<MeetingDetail>("start_meeting", {
      title: title ?? null,
      useFixtureAudio: useFixtureAudio ?? false,
    });
  }

  stopMeeting(meetingId?: string | null): Promise<MeetingDetail> {
    return invoke<MeetingDetail>("stop_meeting", {
      meetingId: meetingId ?? null,
    });
  }

  retryMeeting(meetingId: string): Promise<MeetingDetail> {
    return invoke<MeetingDetail>("retry_meeting", { meetingId });
  }

  updateManualNotes(meetingId: string, manualNotes: string): Promise<Meeting> {
    return invoke<Meeting>("update_manual_notes", { meetingId, manualNotes });
  }

  updateMeetingTitle(meetingId: string, title: string): Promise<Meeting> {
    return invoke<Meeting>("update_meeting_title", { meetingId, title });
  }

  deleteMeeting(meetingId: string): Promise<void> {
    return invoke<void>("delete_meeting", { meetingId });
  }

  deleteTranscriptSegment(meetingId: string, segmentId: number): Promise<MeetingDetail> {
    return invoke<MeetingDetail>("delete_transcript_segment", { meetingId, segmentId });
  }

  clearTranscript(meetingId: string): Promise<MeetingDetail> {
    return invoke<MeetingDetail>("clear_transcript", { meetingId });
  }

  clearMeetingInsights(meetingId: string): Promise<MeetingDetail> {
    return invoke<MeetingDetail>("clear_meeting_insights", { meetingId });
  }

  syncMacOsContacts(): Promise<ResolvedContact[]> {
    return invoke<ResolvedContact[]>("sync_macos_contacts");
  }

  getMacOsPermissionsStatus(): Promise<MacOsPermissionsStatus> {
    return invoke<MacOsPermissionsStatus>("get_macos_permissions_status");
  }

  requestMacOsPermission(
    kind: keyof MacOsPermissionsStatus
  ): Promise<MacOsPermissionsStatus> {
    return invoke<MacOsPermissionsStatus>("request_macos_permission", { kind });
  }

  updateInsights(
    meetingId: string,
    insights: MeetingInsights,
    actionChecks?: boolean[]
  ): Promise<MeetingDetail> {
    return invoke<MeetingDetail>("update_insights", {
      meetingId,
      insights,
      actionChecks: actionChecks ?? null,
    });
  }

  listMeetings(): Promise<Meeting[]> {
    return invoke<Meeting[]>("list_meetings");
  }

  searchMeetings(query: string): Promise<MeetingSearchResult[]> {
    return invoke<MeetingSearchResult[]>("search_meetings", { query });
  }

  getMeetingDetail(meetingId: string): Promise<MeetingDetail> {
    return invoke<MeetingDetail>("get_meeting_detail", { meetingId });
  }

  saveConnector(connector: Connector): Promise<Connector> {
    return invoke<Connector>("save_connector", { connector });
  }

  deleteConnector(connectorId: string): Promise<void> {
    return invoke<void>("delete_connector", { connectorId });
  }

  testConnector(connectorId: string, meetingId?: string | null): Promise<DispatchReceipt> {
    return invoke<DispatchReceipt>("test_connector", {
      connectorId,
      meetingId: meetingId ?? null,
    });
  }

  dispatchMeeting(params: {
    meetingId: string;
    connectorId: string;
    renderedOverride?: string | null;
    dryRun: boolean;
    force: boolean;
  }): Promise<DispatchReceipt> {
    return invoke<DispatchReceipt>("dispatch_meeting", {
      meetingId: params.meetingId,
      connectorId: params.connectorId,
      renderedOverride: params.renderedOverride ?? null,
      dryRun: params.dryRun,
      force: params.force,
    });
  }

  getSettings(): Promise<AppSettings> {
    return invoke<AppSettings>("get_settings");
  }

  saveSettings(settings: AppSettings): Promise<AppSettings> {
    return invoke<AppSettings>("save_settings", { settings });
  }

  saveSecret(key: string, value: string): Promise<void> {
    return invoke<void>("save_secret", { key, value });
  }

  testAudioCapture(): Promise<AudioDiagnosticReport> {
    return invoke<AudioDiagnosticReport>("test_audio_capture");
  }

  getModelPresets(): Promise<ModelPreset[]> {
    return invoke<ModelPreset[]>("get_model_presets");
  }

  testLlmConnection(): Promise<string> {
    return invoke<string>("test_llm_connection");
  }

  getUpcomingCalendarEvents(): Promise<CalendarQueryResponse> {
    return invoke<CalendarQueryResponse>("get_upcoming_calendar_events");
  }

  getPreMeetingBrief(event: CalendarEvent): Promise<PreMeetingBrief> {
    return invoke<PreMeetingBrief>("get_pre_meeting_brief", { event });
  }

  checkActiveCall(): Promise<DetectedCallEvent | null> {
    return invoke<DetectedCallEvent | null>("check_active_call");
  }

  dismissDetectedCall(appName: string): Promise<void> {
    return invoke<void>("dismiss_detected_call", { appName });
  }

  getWorkspaceAnalytics(trackerKeywords?: string[]): Promise<WorkspaceAnalytics> {
    return invoke<WorkspaceAnalytics>("get_workspace_analytics", {
      trackerKeywords: trackerKeywords ?? null,
    });
  }

  exportTelemetrySummary(trackerKeywords?: string[]): Promise<string> {
    return invoke<string>("export_telemetry_summary", {
      trackerKeywords: trackerKeywords ?? null,
    });
  }

  getLocalRuntimeStatus(): Promise<LocalRuntimeStatus> {
    return invoke<LocalRuntimeStatus>("get_local_runtime_status");
  }

  provisionLocalRuntime(packId?: string | null): Promise<LocalRuntimeStatus> {
    return invoke<LocalRuntimeStatus>("provision_local_runtime", {
      packId: packId ?? null,
    });
  }

  uninstallLocalAiRuntime(): Promise<UninstallRuntimeReceipt> {
    return invoke<UninstallRuntimeReceipt>("uninstall_local_ai_runtime");
  }

  syncTelemetryToWebapp(trackerKeywords?: string[]): Promise<SyncReceipt> {
    return invoke<SyncReceipt>("sync_telemetry_to_webapp", {
      trackerKeywords: trackerKeywords ?? null,
    });
  }

  publishShareableSummary(meetingId: string): Promise<ShareLinkReceipt> {
    return invoke<ShareLinkReceipt>("publish_shareable_summary", {
      meetingId,
    });
  }

  askHelpyCompanion(question: string, meetingId?: string | null): Promise<CompanionReply> {
    return invoke<CompanionReply>("ask_helpy_companion", {
      question,
      meetingId: meetingId ?? null,
    });
  }

  createSoloNote(title?: string | null): Promise<MeetingDetail> {
    return invoke<MeetingDetail>("create_solo_note", {
      title: title ?? null,
    });
  }

  startNoteDictation(meetingId: string, useFixtureAudio?: boolean): Promise<MeetingDetail> {
    return invoke<MeetingDetail>("start_note_dictation", {
      meetingId,
      useFixtureAudio: useFixtureAudio ?? null,
    });
  }

  stopNoteDictation(meetingId?: string | null): Promise<MeetingDetail> {
    return invoke<MeetingDetail>("stop_note_dictation", {
      meetingId: meetingId ?? null,
    });
  }

  generateNoteInsights(meetingId: string): Promise<MeetingDetail> {
    return invoke<MeetingDetail>("generate_note_insights", { meetingId });
  }

  factoryResetWorkspace(): Promise<AppSnapshot> {
    return invoke<AppSnapshot>("factory_reset_workspace");
  }

  getMeetingMemory(
    meetingId?: string | null,
    query?: string | null,
    limit?: number | null
  ): Promise<MemoryRecallResponse> {
    return invoke<MemoryRecallResponse>("get_meeting_memory", {
      meetingId: meetingId ?? null,
      query: query ?? null,
      limit: limit ?? null,
    });
  }

  executeActionCard(params: {
    meetingId: string;
    target: string;
    title: string;
    body: string;
    priority?: string | null;
    openInBrowser?: boolean | null;
  }): Promise<ActionCardExecutionReceipt> {
    return invoke<ActionCardExecutionReceipt>("execute_action_card", {
      meetingId: params.meetingId,
      target: params.target,
      title: params.title,
      body: params.body,
      priority: params.priority ?? null,
      openInBrowser: params.openInBrowser ?? null,
    });
  }

  searchContacts(query: string): Promise<ResolvedContact[]> {
    return invoke<ResolvedContact[]>("search_contacts", { query });
  }

  saveContact(
    displayName: string,
    email: string,
    organization?: string | null
  ): Promise<ResolvedContact> {
    return invoke<ResolvedContact>("save_contact", {
      displayName,
      email,
      organization: organization ?? null,
    });
  }

  executeEmailAction(request: EmailActionRequest): Promise<ActionCardExecutionReceipt> {
    return invoke<ActionCardExecutionReceipt>("execute_email_action", { request });
  }

  executeCalendarAction(
    request: CalendarActionRequest
  ): Promise<ActionCardExecutionReceipt> {
    return invoke<ActionCardExecutionReceipt>("execute_calendar_action", { request });
  }

  executeReminderAction(
    request: ReminderActionRequest
  ): Promise<ActionCardExecutionReceipt> {
    return invoke<ActionCardExecutionReceipt>("execute_reminder_action", { request });
  }

  setMeetingProject(meetingId: string, projectName: string): Promise<string> {
    return invoke<string>("set_meeting_project", { meetingId, projectName });
  }

  async onMeetingStateChanged(cb: (meeting: Meeting) => void): Promise<() => void> {
    const unlisten: UnlistenFn = await listen<Meeting>("meeting:state_changed", (e) =>
      cb(e.payload)
    );
    return unlisten;
  }

  async onAudioLevels(cb: (levels: AudioLevels) => void): Promise<() => void> {
    const unlisten: UnlistenFn = await listen<AudioLevels>("audio:levels", (e) =>
      cb(e.payload)
    );
    return unlisten;
  }

  async onTranscriptSegment(cb: (segment: TranscriptSegment) => void): Promise<() => void> {
    const unlisten: UnlistenFn = await listen<TranscriptSegment>("transcript:segment", (e) =>
      cb(e.payload)
    );
    return unlisten;
  }

  async onDispatchUpdated(cb: (event: DispatchUpdatedEvent) => void): Promise<() => void> {
    const unlisten: UnlistenFn = await listen<DispatchUpdatedEvent>("dispatch:updated", (e) =>
      cb(e.payload)
    );
    return unlisten;
  }

  async onTrayStartMeeting(cb: () => void): Promise<() => void> {
    const unlisten: UnlistenFn = await listen("tray:start_meeting", () => cb());
    return unlisten;
  }

  async onTrayStopMeeting(cb: () => void): Promise<() => void> {
    const unlisten: UnlistenFn = await listen("tray:stop_meeting", () => cb());
    return unlisten;
  }

  async onCallDetected(cb: (evt: DetectedCallEvent) => void): Promise<() => void> {
    const unlisten: UnlistenFn = await listen<DetectedCallEvent>("call:detected", (e) =>
      cb(e.payload)
    );
    return unlisten;
  }

  async onRuntimeProgress(cb: (evt: RuntimeProgressEvent) => void): Promise<() => void> {
    const unlisten: UnlistenFn = await listen<RuntimeProgressEvent>("runtime:progress", (e) =>
      cb(e.payload)
    );
    return unlisten;
  }
}

const DEFAULT_MODEL_PRESETS: ModelPreset[] = [
  {
    id: "bundled-local",
    name: "Bundled Local (Zero-Setup)",
    kind: "stt",
    execution_mode: "local",
    backend: "bundled_local",
    base_url: "",
    model: "apple-speech-on-device",
    secret_key: null,
    description: "Zero-setup on-device transcription using Whisper when provisioned or native Apple Speech recognition.",
    is_free: true,
  },
  {
    id: "openrouter-free",
    name: "OpenRouter Free",
    kind: "llm",
    execution_mode: "cloud",
    backend: "openrouter",
    base_url: "https://openrouter.ai/api/v1",
    model: "openrouter/free",
    secret_key: "openrouter_api_key",
    description: "Zero-cost cloud insights via OpenRouter free router with automatic schema fallback.",
    is_free: true,
  },
  {
    id: "ollama-qwen25-7b",
    name: "Ollama Qwen 2.5 7B",
    kind: "llm",
    execution_mode: "local",
    backend: "ollama",
    base_url: "http://127.0.0.1:11434/v1",
    model: "qwen2.5:7b-instruct-q4_K_M",
    secret_key: null,
    description: "High-accuracy local quantized 7B model with keep_alive=0 memory release.",
    is_free: true,
  },
  {
    id: "ollama-gemma3-4b",
    name: "Ollama Gemma 3 4B",
    kind: "llm",
    execution_mode: "local",
    backend: "ollama",
    base_url: "http://127.0.0.1:11434/v1",
    model: "gemma3:4b",
    secret_key: null,
    description: "Lightweight local 4B model for 8 GB laptops and fast post-call summaries.",
    is_free: true,
  },
  {
    id: "groq-whisper-turbo",
    name: "Groq Whisper Turbo",
    kind: "stt",
    execution_mode: "cloud",
    backend: "groq_whisper",
    base_url: "https://api.groq.com/openai/v1/audio/transcriptions",
    model: "whisper-large-v3-turbo",
    secret_key: "groq_api_key",
    description: "Ultra-fast cloud Whisper Large v3 Turbo transcription via Groq free tier.",
    is_free: true,
  },
  {
    id: "local-whisper-cpp",
    name: "Local Whisper.cpp",
    kind: "stt",
    execution_mode: "local",
    backend: "whisper_cpp",
    base_url: "",
    model: "large-v3-turbo-q5",
    secret_key: null,
    description: "100% offline quantized whisper.cpp speech-to-text on your machine.",
    is_free: true,
  },
];

const SIMULATED_SCENARIOS: Record<
  SimulationScenario,
  {
    title: string;
    durationSeconds: number;
    turns: Array<{ speaker: "me" | "others"; start_ms: number; end_ms: number; text: string }>;
    insights: MeetingInsights;
  }
> = {
  enterprise_sales: {
    title: "Acme Corp Enterprise Pilot & Security Review",
    durationSeconds: 124,
    turns: [
      {
        speaker: "me",
        start_ms: 0,
        end_ms: 9500,
        text: "Thanks for joining today. Let us walk through Acme Corp's rollout timeline and enterprise pricing tier.",
      },
      {
        speaker: "others",
        start_ms: 10200,
        end_ms: 21000,
        text: "Appreciate it. Our security team is comparing your local-first architecture against a legacy cloud competitor.",
      },
      {
        speaker: "me",
        start_ms: 22000,
        end_ms: 33500,
        text: "Unlike that competitor, Helpy keeps raw audio and transcripts on-device and stores API tokens only in the OS keychain.",
      },
      {
        speaker: "others",
        start_ms: 34200,
        end_ms: 45000,
        text: "Keeping credentials in the OS keychain helps our security review. What about LLM routing when we want zero local GPU load?",
      },
      {
        speaker: "me",
        start_ms: 46000,
        end_ms: 57500,
        text: "You can switch from local Ollama to OpenRouter free or enterprise endpoints in one click with strict JSON schema validation.",
      },
      {
        speaker: "others",
        start_ms: 58300,
        end_ms: 69500,
        text: "Good. On pricing, how many seats are included in the Team and Enterprise plans for our 40-person revenue team?",
      },
      {
        speaker: "me",
        start_ms: 70200,
        end_ms: 81500,
        text: "Team covers up to 25 seats with shared trackers, while Enterprise includes unlimited seats, SSO, and Level 1 edge telemetry.",
      },
      {
        speaker: "others",
        start_ms: 82300,
        end_ms: 93000,
        text: "Edge telemetry without syncing raw audio is a clear differentiator over our current competitor.",
      },
      {
        speaker: "me",
        start_ms: 93800,
        end_ms: 104000,
        text: "We also export structured recaps directly to Markdown vaults, Teams, or webhooks with idempotent delivery.",
      },
      {
        speaker: "others",
        start_ms: 104800,
        end_ms: 113000,
        text: "Our target timeline is a pilot launch next Tuesday if security sign-off lands by Friday.",
      },
      {
        speaker: "me",
        start_ms: 113600,
        end_ms: 119500,
        text: "I will send the updated pricing sheet, security architecture packet, and keychain audit note today.",
      },
      {
        speaker: "others",
        start_ms: 120000,
        end_ms: 124000,
        text: "Sounds great. Let us reconvene Monday morning to lock the pilot seats.",
      },
    ],
    insights: {
      title: "Acme Corp Enterprise Pilot & Security Review",
      language: "en",
      executive_summary:
        "Aligned with Acme Corp on a 40-seat Enterprise pilot starting Tuesday. Confirmed local-first privacy, OS keychain credential isolation, OpenRouter model switching, and Tier 1 Edge Telemetry ahead of Friday security sign-off.",
      key_decisions: [
        "Evaluate 40-seat Enterprise tier with SSO and Level 1 Edge Telemetry",
        "Keep all raw audio and transcripts local while storing API tokens exclusively in the OS keychain",
        "Target Tuesday pilot kickoff pending Friday security sign-off",
      ],
      action_items: [
        {
          task: "Send Enterprise pricing breakdown and security architecture packet",
          owner: "me",
          due_hint: "Today",
          priority: "high",
        },
        {
          task: "Share OS keychain audit summary for compliance review",
          owner: "me",
          due_hint: "Thursday",
          priority: "high",
        },
        {
          task: "Confirm pilot seat list and complete security sign-off",
          owner: "other",
          due_hint: "Friday",
          priority: "medium",
        },
      ],
      follow_up_suggestions: [
        {
          type: "email_draft",
          title: "Pilot pricing & security follow-up",
          suggested_content:
            "Hi team, attached is our Enterprise pricing breakdown, security architecture overview, and OS keychain credential audit note ahead of Friday's review.",
        },
        {
          type: "risk_alert",
          title: "Friday security sign-off gate",
          suggested_content:
            "Tuesday pilot launch depends on completing security sign-off by Friday afternoon.",
        },
      ],
      open_questions: [
        "Does Acme Corp prefer local Ollama inference or OpenRouter enterprise endpoints for the pilot?",
      ],
    },
  },
  product_sprint: {
    title: "Helpy v0.3 Commercial Release Sprint Sync",
    durationSeconds: 120,
    turns: [
      {
        speaker: "me",
        start_ms: 0,
        end_ms: 10000,
        text: "Welcome to our v0.3 sprint sync. Let us review the release timeline, security checks, and OpenRouter preset reliability.",
      },
      {
        speaker: "others",
        start_ms: 11000,
        end_ms: 22500,
        text: "Audio capture and Whisper.cpp diarization are green. We also verified that keychain secret storage never writes tokens to SQLite.",
      },
      {
        speaker: "me",
        start_ms: 23500,
        end_ms: 35000,
        text: "Awesome. How is the Team Admin Edge Telemetry dashboard looking compared to our nearest competitor?",
      },
      {
        speaker: "others",
        start_ms: 36000,
        end_ms: 48000,
        text: "Our local-first design computes talk-to-listen ratio and pricing tracker hits locally, so zero raw transcripts leave the laptop.",
      },
      {
        speaker: "me",
        start_ms: 49000,
        end_ms: 61000,
        text: "Let us make sure dry-run connector previews work out of the box with a seeded local Markdown vault.",
      },
      {
        speaker: "others",
        start_ms: 62000,
        end_ms: 74500,
        text: "Done. Users can test OpenRouter or Ollama insights and dispatch a full Markdown recap immediately.",
      },
      {
        speaker: "me",
        start_ms: 75500,
        end_ms: 88000,
        text: "What is our biggest timeline risk before Friday's beta milestone?",
      },
      {
        speaker: "others",
        start_ms: 89000,
        end_ms: 101000,
        text: "Only packaging notarization and confirming pricing tier badges in the account modal.",
      },
      {
        speaker: "me",
        start_ms: 102000,
        end_ms: 111500,
        text: "I will take the pricing badge polish and security checklist verification today.",
      },
      {
        speaker: "others",
        start_ms: 112200,
        end_ms: 120000,
        text: "Great, I will finish the release notes and schedule Monday's sprint retro.",
      },
    ],
    insights: {
      title: "Helpy v0.3 Commercial Release Sprint Sync",
      language: "en",
      executive_summary:
        "Reviewed Helpy v0.3 release readiness across dual-channel diarization, OS keychain token isolation, OpenRouter preset fallback, and PII-free Team Admin Edge Telemetry ahead of Friday's beta milestone.",
      key_decisions: [
        "Auto-seed a local Demo Markdown Vault connector when no connectors exist",
        "Enforce Tier 1 Edge Telemetry aggregation with zero raw transcripts synced",
      ],
      action_items: [
        {
          task: "Finalize pricing tier badges and security checklist verification",
          owner: "me",
          due_hint: "Today",
          priority: "high",
        },
        {
          task: "Complete v0.3 release notes and packaging notarization check",
          owner: "other",
          due_hint: "Friday",
          priority: "medium",
        },
      ],
      follow_up_suggestions: [
        {
          type: "chat_message",
          title: "Sprint beta readiness update",
          suggested_content:
            "v0.3 demo pipeline, OpenRouter preset, and Team Admin Edge Telemetry verified green; remaining gate is Friday notarization.",
        },
        {
          type: "risk_alert",
          title: "Notarization timeline dependency",
          suggested_content: "Friday beta release requires completing macOS packaging notarization.",
        },
      ],
      open_questions: [
        "Which default tracker keywords should be pre-pinned in the Team Admin view?",
      ],
    },
  },
};

export interface InMemoryHelpyOptions {
  initialAuthSession?: AuthSession | null;
  onboardingCompleted?: boolean;
  tourCompleted?: boolean;
  seedDemoData?: boolean;
}

export function createInMemoryHelpyClient(options?: InMemoryHelpyOptions): HelpyClient {
  const nowSec = Math.floor(Date.now() / 1000);
  const seedDemoData = options?.seedDemoData ?? true;
  let authSession: AuthSession | null =
    options && "initialAuthSession" in options
      ? (options.initialAuthSession ?? null)
      : {
          user_id: "usr-demo-pro",
          email: "pro@helpy.ai",
          display_name: "Alex Rivera",
          organization: "Helpy Pro Workspace",
          plan: "pro",
          role: "member",
          auth_method: "demo_pro",
          signed_in_at: nowSec,
          session_secret_key: "helpy_auth_session_token",
          subscription_status: "trialing",
          trial_days_remaining: 14,
          seats_licensed: 1,
        };
  const sampleInsights: MeetingInsights = {
    title: "Q4 Local Privacy Architecture Sync",
    language: "en",
    executive_summary:
      "Aligned on local-first dual-channel capture, OS Keychain credential isolation, and post-Stop Ollama insights with immediate memory release.",
    key_decisions: [
      "Keep LLM unloaded during calls and send keep_alive=0 after inference",
      "Prioritize manual Markdown notes over raw transcript text",
    ],
    action_items: [
      {
        task: "Verify Markdown Obsidian vault export formatting",
        owner: "me",
        due_hint: "Friday",
        priority: "high",
      },
      {
        task: "Run 30-minute memory budget simulation",
        owner: "other",
        due_hint: "Monday",
        priority: "medium",
      },
    ],
    follow_up_suggestions: [
      {
        type: "email_draft",
        title: "Send architecture recap to engineering",
        suggested_content:
          "Team, we finalized the local-first audio pipeline and Keychain connector model for MVP v0.1.",
      },
      {
        type: "chat_message",
        title: "Post quick update in #helpy-dev",
        suggested_content: "Phase 5 UI and E2E verification are ready for review.",
      },
      {
        type: "risk_alert",
        title: "Confirm ScreenCaptureKit audio permission",
        suggested_content:
          "Ensure macOS Screen Recording permission is enabled for system audio capture.",
      },
    ],
    open_questions: ["Should Linux PipeWire loopback target v0.2?"],
  };

  let settings: AppSettings = {
    stt_model: "large-v3-turbo-q5",
    stt_backend: "mock",
    llm_backend: "ollama",
    llm_base_url: "http://127.0.0.1:11434/v1",
    llm_model: "qwen2.5:7b-instruct-q4_K_M",
    byok_secret_key: null,
    vad_model_path: null,
    whisper_binary_path: null,
    whisper_model_path: null,
    auto_dispatch_enabled: true,
    execution_mode: "local",
    onboarding_completed: options?.onboardingCompleted ?? true,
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
    tour_completed: options?.tourCompleted ?? true,
  };

  let bundleReady = false;
  const localModelPacks: LocalModelPack[] = [
    {
      id: "helpy-compact-local",
      name: "Fast Mode (Compact Mac)",
      vad_component: "Voice Activity Filter",
      stt_component: "Fast Voice Transcription",
      llm_component: "Compact Local AI",
      disk_mb: 2850,
      peak_ram_mb: 1450,
      recommended_min_ram_gb: 8,
      description:
        "Fast, battery-friendly local AI tuned for Macs with 8 GB memory or higher.",
    },
    {
      id: "helpy-pro-local",
      name: "Balanced Mode (Recommended)",
      vad_component: "Voice Activity Filter",
      stt_component: "High-Accuracy Voice",
      llm_component: "Balanced Local AI",
      disk_mb: 5400,
      peak_ram_mb: 1650,
      recommended_min_ram_gb: 12,
      description:
        "Best balance of accuracy and speed for Macs with 12 GB memory or higher.",
    },
    {
      id: "helpy-ultra-local",
      name: "Maximum Accuracy Mode",
      vad_component: "Voice Activity Filter",
      stt_component: "High-Accuracy Voice",
      llm_component: "Maximum Accuracy Local AI",
      disk_mb: 7200,
      peak_ram_mb: 4800,
      recommended_min_ram_gb: 16,
      description:
        "Highest summary quality for Apple Silicon Macs with 16 GB memory or higher.",
    },
  ];
  const hardwareProfile: HardwareProfile = {
    os: "macos",
    arch: "aarch64",
    cpu_cores: 8,
    total_ram_gb: 16,
    is_apple_silicon: true,
  };
  const buildLocalRuntimeStatus = (packOverride?: string | null): LocalRuntimeStatus => {
    const requestedPack = (packOverride ?? settings.local_runtime_pack ?? "auto").trim();
    const autoPack =
      hardwareProfile.total_ram_gb < 12 ? localModelPacks[0] : localModelPacks[1];
    const selectedPack =
      requestedPack && requestedPack !== "auto"
        ? localModelPacks.find((p) => p.id === requestedPack) ?? autoPack
        : autoPack;
    const recommendedThreads = settings.low_impact_mode ? 4 : 7;
    const policy = {
      recommended_threads: recommendedThreads,
      background_qos: settings.low_impact_mode,
      llm_idle_shutdown_seconds: 0,
      max_call_ram_mb: hardwareProfile.total_ram_gb < 12 ? 1500 : 1800,
      eu_zdr_local_compliant: true,
    };
    return {
      hardware: { ...hardwareProfile },
      policy,
      selected_pack: { ...selectedPack },
      available_packs: localModelPacks.map((p) => ({ ...p })),
      runtime_dir: "~/Library/Application Support/ai.helpy.desktop/runtime",
      bundle_ready: bundleReady,
      runtime_mode: bundleReady ? "local_llm_live" : "builtin_ready",
      status_message: bundleReady
        ? `${selectedPack.name} is installed and ready on your Mac.`
        : `${selectedPack.name} is recommended for your Mac and ready to activate.`,
      llm_engine_ready: true,
      llm_model_ready: bundleReady,
      llm_server_running: bundleReady,
      llm_model_file:
        selectedPack.id === "helpy-compact-local"
          ? "qwen2.5-1.5b-instruct-q4_k_m.gguf"
          : selectedPack.id === "helpy-ultra-local"
            ? "Qwen2.5-7B-Instruct-Q4_K_M.gguf"
            : "qwen2.5-3b-instruct-q4_k_m.gguf",
      llm_model_size_mb:
        selectedPack.id === "helpy-compact-local"
          ? 1120
          : selectedPack.id === "helpy-ultra-local"
            ? 4680
            : 1930,
      llm_endpoint: "http://127.0.0.1:11435/v1",
      stt_engine_ready: true,
      stt_model_ready: bundleReady,
    };
  };

  const secrets = new Map<string, string>();
  const connectors: Connector[] = seedDemoData
    ? [
        {
          id: "conn-markdown-vault",
          connector_type: "markdown",
          name: "Obsidian Meeting Vault",
          config_json: JSON.stringify({ output_dir: "~/Documents/HelpyNotes" }),
          enabled: true,
          auto_dispatch: false,
        },
        {
          id: "conn-email-draft",
          connector_type: "email_draft",
          name: "Default Mail Draft",
          config_json: JSON.stringify({ to: ["team@example.invalid"] }),
          enabled: true,
          auto_dispatch: false,
        },
      ]
    : [];

  const meetings: Meeting[] = seedDemoData
    ? [
        {
          id: "mtg-demo-1",
          title: sampleInsights.title,
          status: "READY_FOR_REVIEW",
          last_valid_status: null,
          last_error: null,
          started_at: nowSec - 1800,
          ended_at: nowSec - 600,
          manual_notes: "- Decided: keep LLM lazy and store secrets only in Keychain.",
          insights_json: JSON.stringify(sampleInsights),
          created_at: nowSec - 1800,
        },
      ]
    : [];

  const segmentsByMeeting = new Map<string, TranscriptSegment[]>(
    seedDemoData
      ? [
          [
            "mtg-demo-1",
            [
              {
                id: 1,
                meeting_id: "mtg-demo-1",
                speaker: "me",
                start_ms: 1200,
                end_ms: 16800,
                text: "Let us review the Q4 local-first meeting capture milestones.",
              },
              {
                id: 2,
                meeting_id: "mtg-demo-1",
                speaker: "others",
                start_ms: 17500,
                end_ms: 34200,
                text: "Agreed, keeping Ollama unloaded during calls preserves memory.",
              },
            ],
          ],
        ]
      : []
  );
  const dispatchLogsByMeeting = new Map<string, MeetingDetail["dispatch_logs"]>(
    seedDemoData ? [["mtg-demo-1", []]] : []
  );
  const actionChecksByMeeting = new Map<string, boolean[]>(
    seedDemoData ? [["mtg-demo-1", [false, false]]] : []
  );

  const upcomingEvents: CalendarEvent[] = [
    {
      id: "evt-demo-1",
      title: "Q4 Local Privacy Architecture Follow-Up",
      start_at: nowSec + 900,
      end_at: nowSec + 2700,
      attendees: [
        { name: "Alice Chen", email: "alice@example.invalid" },
        { name: "Marcus Vance", email: "marcus@example.invalid" },
      ],
      notes: "Review Obsidian vault export and memory budget benchmarks.",
      meeting_url: "https://zoom.us/j/984112233",
    },
  ];

  const dismissedApps = new Map<string, number>();
  const meetingProjects = new Map<string, string>();
  const savedContacts: ResolvedContact[] = [
    {
      display_name: "Noelia Garcia",
      email: "noelia@empresa.com",
      organization: "Empresa",
      source: "macos_contacts",
    },
    {
      display_name: "Carlos Ruiz",
      email: "carlos@acme.com",
      organization: "Acme",
      source: "calendar_history",
    },
  ];

  const upsertContact = (
    displayName: string,
    email: string,
    organization?: string | null,
    source = "helpy_directory"
  ): ResolvedContact => {
    const cleanEmail = email.trim().toLowerCase();
    const cleanName = displayName.trim() || cleanEmail;
    const existingIdx = savedContacts.findIndex(
      (c) => c.email.toLowerCase() === cleanEmail
    );
    const entry: ResolvedContact = {
      display_name: cleanName,
      email: email.trim(),
      organization: organization?.trim() || null,
      source,
    };
    if (existingIdx >= 0) {
      savedContacts[existingIdx] = entry;
    } else {
      savedContacts.unshift(entry);
    }
    return { ...entry };
  };

  const resolveProjectName = (meeting: Meeting, parsed: MeetingInsights | null): string => {
    const explicit = meetingProjects.get(meeting.id)?.trim();
    if (explicit) {
      return explicit;
    }
    const rawTitle = (meeting.title?.trim() || parsed?.title || "").trim();
    for (const sep of [" - ", ": ", " / "]) {
      const idx = rawTitle.indexOf(sep);
      if (idx > 1) {
        const prefix = rawTitle.slice(0, idx).trim();
        const lower = prefix.toLowerCase();
        if (
          sep === ": " &&
          ["1", "1:1", "follow-up", "re", "fw", "note", "nota"].includes(lower)
        ) {
          continue;
        }
        if (prefix.length >= 2 && prefix.length <= 36) {
          return prefix;
        }
      }
    }
    return "General";
  };

  let activeRecordingId: string | null = null;
  let nextSegmentId = 10;

  const stateListeners = new Set<(m: Meeting) => void>();
  const levelListeners = new Set<(l: AudioLevels) => void>();
  const segmentListeners = new Set<(s: TranscriptSegment) => void>();
  const dispatchListeners = new Set<(e: DispatchUpdatedEvent) => void>();
  const callDetectedListeners = new Set<(e: DetectedCallEvent) => void>();
  const runtimeProgressListeners = new Set<(evt: RuntimeProgressEvent) => void>();

  const getDetail = (id: string): MeetingDetail => {
    const meeting = meetings.find((m) => m.id === id);
    if (!meeting) {
      throw new Error(`Meeting ${id} not found`);
    }
    const insights = meeting.insights_json
      ? (JSON.parse(meeting.insights_json) as MeetingInsights)
      : null;
    const itemCount = insights ? insights.action_items.length : 0;
    const checks = [...(actionChecksByMeeting.get(id) ?? [])];
    while (checks.length < itemCount) {
      checks.push(false);
    }
    return {
      meeting: { ...meeting },
      project_name: resolveProjectName(meeting, insights),
      segments: [...(segmentsByMeeting.get(id) ?? [])],
      dispatch_logs: [...(dispatchLogsByMeeting.get(id) ?? [])],
      action_checks: checks.slice(0, itemCount),
    };
  };

  const renderMarkdownPreview = (detail: MeetingDetail): string => {
    const insights = detail.meeting.insights_json
      ? (JSON.parse(detail.meeting.insights_json) as MeetingInsights)
      : sampleInsights;
    const lines = [
      `# ${detail.meeting.title ?? insights.title}`,
      "",
      "## Executive Summary",
      insights.executive_summary,
      "",
      "## Key Decisions",
      ...insights.key_decisions.map((d) => `- ${d}`),
      "",
      "## Action Items",
      ...insights.action_items.map(
        (item, idx) =>
          `- [${detail.action_checks[idx] ? "x" : " "}] [${item.priority}] ${item.task} (owner: ${item.owner})`
      ),
    ];
    if (detail.meeting.manual_notes.trim()) {
      lines.push("", "## Manual Notes", detail.meeting.manual_notes.trim());
    }
    return lines.join("\n");
  };

  const computeAnalytics = (trackerKeywords: string[] = []): WorkspaceAnalytics => {
    const dailyMap = new Map<string, { meeting_count: number; total_minutes: number }>();
    const perMeeting: MeetingAnalytics[] = [];
    const searchTexts: Array<{ id: string; text: string }> = [];
    const projectMap = new Map<
      string,
      {
        meeting_count: number;
        total_minutes: number;
        action_items_total: number;
        action_items_completed: number;
      }
    >();

    let totalDurationSec = 0;
    let timedCallCount = 0;
    let weightedMeTalkMs = 0;
    let weightedTotalTalkMs = 0;
    let totalActions = 0;
    let totalActionsDone = 0;
    let followUpSum = 0;
    let followUpCount = 0;
    let totalDispatchesSent = 0;

    for (const meeting of meetings) {
      const segs = segmentsByMeeting.get(meeting.id) ?? [];
      const logs = dispatchLogsByMeeting.get(meeting.id) ?? [];
      const parsed: MeetingInsights | null = meeting.insights_json
        ? (JSON.parse(meeting.insights_json) as MeetingInsights)
        : null;
      const title = meeting.title?.trim() || parsed?.title || "Untitled Note";
      const isSoloNote = meeting.id.startsWith("note-") && segs.length === 0;
      const durationSeconds = isSoloNote
        ? 0
        : meeting.ended_at != null
          ? Math.max(0, meeting.ended_at - meeting.started_at)
          : Math.floor(
              segs.reduce((max, s) => Math.max(max, s.end_ms), 0) / 1000
            );
      if (!isSoloNote && durationSeconds > 0) {
        timedCallCount += 1;
      }
      totalDurationSec += durationSeconds;

      let meTalkMs = 0;
      let othersTalkMs = 0;
      let longestMeMonologueMs = 0;
      let activeSpan: [number, number] | null = null;

      for (const seg of segs) {
        const start = Math.max(0, seg.start_ms);
        const end = Math.max(start, seg.end_ms);
        const dur = end - start;
        if (seg.speaker === "me") {
          meTalkMs += dur;
          if (activeSpan && start - activeSpan[1] <= 3000) {
            activeSpan = [activeSpan[0], Math.max(activeSpan[1], end)];
          } else {
            if (activeSpan) {
              longestMeMonologueMs = Math.max(
                longestMeMonologueMs,
                activeSpan[1] - activeSpan[0]
              );
            }
            activeSpan = [start, end];
          }
        } else {
          othersTalkMs += dur;
          if (activeSpan) {
            longestMeMonologueMs = Math.max(
              longestMeMonologueMs,
              activeSpan[1] - activeSpan[0]
            );
            activeSpan = null;
          }
        }
      }
      if (activeSpan) {
        longestMeMonologueMs = Math.max(
          longestMeMonologueMs,
          activeSpan[1] - activeSpan[0]
        );
      }

      const totalTalk = meTalkMs + othersTalkMs;
      const talkToListenRatio = totalTalk > 0 ? meTalkMs / totalTalk : 0;
      if (!isSoloNote && totalTalk > 0) {
        weightedMeTalkMs += meTalkMs;
        weightedTotalTalkMs += totalTalk;
      }

      const actionItemsTotal = parsed ? parsed.action_items.length : 0;
      const riskAlertCount = parsed
        ? parsed.follow_up_suggestions.filter((s) => s.type === "risk_alert").length
        : 0;
      const checks = actionChecksByMeeting.get(meeting.id) ?? [];
      const actionItemsCompleted = checks
        .slice(0, actionItemsTotal)
        .filter(Boolean).length;
      totalActions += actionItemsTotal;
      totalActionsDone += actionItemsCompleted;

      const projectName = resolveProjectName(meeting, parsed);
      const prevProj = projectMap.get(projectName) ?? {
        meeting_count: 0,
        total_minutes: 0,
        action_items_total: 0,
        action_items_completed: 0,
      };
      projectMap.set(projectName, {
        meeting_count: prevProj.meeting_count + 1,
        total_minutes: prevProj.total_minutes + durationSeconds / 60,
        action_items_total: prevProj.action_items_total + actionItemsTotal,
        action_items_completed: prevProj.action_items_completed + actionItemsCompleted,
      });

      let firstSentAt: number | null = null;
      for (const log of logs) {
        if (log.status === "SENT") {
          totalDispatchesSent += 1;
          if (log.sent_at != null) {
            firstSentAt =
              firstSentAt == null ? log.sent_at : Math.min(firstSentAt, log.sent_at);
          }
        }
      }

      const speedToFollowUp =
        meeting.ended_at != null && firstSentAt != null
          ? Math.max(0, firstSentAt - meeting.ended_at)
          : null;
      if (speedToFollowUp != null) {
        followUpSum += speedToFollowUp;
        followUpCount += 1;
      }

      const dateStr = buildLocalDateKey(meeting.started_at);
      const prevDay = dailyMap.get(dateStr) ?? { meeting_count: 0, total_minutes: 0 };
      dailyMap.set(dateStr, {
        meeting_count: prevDay.meeting_count + 1,
        total_minutes: prevDay.total_minutes + durationSeconds / 60,
      });

      const searchable = [
        title,
        meeting.manual_notes,
        parsed?.executive_summary ?? "",
        ...(parsed?.key_decisions ?? []),
        ...(parsed?.action_items.map((a) => a.task) ?? []),
        ...segs.map((s) => s.text),
      ]
        .join("\n")
        .toLowerCase();
      searchTexts.push({ id: meeting.id, text: searchable });

      perMeeting.push({
        meeting_id: meeting.id,
        title,
        started_at: meeting.started_at,
        duration_seconds: durationSeconds,
        me_talk_ms: meTalkMs,
        others_talk_ms: othersTalkMs,
        talk_to_listen_ratio: talkToListenRatio,
        longest_me_monologue_ms: longestMeMonologueMs,
        action_items_total: actionItemsTotal,
        action_items_completed: actionItemsCompleted,
        speed_to_follow_up_seconds: speedToFollowUp,
        risk_alert_count: riskAlertCount,
      });
    }

    const seenTrackerKeys = new Set<string>();
    const trackerHits: TrackerHit[] = trackerKeywords
      .map((kw) => kw.trim())
      .filter((kw) => {
        if (!kw) {
          return false;
        }
        const key = kw.toLowerCase();
        if (seenTrackerKeys.has(key)) {
          return false;
        }
        seenTrackerKeys.add(key);
        return true;
      })
      .map((keyword) => {
        const escaped = keyword.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
        const pattern = new RegExp(`(^|[^\\p{L}\\p{N}_])${escaped}(?=[^\\p{L}\\p{N}_]|$)`, "giu");
        let matchCount = 0;
        const meetingIds: string[] = [];
        for (const item of searchTexts) {
          const matches = item.text.match(pattern)?.length ?? 0;
          if (matches > 0) {
            matchCount += matches;
            meetingIds.push(item.id);
          }
        }
        return {
          keyword,
          match_count: matchCount,
          meeting_ids: meetingIds,
        };
      });

    const meetingsByDay: DailyMeetingStat[] = Array.from(dailyMap.entries())
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([date, stat]) => ({
        date,
        meeting_count: stat.meeting_count,
        total_minutes: stat.total_minutes,
      }));

    const totalMeetings = perMeeting.length;
    const totalCallMinutes = totalDurationSec / 60;
    const projectRollups: ProjectTelemetryRollup[] = Array.from(projectMap.entries())
      .map(([project_name, stat]) => ({
        project_name,
        meeting_count: stat.meeting_count,
        total_minutes: Number(stat.total_minutes.toFixed(1)),
        action_items_total: stat.action_items_total,
        action_items_completed: stat.action_items_completed,
        action_completion_rate:
          stat.action_items_total > 0
            ? stat.action_items_completed / stat.action_items_total
            : 0,
      }))
      .sort(
        (a, b) =>
          b.total_minutes - a.total_minutes || a.project_name.localeCompare(b.project_name)
      );

    return {
      total_meetings: totalMeetings,
      total_call_minutes: totalCallMinutes,
      avg_duration_minutes: timedCallCount > 0 ? totalCallMinutes / timedCallCount : 0,
      avg_talk_to_listen_ratio:
        weightedTotalTalkMs > 0 ? weightedMeTalkMs / weightedTotalTalkMs : 0,
      action_completion_rate: totalActions > 0 ? totalActionsDone / totalActions : 0,
      avg_speed_to_follow_up_seconds:
        followUpCount > 0 ? followUpSum / followUpCount : null,
      total_dispatches_sent: totalDispatchesSent,
      meetings_by_day: meetingsByDay,
      tracker_hits: trackerHits,
      per_meeting: perMeeting,
      project_rollups: projectRollups,
    };
  };

  const DEFAULT_ADMIN_TRACKERS = [
    "pricing",
    "competitor",
    "timeline",
    "budget",
    "delivery",
  ];

  const capitalizeWord = (word: string): string =>
    word ? `${word.charAt(0).toUpperCase()}${word.slice(1)}` : "";

  const deriveOrgFromDomain = (domain: string): string => {
    const base = domain.split(".")[0] || domain;
    const words = base
      .split(/[-_]/)
      .filter(Boolean)
      .map(capitalizeWord);
    return words.length > 0 ? words.join(" ") : "Enterprise Workspace";
  };

  const deriveNameFromEmail = (email: string): string => {
    const local = email.split("@")[0] || "User";
    const words = local
      .split(/[._-]/)
      .filter(Boolean)
      .map(capitalizeWord);
    return words.length > 0 ? words.join(" ") : "Helpy User";
  };

  const deriveOrgFromEmail = (email: string): string => {
    const domain = email.split("@")[1] || "workspace";
    if (["gmail.com", "outlook.com", "icloud.com", "proton.me", "helpy.ai"].includes(domain)) {
      return "Personal Workspace";
    }
    return deriveOrgFromDomain(domain);
  };

  return {
    async getAppSnapshot(): Promise<AppSnapshot> {
      const targetId = activeRecordingId ?? meetings[0]?.id ?? null;
      return {
        meetings: meetings.map((m) => ({ ...m })),
        active_meeting: targetId ? getDetail(targetId) : null,
        connectors: connectors.map((c) => ({ ...c })),
        settings: { ...settings },
        audio_levels: activeRecordingId
          ? { mic_rms: 0.14, system_rms: 0.09 }
          : { mic_rms: 0, system_rms: 0 },
        is_recording: activeRecordingId !== null,
        auth_session: authSession ? { ...authSession } : null,
      };
    },

    async getAuthSession(): Promise<AuthSession | null> {
      return authSession ? { ...authSession } : null;
    },

    async signIn(request: SignInRequest): Promise<AuthSession> {
      const mode = request.mode.trim().toLowerCase();
      const displayOverride = request.display_name?.trim() || null;
      let userId = "";
      let email = "";
      let displayName = "";
      let organization = "";
      let plan: AccountPlan = "pro";
      let role: AccountRole = "member";
      let authMethod = mode;
      let subscriptionStatus: SubscriptionStatus = "active";
      let trialDaysRemaining: number | null = null;
      let seatsLicensed = 1;

      if (mode === "trial_pro") {
        const cleanEmail = request.email?.trim().toLowerCase();
        email = cleanEmail && cleanEmail.includes("@") ? cleanEmail : "trial@helpy.ai";
        userId = `usr-trial-${Date.now()}`;
        displayName =
          displayOverride ??
          (email === "trial@helpy.ai" ? "Alex Rivera" : deriveNameFromEmail(email));
        organization =
          email === "trial@helpy.ai" ? "Helpy Pro Trial" : deriveOrgFromEmail(email);
        plan = "pro";
        role = "member";
        subscriptionStatus = "trialing";
        trialDaysRemaining = 14;
        seatsLicensed = 1;
      } else if (mode === "demo_pro") {
        userId = "usr-demo-pro";
        email = "pro@helpy.ai";
        displayName = displayOverride ?? "Alex Rivera";
        organization = "Helpy Pro Workspace";
        plan = "pro";
        role = "member";
        subscriptionStatus = "trialing";
        trialDaysRemaining = 14;
        seatsLicensed = 1;
      } else if (mode === "demo_admin") {
        userId = "usr-demo-admin";
        email = "admin@acme-corp.io";
        displayName = displayOverride ?? "Morgan Vance";
        organization = "Acme Corp";
        plan = "enterprise";
        role = "admin";
        subscriptionStatus = "active";
        trialDaysRemaining = null;
        seatsLicensed = 25;
      } else if (mode === "guest") {
        userId = "usr-local-guest";
        email = "local@device";
        displayName = displayOverride ?? "Local Guest";
        organization = "Local Workspace";
        plan = "starter";
        role = "member";
        subscriptionStatus = "active";
        trialDaysRemaining = null;
        seatsLicensed = 1;
      } else if (mode === "email") {
        const cleanInput = request.email?.trim().toLowerCase() ?? "";
        if (!cleanInput || /\s/.test(cleanInput)) {
          throw new Error("Please enter a valid email address or username.");
        }
        if (cleanInput !== "admin" && !cleanInput.includes("@")) {
          throw new Error("Please enter a valid email address or username.");
        }
        if (!request.password?.trim()) {
          throw new Error("Password cannot be empty.");
        }
        if (cleanInput === "admin") {
          userId = "usr-admin";
          email = "admin@helpy.local";
          displayName = displayOverride ?? "Admin";
          organization = "Helpy Workspace";
          plan = "enterprise";
          role = "admin";
          subscriptionStatus = "active";
          trialDaysRemaining = null;
          seatsLicensed = 25;
        } else {
          userId = `usr-${Date.now()}`;
          email = cleanInput;
          displayName = displayOverride ?? deriveNameFromEmail(cleanInput);
          organization = deriveOrgFromEmail(cleanInput);
          plan = "pro";
          role = "member";
          subscriptionStatus = "trialing";
          trialDaysRemaining = 14;
          seatsLicensed = 1;
        }
      } else if (mode === "sso") {
        const cleanDomain = request.sso_domain?.trim().toLowerCase() ?? "";
        if (!cleanDomain || !cleanDomain.includes(".") || /\s/.test(cleanDomain)) {
          throw new Error("SSO domain must be a valid organization domain (e.g. acme-corp.io).");
        }
        const rawEmail = request.email?.trim().toLowerCase();
        email = rawEmail && rawEmail.includes("@") ? rawEmail : `member@${cleanDomain}`;
        organization = deriveOrgFromDomain(cleanDomain);
        displayName = displayOverride ?? `${organization} SSO User`;
        userId = `usr-${Date.now()}`;
        plan = "enterprise";
        role = email.startsWith("admin@") ? "admin" : "manager";
        subscriptionStatus = "active";
        trialDaysRemaining = null;
        seatsLicensed = 25;
      } else if (mode === "license") {
        const rawKey = request.license_key?.trim() ?? "";
        const upperKey = rawKey.toUpperCase();
        if (upperKey.startsWith("HLP-ENT-") && rawKey.slice(8).length >= 4) {
          plan = "enterprise";
          role = "admin";
          seatsLicensed = 25;
        } else if (
          (upperKey.startsWith("HLP-TEAM-") || upperKey.startsWith("HLP-V1-TEAM-")) &&
          rawKey.length >= 12
        ) {
          plan = "team";
          role = "manager";
          seatsLicensed = 5;
        } else if (
          ((upperKey.startsWith("HLP-V1-") ||
            upperKey.startsWith("HLP-PRO-") ||
            upperKey.startsWith("LS-") ||
            upperKey.startsWith("POLAR-")) &&
            rawKey.length >= 10) ||
          (upperKey.startsWith("HLP-") && rawKey.length >= 10)
        ) {
          plan = "pro";
          role = "member";
          seatsLicensed = 1;
        } else {
          throw new Error(
            "Invalid license key. Enter your Helpy v1 license key (e.g. HLP-V1-...)."
          );
        }
        secrets.set("helpy_license_key", rawKey);
        const rawEmail = request.email?.trim().toLowerCase();
        email = rawEmail && rawEmail.includes("@") ? rawEmail : "licensed@helpy.ai";
        organization = deriveOrgFromEmail(email);
        displayName = displayOverride ?? deriveNameFromEmail(email);
        userId = `usr-${Date.now()}`;
        subscriptionStatus = "active";
        trialDaysRemaining = null;
      } else {
        throw new Error(`Unsupported sign-in mode: ${request.mode}`);
      }

      secrets.set("helpy_auth_session_token", `helpy_sess_${Date.now()}`);
      authMethod = mode;
      authSession = {
        user_id: userId,
        email,
        display_name: displayName,
        organization,
        plan,
        role,
        auth_method: authMethod,
        signed_in_at: Math.floor(Date.now() / 1000),
        session_secret_key: "helpy_auth_session_token",
        subscription_status: subscriptionStatus,
        trial_days_remaining: trialDaysRemaining,
        seats_licensed: seatsLicensed,
      };
      return { ...authSession };
    },

    async refreshAuthSession(): Promise<AuthSession | null> {
      return authSession ? { ...authSession } : null;
    },

    async signOut(): Promise<void> {
      authSession = null;
      secrets.delete("helpy_auth_token");
      secrets.delete("helpy_auth_session_token");
      secrets.delete("helpy_license_key");
    },

    async runSimulatedMeeting(
      scenario: SimulationScenario = "enterprise_sales",
      instant = false
    ): Promise<MeetingDetail> {
      if (activeRecordingId) {
        throw new Error(`Meeting ${activeRecordingId} is already recording.`);
      }
      const script = SIMULATED_SCENARIOS[scenario] ?? SIMULATED_SCENARIOS.enterprise_sales;

      if (connectors.length === 0) {
        connectors.push({
          id: "conn-demo-markdown",
          connector_type: "markdown",
          name: "Local Demo Markdown Vault",
          config_json: JSON.stringify({ output_dir: "~/Documents/HelpyExports" }),
          enabled: true,
          auto_dispatch: false,
        });
      }

      const endTs = Math.floor(Date.now() / 1000);
      const startTs = endTs - script.durationSeconds;
      const meetingId = `mtg-sim-${Date.now()}-${Math.floor(Math.random() * 1000)}`;

      if (instant) {
        const meeting: Meeting = {
          id: meetingId,
          title: script.title,
          status: "READY_FOR_REVIEW",
          last_valid_status: null,
          last_error: null,
          started_at: startTs,
          ended_at: endTs,
          manual_notes: "",
          insights_json: JSON.stringify(script.insights),
          created_at: startTs,
        };
        meetings.unshift(meeting);
        const segs: TranscriptSegment[] = script.turns.map((turn) => ({
          id: ++nextSegmentId,
          meeting_id: meetingId,
          speaker: turn.speaker,
          start_ms: turn.start_ms,
          end_ms: turn.end_ms,
          text: turn.text,
        }));
        segmentsByMeeting.set(meetingId, segs);
        dispatchLogsByMeeting.set(meetingId, []);
        actionChecksByMeeting.set(
          meetingId,
          script.insights.action_items.map(() => false)
        );
        stateListeners.forEach((cb) => cb({ ...meeting }));
        return getDetail(meetingId);
      }

      const meeting: Meeting = {
        id: meetingId,
        title: script.title,
        status: "RECORDING",
        last_valid_status: null,
        last_error: null,
        started_at: endTs,
        ended_at: null,
        manual_notes: "",
        insights_json: null,
        created_at: endTs,
      };
      meetings.unshift(meeting);
      segmentsByMeeting.set(meetingId, []);
      dispatchLogsByMeeting.set(meetingId, []);
      actionChecksByMeeting.set(meetingId, []);
      stateListeners.forEach((cb) => cb({ ...meeting }));

      // Accelerated non-blocking live replay (~120ms total) for responsive interactive/test behavior
      void (async () => {
        const segs = segmentsByMeeting.get(meetingId) ?? [];
        for (const turn of script.turns) {
          levelListeners.forEach((cb) =>
            cb(
              turn.speaker === "me"
                ? { mic_rms: 0.34, system_rms: 0.03 }
                : { mic_rms: 0.03, system_rms: 0.31 }
            )
          );
          await new Promise((r) => window.setTimeout(r, 8));
          const seg: TranscriptSegment = {
            id: ++nextSegmentId,
            meeting_id: meetingId,
            speaker: turn.speaker,
            start_ms: turn.start_ms,
            end_ms: turn.end_ms,
            text: turn.text,
          };
          segs.push(seg);
          segmentsByMeeting.set(meetingId, segs);
          segmentListeners.forEach((cb) => cb(seg));
        }
        levelListeners.forEach((cb) => cb({ mic_rms: 0, system_rms: 0 }));

        meeting.started_at = startTs;
        meeting.ended_at = endTs;
        meeting.status = "FINALIZING_TRANSCRIPT";
        stateListeners.forEach((cb) => cb({ ...meeting }));

        meeting.status = "GENERATING_INSIGHTS";
        stateListeners.forEach((cb) => cb({ ...meeting }));

        const latestNotes = meeting.manual_notes.trim();
        const finalInsights: MeetingInsights = latestNotes
          ? {
              ...script.insights,
              executive_summary: `Host priority notes: ${latestNotes} — ${script.insights.executive_summary}`,
            }
          : script.insights;

        meeting.insights_json = JSON.stringify(finalInsights);
        meeting.status = "READY_FOR_REVIEW";
        actionChecksByMeeting.set(
          meetingId,
          finalInsights.action_items.map(() => false)
        );
        stateListeners.forEach((cb) => cb({ ...meeting }));
      })();

      return getDetail(meetingId);
    },

    async getTeamAdminOverview(trackerKeywords?: string[]): Promise<TeamAdminOverview> {
      const keywords =
        trackerKeywords && trackerKeywords.length > 0
          ? trackerKeywords
          : DEFAULT_ADMIN_TRACKERS;
      const userAnalytics = computeAnalytics(keywords);
      const userTrackers: TrackerKeywordCount[] = userAnalytics.tracker_hits.map((h) => ({
        keyword: h.keyword,
        match_count: h.match_count,
      }));

      const seat1: TeamMemberTelemetry = {
        seat_id: "seat-1",
        role_label: authSession ? `${authSession.display_name} (You)` : "Workspace Owner (You)",
        is_current_user: true,
        total_meetings: userAnalytics.total_meetings,
        total_call_minutes: userAnalytics.total_call_minutes,
        avg_talk_to_listen_ratio: userAnalytics.avg_talk_to_listen_ratio,
        action_completion_rate: userAnalytics.action_completion_rate,
        avg_speed_to_follow_up_seconds: userAnalytics.avg_speed_to_follow_up_seconds,
        total_dispatches_sent: userAnalytics.total_dispatches_sent,
        tracker_keyword_counts: userTrackers,
      };

      const members = [seat1];
      const activeMembers = members.filter((m) => m.total_meetings > 0);
      const followUps = members
        .map((m) => m.avg_speed_to_follow_up_seconds)
        .filter((v): v is number => v != null);

      const teamTrackerHits: TrackerKeywordCount[] = keywords
        .map((kw) => kw.trim())
        .filter(Boolean)
        .map((kw) => ({
          keyword: kw,
          match_count: members
            .flatMap((m) => m.tracker_keyword_counts)
            .filter((h) => h.keyword.toLowerCase() === kw.toLowerCase())
            .reduce((sum, h) => sum + h.match_count, 0),
        }));

      return {
        organization: authSession?.organization ?? "Personal Workspace",
        plan: authSession?.plan ?? "pro",
        privacy_tier: "Private by design · Only team totals are shared (never audio or notes)",
        team_total_meetings: members.reduce((sum, m) => sum + m.total_meetings, 0),
        team_total_call_minutes: members.reduce((sum, m) => sum + m.total_call_minutes, 0),
        team_avg_talk_to_listen_ratio:
          activeMembers.length > 0
            ? activeMembers.reduce((sum, m) => sum + m.avg_talk_to_listen_ratio, 0) /
              activeMembers.length
            : 0,
        team_action_completion_rate:
          activeMembers.length > 0
            ? activeMembers.reduce((sum, m) => sum + m.action_completion_rate, 0) /
              activeMembers.length
            : 0,
        team_avg_speed_to_follow_up_seconds:
          followUps.length > 0
            ? followUps.reduce((sum, v) => sum + v, 0) / followUps.length
            : null,
        team_tracker_hits: teamTrackerHits,
        members,
      };
    },

    async startMeeting(title?: string | null): Promise<MeetingDetail> {
      const ts = Math.floor(Date.now() / 1000);
      const id = `mtg-${ts}`;
      const meeting: Meeting = {
        id,
        title: title?.trim() || null,
        status: "RECORDING",
        last_valid_status: null,
        last_error: null,
        started_at: ts,
        ended_at: null,
        manual_notes: "",
        insights_json: null,
        created_at: ts,
      };
      meetings.unshift(meeting);
      segmentsByMeeting.set(id, []);
      dispatchLogsByMeeting.set(id, []);
      actionChecksByMeeting.set(id, []);
      activeRecordingId = id;
      stateListeners.forEach((cb) => cb({ ...meeting }));
      return getDetail(id);
    },

    async stopMeeting(meetingId?: string | null): Promise<MeetingDetail> {
      const targetId = meetingId ?? activeRecordingId;
      if (!targetId) {
        throw new Error("No active recording session");
      }
      const meeting = meetings.find((m) => m.id === targetId);
      if (!meeting) {
        throw new Error(`Meeting ${targetId} not found`);
      }
      activeRecordingId = null;
      meeting.ended_at = Math.floor(Date.now() / 1000);
      meeting.status = "FINALIZING_TRANSCRIPT";
      stateListeners.forEach((cb) => cb({ ...meeting }));

      const segs = segmentsByMeeting.get(targetId) ?? [];
      if (segs.length === 0) {
        const seg: TranscriptSegment = {
          id: ++nextSegmentId,
          meeting_id: targetId,
          speaker: "me",
          start_ms: 0,
          end_ms: 15200,
          text: "Prepared session notes and follow-up actions.",
        };
        segs.push(seg);
        segmentsByMeeting.set(targetId, segs);
        segmentListeners.forEach((cb) => cb(seg));
      }

      meeting.status = "READY_FOR_REVIEW";
      const summary = meeting.manual_notes.trim()
        ? meeting.manual_notes.trim()
        : sampleInsights.executive_summary;
      const generated: MeetingInsights = {
        ...sampleInsights,
        title: meeting.title?.trim() || "Recorded Local Meeting",
        executive_summary: summary,
      };
      meeting.title = meeting.title?.trim() || generated.title;
      meeting.insights_json = JSON.stringify(generated);
      actionChecksByMeeting.set(
        targetId,
        generated.action_items.map(() => false)
      );
      stateListeners.forEach((cb) => cb({ ...meeting }));
      return getDetail(targetId);
    },

    async retryMeeting(meetingId: string): Promise<MeetingDetail> {
      const meeting = meetings.find((m) => m.id === meetingId);
      if (!meeting) {
        throw new Error(`Meeting ${meetingId} not found`);
      }
      meeting.status = "READY_FOR_REVIEW";
      meeting.last_valid_status = null;
      meeting.last_error = null;
      if (!meeting.insights_json) {
        meeting.insights_json = JSON.stringify(sampleInsights);
      }
      stateListeners.forEach((cb) => cb({ ...meeting }));
      return getDetail(meetingId);
    },

    async updateManualNotes(meetingId: string, manualNotes: string): Promise<Meeting> {
      const meeting = meetings.find((m) => m.id === meetingId);
      if (!meeting) {
        throw new Error(`Meeting ${meetingId} not found`);
      }
      meeting.manual_notes = manualNotes;
      return { ...meeting };
    },

    async updateMeetingTitle(meetingId: string, title: string): Promise<Meeting> {
      const meeting = meetings.find((m) => m.id === meetingId);
      if (!meeting) {
        throw new Error(`Meeting ${meetingId} not found`);
      }
      const trimmed = title.trim();
      meeting.title = trimmed.length > 0 ? trimmed : null;
      stateListeners.forEach((cb) => cb({ ...meeting }));
      return { ...meeting };
    },

    async deleteMeeting(meetingId: string): Promise<void> {
      if (activeRecordingId === meetingId) {
        throw new Error("Cannot delete a meeting while it is actively recording.");
      }
      const idx = meetings.findIndex((m) => m.id === meetingId);
      if (idx < 0) {
        throw new Error(`Meeting ${meetingId} not found`);
      }
      meetings.splice(idx, 1);
      segmentsByMeeting.delete(meetingId);
      dispatchLogsByMeeting.delete(meetingId);
      actionChecksByMeeting.delete(meetingId);
      meetingProjects.delete(meetingId);
    },

    async deleteTranscriptSegment(
      meetingId: string,
      segmentId: number
    ): Promise<MeetingDetail> {
      const m = meetings.find((item) => item.id === meetingId);
      if (!m) {
        throw new Error(`Meeting ${meetingId} not found`);
      }
      const segs = segmentsByMeeting.get(meetingId) ?? [];
      segmentsByMeeting.set(
        meetingId,
        segs.filter((s) => s.id !== segmentId)
      );
      return getDetail(meetingId);
    },

    async clearTranscript(meetingId: string): Promise<MeetingDetail> {
      const m = meetings.find((item) => item.id === meetingId);
      if (!m) {
        throw new Error(`Meeting ${meetingId} not found`);
      }
      segmentsByMeeting.set(meetingId, []);
      return getDetail(meetingId);
    },

    async clearMeetingInsights(meetingId: string): Promise<MeetingDetail> {
      const m = meetings.find((item) => item.id === meetingId);
      if (!m) {
        throw new Error(`Meeting ${meetingId} not found`);
      }
      m.insights_json = null;
      m.status = "IDLE";
      m.last_error = null;
      stateListeners.forEach((cb) => cb({ ...m }));
      return getDetail(meetingId);
    },

    async syncMacOsContacts(): Promise<ResolvedContact[]> {
      upsertContact("Noelia Garcia", "noelia@empresa.com", "Empresa", "macos_contacts");
      return savedContacts.map((c) => ({ ...c }));
    },

    async getMacOsPermissionsStatus(): Promise<MacOsPermissionsStatus> {
      return {
        microphone: "granted",
        screen_recording: "granted",
        speech_recognition: "granted",
        calendar: "granted",
        contacts: savedContacts.some((c) => c.source === "macos_contacts")
          ? "granted"
          : "not_determined",
      };
    },

    async requestMacOsPermission(
      _kind: keyof MacOsPermissionsStatus
    ): Promise<MacOsPermissionsStatus> {
      if (_kind === "contacts") {
        upsertContact("Noelia Garcia", "noelia@empresa.com", "Empresa", "macos_contacts");
      }
      return {
        microphone: "granted",
        screen_recording: "granted",
        speech_recognition: "granted",
        calendar: "granted",
        contacts: savedContacts.some((c) => c.source === "macos_contacts")
          ? "granted"
          : "not_determined",
      };
    },

    async updateInsights(
      meetingId: string,
      insights: MeetingInsights,
      actionChecks?: boolean[]
    ): Promise<MeetingDetail> {
      const meeting = meetings.find((m) => m.id === meetingId);
      if (!meeting) {
        throw new Error(`Meeting ${meetingId} not found`);
      }
      meeting.title = insights.title;
      meeting.insights_json = JSON.stringify(insights);
      if (actionChecks) {
        actionChecksByMeeting.set(meetingId, [...actionChecks]);
      }
      return getDetail(meetingId);
    },

    async listMeetings(): Promise<Meeting[]> {
      return meetings.map((m) => ({ ...m }));
    },

    async searchMeetings(query: string): Promise<MeetingSearchResult[]> {
      const q = query.trim().toLowerCase();
      if (!q) {
        return [];
      }
      return meetings
        .filter((m) => {
          const segText = (segmentsByMeeting.get(m.id) ?? [])
            .map((s) => s.text)
            .join(" ");
          const haystack = `${m.title ?? ""} ${m.manual_notes} ${m.insights_json ?? ""} ${segText}`.toLowerCase();
          return haystack.includes(q);
        })
        .map((m, idx) => ({
          meeting: { ...m },
          snippet: m.manual_notes || m.title || "Matched meeting",
          rank: -(1 / (idx + 1)),
        }));
    },

    async getMeetingDetail(meetingId: string): Promise<MeetingDetail> {
      return getDetail(meetingId);
    },

    async saveConnector(connector: Connector): Promise<Connector> {
      const idx = connectors.findIndex((c) => c.id === connector.id);
      if (idx >= 0) {
        connectors[idx] = { ...connector };
      } else {
        connectors.push({ ...connector });
      }
      return { ...connector };
    },

    async deleteConnector(connectorId: string): Promise<void> {
      const idx = connectors.findIndex((c) => c.id === connectorId);
      if (idx >= 0) {
        connectors.splice(idx, 1);
      }
    },

    async testConnector(connectorId: string, meetingId?: string | null): Promise<DispatchReceipt> {
      const detail = meetingId ? getDetail(meetingId) : getDetail(meetings[0].id);
      return {
        connector_id: connectorId,
        external_id: null,
        summary: `Dry run succeeded for ${connectorId}`,
        dry_run: true,
        preview_body: renderMarkdownPreview(detail),
        artifacts: [],
      };
    },

    async dispatchMeeting(params): Promise<DispatchReceipt> {
      const detail = getDetail(params.meetingId);
      const preview = params.renderedOverride ?? renderMarkdownPreview(detail);
      if (params.dryRun) {
        return {
          connector_id: params.connectorId,
          external_id: null,
          summary: `Dry run preview generated for ${params.connectorId}`,
          dry_run: true,
          preview_body: preview,
          artifacts: [],
        };
      }
      const logs = dispatchLogsByMeeting.get(params.meetingId) ?? [];
      const newLog = {
        id: `log-${Date.now()}`,
        meeting_id: params.meetingId,
        connector_id: params.connectorId,
        idempotency_key: `${params.meetingId}:${params.connectorId}:${preview.length}`,
        status: "SENT" as const,
        error_message: null,
        sent_at: Math.floor(Date.now() / 1000),
      };
      logs.push(newLog);
      dispatchLogsByMeeting.set(params.meetingId, logs);

      const meeting = meetings.find((m) => m.id === params.meetingId);
      if (meeting) {
        meeting.status = "COMPLETED";
        stateListeners.forEach((cb) => cb({ ...meeting }));
      }

      const receipt: DispatchReceipt = {
        connector_id: params.connectorId,
        external_id: newLog.id,
        summary: `Dispatched to ${params.connectorId}`,
        dry_run: false,
        preview_body: preview,
        artifacts: [],
      };
      dispatchListeners.forEach((cb) =>
        cb({
          meeting_id: params.meetingId,
          dispatch_logs: [...logs],
          receipt,
        })
      );
      return receipt;
    },

    async getSettings(): Promise<AppSettings> {
      return { ...settings };
    },

    async saveSettings(next: AppSettings): Promise<AppSettings> {
      settings = { ...next };
      return { ...settings };
    },

    async saveSecret(key: string, value: string): Promise<void> {
      secrets.set(key, value);
    },

    async testAudioCapture(): Promise<AudioDiagnosticReport> {
      return {
        mic_available: true,
        mic_device_name: "Browser Bridge Virtual Mic",
        system_audio_supported: true,
        fixture_available: true,
        levels: { mic_rms: 0.12, system_rms: 0.08 },
        message: "Audio pipeline simulation ready.",
      };
    },

    async getModelPresets(): Promise<ModelPreset[]> {
      return DEFAULT_MODEL_PRESETS.map((p) => ({ ...p }));
    },

    async testLlmConnection(): Promise<string> {
      return `Connected to ${settings.llm_model} (${settings.llm_backend}) at ${settings.llm_base_url}`;
    },

    async getUpcomingCalendarEvents(): Promise<CalendarQueryResponse> {
      if (!settings.calendar_sync_enabled) {
        return { status: "disabled", events: [] };
      }
      return {
        status: "ok",
        events: upcomingEvents.map((e) => ({ ...e })),
      };
    },

    async getPreMeetingBrief(event: CalendarEvent): Promise<PreMeetingBrief> {
      const tokens = event.title
        .split(/\W+/)
        .map((t) => t.trim())
        .filter((t) => t.length >= 2);
      const matched = new Map<string, MeetingSearchResult>();
      for (const token of tokens) {
        const hits = await this.searchMeetings(token);
        for (const hit of hits) {
          if (!matched.has(hit.meeting.id)) {
            matched.set(hit.meeting.id, hit);
          }
        }
      }
      const relatedMeetings = Array.from(matched.values()).slice(0, 5);
      let lastSummary: string | null = null;
      const openActionItems: string[] = [];

      for (const hit of relatedMeetings) {
        if (!hit.meeting.insights_json) {
          continue;
        }
        try {
          const parsed = JSON.parse(hit.meeting.insights_json) as MeetingInsights;
          if (!lastSummary && parsed.executive_summary) {
            lastSummary = parsed.executive_summary;
          }
          const checks = actionChecksByMeeting.get(hit.meeting.id) ?? [];
          parsed.action_items.forEach((item, idx) => {
            if (!checks[idx] && !openActionItems.includes(item.task)) {
              openActionItems.push(item.task);
            }
          });
        } catch {
          // ignore malformed insights JSON in mock
        }
      }

      return {
        event: { ...event },
        related_meetings: relatedMeetings,
        open_action_items: openActionItems,
        last_summary: lastSummary,
      };
    },

    async checkActiveCall(): Promise<DetectedCallEvent | null> {
      if (activeRecordingId || !settings.call_detector_enabled) {
        return null;
      }
      const now = Math.floor(Date.now() / 1000);
      const suppressedUntil = dismissedApps.get("Zoom") ?? 0;
      if (now < suppressedUntil) {
        return null;
      }
      return null;
    },

    async dismissDetectedCall(appName: string): Promise<void> {
      dismissedApps.set(appName, Math.floor(Date.now() / 1000) + 300);
    },

    async getWorkspaceAnalytics(trackerKeywords?: string[]): Promise<WorkspaceAnalytics> {
      return computeAnalytics(trackerKeywords ?? []);
    },

    async exportTelemetrySummary(trackerKeywords?: string[]): Promise<string> {
      const analytics = computeAnalytics(trackerKeywords ?? []);
      const totalActionItems = analytics.per_meeting.reduce(
        (sum, m) => sum + m.action_items_total,
        0
      );
      const totalActionItemsCompleted = analytics.per_meeting.reduce(
        (sum, m) => sum + m.action_items_completed,
        0
      );
      const totalRiskAlerts = analytics.per_meeting.reduce(
        (sum, m) => sum + m.risk_alert_count,
        0
      );

      return JSON.stringify(
        {
          schema_version: "helpy.edge_telemetry.v1",
          total_meetings: analytics.total_meetings,
          total_call_minutes: analytics.total_call_minutes,
          avg_duration_minutes: analytics.avg_duration_minutes,
          avg_talk_to_listen_ratio: analytics.avg_talk_to_listen_ratio,
          action_completion_rate: analytics.action_completion_rate,
          avg_speed_to_follow_up_seconds: analytics.avg_speed_to_follow_up_seconds,
          total_dispatches_sent: analytics.total_dispatches_sent,
          total_action_items: totalActionItems,
          total_action_items_completed: totalActionItemsCompleted,
          total_risk_alerts: totalRiskAlerts,
          meetings_by_day: analytics.meetings_by_day,
          tracker_keyword_counts: analytics.tracker_hits.map((h) => ({
            keyword: h.keyword,
            match_count: h.match_count,
          })),
        },
        null,
        2
      );
    },

    async getLocalRuntimeStatus(): Promise<LocalRuntimeStatus> {
      return buildLocalRuntimeStatus();
    },

    async provisionLocalRuntime(packId?: string | null): Promise<LocalRuntimeStatus> {
      const normalizedPack = packId?.trim() || settings.local_runtime_pack || "auto";
      const emitProgress = (evt: RuntimeProgressEvent) => {
        runtimeProgressListeners.forEach((cb) => cb(evt));
      };
      emitProgress({
        stage: "downloading_gguf_model",
        percent: 45,
        downloaded_mb: 870,
        total_mb: 1930,
        detail: "Downloading local GGUF LLM (870 / 1930 MB)",
      });
      settings = {
        ...settings,
        local_runtime_pack: normalizedPack,
        execution_mode: "local",
        llm_backend: "llama_server",
        llm_base_url: "http://127.0.0.1:11435/v1",
      };
      bundleReady = true;
      emitProgress({
        stage: "ready",
        percent: 100,
        downloaded_mb: 1930,
        total_mb: 1930,
        detail: "Private AI ready on your Mac.",
      });
      return buildLocalRuntimeStatus(normalizedPack);
    },

    async uninstallLocalAiRuntime(): Promise<UninstallRuntimeReceipt> {
      const current = buildLocalRuntimeStatus();
      const freedMb = bundleReady ? current.llm_model_size_mb ?? 1930 : 0;
      const removedFiles = bundleReady ? 3 : 0;
      bundleReady = false;
      return {
        freed_mb: freedMb,
        removed_files: removedFiles,
        runtime_status: buildLocalRuntimeStatus(),
      };
    },

    async syncTelemetryToWebapp(trackerKeywords?: string[]): Promise<SyncReceipt> {
      const overview = await this.getTeamAdminOverview(trackerKeywords);
      const base = settings.sync_api_url?.trim().replace(/\/+$/, "") || "";
      const synced = Boolean(base);
      return {
        synced,
        endpoint: synced ? `${base}/api/v1/telemetry/sync` : "",
        org_name: overview.organization,
        synced_at: Math.floor(Date.now() / 1000),
        total_team_meetings: overview.team_total_meetings,
        message: synced
          ? "Tier 1 privacy-safe telemetry synced to workspace dashboard."
          : "Sync API URL is not configured; telemetry metrics remain saved locally.",
      };
    },

    async publishShareableSummary(meetingId: string): Promise<ShareLinkReceipt> {
      const detail = getDetail(meetingId);
      const insights = detail.meeting.insights_json
        ? (JSON.parse(detail.meeting.insights_json) as MeetingInsights)
        : null;
      const title =
        insights?.title?.trim() || detail.meeting.title?.trim() || "Untitled Meeting";
      const suffix = meetingId.replace(/[^a-zA-Z0-9]/g, "").slice(-8) || "preview";
      const shareId = `shr-${suffix}`;
      const base = settings.sync_api_url?.trim().replace(/\/+$/, "") || "http://127.0.0.1:8787";
      return {
        share_id: shareId,
        share_url: `${base}/s/${shareId}`,
        title,
        created_at: Math.floor(Date.now() / 1000),
      };
    },

    async askHelpyCompanion(
      question: string,
      meetingId?: string | null
    ): Promise<CompanionReply> {
      const q = question.trim();
      const targetMeeting =
        (meetingId ? meetings.find((m) => m.id === meetingId) : undefined) ??
        meetings[0] ??
        null;
      const citedIds = targetMeeting ? [targetMeeting.id] : [];
      const openActions: string[] = [];

      for (const m of meetings.slice(0, 5)) {
        if (!m.insights_json) {
          continue;
        }
        try {
          const parsed = JSON.parse(m.insights_json) as MeetingInsights;
          const checks = actionChecksByMeeting.get(m.id) ?? [];
          parsed.action_items.forEach((item, idx) => {
            if (!checks[idx]) {
              openActions.push(`[${m.title ?? parsed.title}] ${item.task}`);
            }
          });
        } catch {
          // ignore malformed mock insights
        }
      }

      const qLower = q.toLowerCase();
      let answer: string;
      if (
        qLower.includes("action") ||
        qLower.includes("task") ||
        qLower.includes("pendiente") ||
        qLower.includes("tarea")
      ) {
        answer =
          openActions.length > 0
            ? `You have ${openActions.length} open action item(s):\n${openActions
                .slice(0, 5)
                .map((item) => `- ${item}`)
                .join("\n")}`
            : "All tracked action items are completed right now.";
      } else if (
        qLower.includes("local") ||
        qLower.includes("bundle") ||
        qLower.includes("record") ||
        qLower.includes("grabar")
      ) {
        const status = buildLocalRuntimeStatus();
        answer = `Local Readiness: pack '${status.selected_pack.name}' (${status.hardware.cpu_cores} cores, ${status.hardware.total_ram_gb} GB RAM, bundle_ready=${String(status.bundle_ready)}). Zero external setup needed.`;
      } else if (targetMeeting) {
        let summary = `Status: ${targetMeeting.status}`;
        if (targetMeeting.insights_json) {
          try {
            const parsed = JSON.parse(targetMeeting.insights_json) as MeetingInsights;
            summary = parsed.executive_summary;
          } catch {
            // keep status fallback
          }
        }
        answer = `${targetMeeting.title ?? "Untitled Meeting"} - ${summary}`;
      } else {
        answer =
          "Hi! I am Helpy Companion. Start a local recording or launch a 2-minute demo to generate structured insights you can ask me about anytime.";
      }

      const suggestedActions = targetMeeting?.insights_json
        ? [
            {
              id: "act-insights",
              label: "Open Post-Meeting Insights",
              action_type: "open_insights",
            },
            {
              id: "act-start",
              label: "Record New Meeting",
              action_type: "start_meeting",
            },
          ]
        : [
            {
              id: "act-demo",
              label: "Run 2-Min Demo Call",
              action_type: "run_demo",
            },
            {
              id: "act-bundle",
              label: "Prepare Local Bundle",
              action_type: "prepare_bundle",
            },
          ];

      return {
        answer,
        mood: "happy",
        source_mode: "local_knowledge",
        cited_meeting_ids: citedIds,
        suggested_actions: suggestedActions,
      };
    },

    async createSoloNote(title?: string | null): Promise<MeetingDetail> {
      const now = Math.floor(Date.now() / 1000);
      const cleanTitle =
        title?.trim() || (settings.ui_language === "es" ? "Nota personal" : "Solo Note");
      const noteId = `note-${now}-${Math.floor(Math.random() * 1000)}`;
      const noteMeeting: Meeting = {
        id: noteId,
        title: cleanTitle,
        status: "IDLE",
        last_valid_status: null,
        last_error: null,
        started_at: now,
        ended_at: null,
        manual_notes: "",
        insights_json: null,
        created_at: now,
      };
      meetings.unshift(noteMeeting);
      segmentsByMeeting.set(noteId, []);
      dispatchLogsByMeeting.set(noteId, []);
      stateListeners.forEach((cb) => cb(noteMeeting));
      return getDetail(noteId);
    },

    async startNoteDictation(
      meetingId: string,
      _useFixtureAudio?: boolean
    ): Promise<MeetingDetail> {
      const meeting = meetings.find((m) => m.id === meetingId);
      if (!meeting) {
        throw new Error(`Meeting ${meetingId} not found`);
      }
      if (activeRecordingId) {
        throw new Error(`Recording '${activeRecordingId}' is already active`);
      }
      meeting.status = "RECORDING";
      activeRecordingId = meetingId;
      stateListeners.forEach((cb) => cb({ ...meeting }));
      const segs = segmentsByMeeting.get(meetingId) ?? [];
      const spokenSeg: TranscriptSegment = {
        id: ++nextSegmentId,
        meeting_id: meetingId,
        speaker: "me",
        start_ms: segs.length * 4000,
        end_ms: segs.length * 4000 + 3500,
        text: "Dictated memo: send Slack and Teams rollout summary after reviewing Gmail draft.",
      };
      segs.push(spokenSeg);
      segmentsByMeeting.set(meetingId, segs);
      segmentListeners.forEach((cb) => cb(spokenSeg));
      return getDetail(meetingId);
    },

    async stopNoteDictation(meetingId?: string | null): Promise<MeetingDetail> {
      const targetId = meetingId ?? activeRecordingId;
      if (!targetId) {
        throw new Error("No active dictation session to stop");
      }
      const meeting = meetings.find((m) => m.id === targetId);
      if (!meeting) {
        throw new Error(`Meeting ${targetId} not found`);
      }
      activeRecordingId = null;
      const segs = segmentsByMeeting.get(targetId) ?? [];
      const spoken = segs.map((s) => s.text.trim()).filter(Boolean);
      const latest = spoken[spoken.length - 1];
      if (latest && !meeting.manual_notes.includes(latest)) {
        meeting.manual_notes = meeting.manual_notes.trim()
          ? `${meeting.manual_notes.trim()}\n${latest}`
          : latest;
      }
      meeting.status = meeting.insights_json ? "READY_FOR_REVIEW" : "IDLE";
      stateListeners.forEach((cb) => cb({ ...meeting }));
      return getDetail(targetId);
    },

    async generateNoteInsights(meetingId: string): Promise<MeetingDetail> {
      const meeting = meetings.find((m) => m.id === meetingId);
      if (!meeting) {
        throw new Error(`Meeting ${meetingId} not found`);
      }
      const segs = segmentsByMeeting.get(meetingId) ?? [];
      if (!meeting.manual_notes.trim() && segs.length === 0) {
        throw new Error(
          "Write some notes or record speech first before generating AI insights."
        );
      }
      const lines = meeting.manual_notes
        .split("\n")
        .map((l) => l.trim().replace(/^-\s*(\[[ xX]\]\s*)?/, "").trim())
        .filter((l) => l && !l.startsWith("#"));
      const decisions = lines.filter((l) => /decid|acord|decision/i.test(l));
      const actions: MeetingInsights["action_items"] = lines
        .filter((l) => /todo|action|tarea|enviar|preparar|revisar|agendar/i.test(l))
        .map((task) => ({
          task,
          owner: "me",
          due_hint: "This week",
          priority: "high",
        }));
      if (actions.length === 0) {
        actions.push({
          task: lines[0] ?? "Review captured note insights",
          owner: "me",
          due_hint: "Today",
          priority: "medium",
        });
      }
      const generated: MeetingInsights = {
        title:
          meeting.title &&
          !["Solo Note", "Nota personal", "Untitled Meeting"].includes(meeting.title)
            ? meeting.title
            : lines[0]?.slice(0, 60) || "Solo Note Summary",
        language: settings.ui_language === "es" ? "es" : "en",
        executive_summary:
          lines.length > 0
            ? `${lines.slice(0, 3).join(". ")}.`
            : segs.map((s) => s.text.trim()).filter(Boolean).slice(0, 3).join(". ") ||
              "Session notes saved and ready for review.",
        key_decisions: decisions.length > 0 ? decisions : lines.slice(0, 2),
        action_items: actions,
        follow_up_suggestions: [
          {
            type: "email_draft",
            title: "Shareable solo note brief",
            suggested_content: lines.join("\n") || "Ready for review.",
          },
        ],
        open_questions: lines.filter((l) => l.endsWith("?")),
        email_drafts: [],
        calendar_events: [],
        generation_source: "offline_structured",
      };
      meeting.status = "READY_FOR_REVIEW";
      meeting.ended_at = meeting.ended_at ?? Math.floor(Date.now() / 1000);
      meeting.insights_json = JSON.stringify(generated);
      stateListeners.forEach((cb) => cb({ ...meeting }));
      return getDetail(meetingId);
    },

    async factoryResetWorkspace(): Promise<AppSnapshot> {
      meetings.length = 0;
      segmentsByMeeting.clear();
      dispatchLogsByMeeting.clear();
      actionChecksByMeeting.clear();
      meetingProjects.clear();
      connectors.length = 0;
      secrets.clear();
      bundleReady = false;
      authSession = null;
      settings = {
        ...settings,
        onboarding_completed: false,
        tour_completed: false,
      };
      return {
        meetings: [],
        active_meeting: null,
        connectors: [],
        settings: { ...settings },
        audio_levels: { mic_rms: 0, system_rms: 0 },
        is_recording: false,
        auth_session: null,
      };
    },

    async getMeetingMemory(
      meetingId?: string | null,
      query?: string | null,
      limit?: number | null
    ): Promise<MemoryRecallResponse> {
      const target = meetingId ? meetings.find((m) => m.id === meetingId) ?? null : null;
      const targetSegs = meetingId ? segmentsByMeeting.get(meetingId) ?? [] : [];
      const derivedQuery = [
        query?.trim() ?? "",
        target?.title ?? "",
        target?.manual_notes ?? "",
        target?.insights_json ?? "",
        targetSegs.slice(0, 4).map((s) => s.text).join(" "),
      ]
        .join(" ")
        .trim();
      const queryTokens = Array.from(
        new Set(
          derivedQuery
            .toLowerCase()
            .split(/[^a-z0-9]+/)
            .filter((tok) => tok.length >= 3)
        )
      );

      const maxResults = Math.min(Math.max(limit ?? 4, 1), 10);
      const matches: MemoryMatch[] = [];
      const openCommitments: string[] = [];

      for (const candidate of meetings) {
        if (candidate.id === meetingId) {
          continue;
        }
        let parsed: MeetingInsights | null = null;
        if (candidate.insights_json) {
          try {
            parsed = JSON.parse(candidate.insights_json) as MeetingInsights;
          } catch {
            parsed = null;
          }
        }
        const checks = actionChecksByMeeting.get(candidate.id) ?? [];
        const openItems: string[] = [];
        if (parsed) {
          (parsed.action_items ?? []).forEach((item, idx) => {
            if (!checks[idx]) {
              openItems.push(item.task);
              openCommitments.push(`[${candidate.title ?? parsed.title}] ${item.task}`);
            }
          });
        }
        const docText = [
          candidate.title ?? "",
          candidate.manual_notes,
          parsed?.executive_summary ?? "",
          ...(parsed?.key_decisions ?? []),
          ...openItems,
        ]
          .join(" ")
          .toLowerCase();
        const matched = queryTokens.filter((tok) => docText.includes(tok));
        const similarity =
          queryTokens.length > 0
            ? Math.min(1, matched.length / Math.max(1, Math.min(queryTokens.length, 6)) + 0.15)
            : 0.45;
        if (queryTokens.length > 0 && matched.length > 0) {
          const matchTitle = candidate.title?.trim() || parsed?.title || "Untitled Meeting";
          const roundedScore = Number(similarity.toFixed(2));
          const matchedTerms = matched.slice(0, 6);
          const decisions = (parsed?.key_decisions ?? []).slice(0, 4);
          matches.push({
            meeting_id: candidate.id,
            title: matchTitle,
            project_name: meetingProjects.get(candidate.id) ?? "General",
            started_at: candidate.started_at,
            similarity_score: roundedScore,
            relevance_score: roundedScore,
            matched_terms: matchedTerms,
            matched_concepts: matchedTerms,
            excerpt:
              parsed?.executive_summary ||
              candidate.manual_notes.trim().slice(0, 140) ||
              "Local meeting record",
            key_decisions: decisions,
            past_decisions: decisions,
            open_action_items: openItems.slice(0, 4),
          });
        }
      }

      matches.sort((a, b) => b.similarity_score - a.similarity_score || b.started_at - a.started_at);
      return {
        query_used: derivedQuery.slice(0, 160),
        total_scanned: meetings.filter((m) => m.id !== meetingId).length,
        matches: matches.slice(0, maxResults),
        open_commitments: openCommitments.slice(0, 6),
      };
    },

    async executeActionCard(params): Promise<ActionCardExecutionReceipt> {
      const target = params.target.trim().toLowerCase();
      const targetTypes =
        target === "slack"
          ? ["slack_webhook", "slack"]
          : target === "teams"
            ? ["teams_webhook", "teams"]
            : target === "gmail" || target === "outlook"
              ? ["smtp", target]
              : [target];
      const matchingConnector = connectors.find(
        (c) => c.enabled && targetTypes.includes(c.connector_type.toLowerCase())
      );
      if (matchingConnector) {
        const logs = dispatchLogsByMeeting.get(params.meetingId) ?? [];
        const sentAt = Math.floor(Date.now() / 1000);
        const logEntry = {
          id: `log-card-${Date.now()}`,
          meeting_id: params.meetingId,
          connector_id: matchingConnector.id,
          status: "SENT" as const,
          idempotency_key: `card:${params.meetingId}:${target}:${sentAt}`,
          payload_preview: `${params.title}\n\n${params.body}`,
          external_id: `${target}-card-1`,
          error_message: null,
          attempt_count: 1,
          sent_at: sentAt,
          created_at: sentAt,
        };
        logs.push(logEntry);
        dispatchLogsByMeeting.set(params.meetingId, logs);
        return {
          target,
          mode: "connector",
          summary: `Executed '${params.title}' via connector '${matchingConnector.name}'.`,
          launch_url: null,
          external_id: logEntry.external_id,
        };
      }

      const encTitle = encodeURIComponent(params.title.trim());
      const encBody = encodeURIComponent(params.body.trim());
      const encWa = encodeURIComponent(`${params.title.trim()}\n${params.body.trim()}`);
      if (target === "gmail") {
        return {
          target,
          mode: "deeplink",
          summary: "Opened pre-filled Gmail compose draft.",
          launch_url: `https://mail.google.com/mail/?view=cm&fs=1&su=${encTitle}&body=${encBody}`,
          external_id: null,
        };
      }
      if (target === "outlook") {
        return {
          target,
          mode: "deeplink",
          summary: "Opened pre-filled Outlook Web compose draft.",
          launch_url: `https://outlook.office.com/mail/deeplink/compose?subject=${encTitle}&body=${encBody}`,
          external_id: null,
        };
      }
      if (target === "whatsapp") {
        return {
          target,
          mode: "deeplink",
          summary: "Opened WhatsApp pre-filled message draft.",
          launch_url: `https://wa.me/?text=${encWa}`,
          external_id: null,
        };
      }
      if (target === "linear") {
        return {
          target,
          mode: "deeplink",
          summary: "Opened Linear issue composer.",
          launch_url: `https://linear.new?title=${encTitle}&description=${encBody}`,
          external_id: null,
        };
      }
      if (target === "jira") {
        return {
          target,
          mode: "deeplink",
          summary: "Jira ticket prepared cleanly.",
          launch_url: "https://id.atlassian.com",
          external_id: null,
        };
      }
      return {
        target,
        mode: "clipboard",
        summary: `Prepared action '${params.title}' for ${target}.`,
        launch_url: null,
        external_id: null,
        clipboard_text: `${params.title}\n\n${params.body}`,
      };
    },

    async searchContacts(query: string): Promise<ResolvedContact[]> {
      const q = query.trim().toLowerCase();
      if (!q) {
        return savedContacts.slice(0, 8).map((c) => ({ ...c }));
      }
      const tokens = q.split(/\s+/).filter(Boolean);
      return savedContacts
        .filter((c) => {
          const haystack = `${c.display_name} ${c.email} ${c.organization ?? ""}`.toLowerCase();
          return tokens.some((tok) => haystack.includes(tok));
        })
        .slice(0, 8)
        .map((c) => ({ ...c }));
    },

    async saveContact(
      displayName: string,
      email: string,
      organization?: string | null
    ): Promise<ResolvedContact> {
      return upsertContact(displayName, email, organization, "helpy_directory");
    },

    async executeEmailAction(
      request: EmailActionRequest
    ): Promise<ActionCardExecutionReceipt> {
      const toEmail = request.to_email.trim();
      const toName = request.to_name.trim();
      if (toEmail) {
        upsertContact(toName || toEmail, toEmail, null, "helpy_directory");
      }

      const encTo = encodeURIComponent(toEmail);
      const encSub = encodeURIComponent(request.subject.trim());
      const encBody = encodeURIComponent(request.body.trim());
      const fullClipboard = `To: ${toName ? `${toName} <${toEmail}>` : toEmail}\nSubject: ${request.subject.trim()}\n\n${request.body.trim()}`;

      if (request.target === "copy") {
        return {
          target: "copy",
          mode: "clipboard",
          summary: `Copied email draft for ${toEmail || toName || "recipient"}.`,
          launch_url: null,
          external_id: null,
          clipboard_text: fullClipboard,
        };
      }

      if (request.target === "apple_mail") {
        return {
          target: "apple_mail",
          mode: "deeplink",
          summary: `Opened Apple Mail compose draft to ${toEmail || toName}.`,
          launch_url: `mailto:${encTo}?subject=${encSub}&body=${encBody}`,
          external_id: null,
          clipboard_text: null,
        };
      }

      if (request.target === "gmail") {
        return {
          target: "gmail",
          mode: "deeplink",
          summary: `Opened Gmail compose draft to ${toEmail || toName}.`,
          launch_url: `https://mail.google.com/mail/?view=cm&fs=1&to=${encTo}&su=${encSub}&body=${encBody}`,
          external_id: null,
          clipboard_text: null,
        };
      }

      if (request.target === "outlook") {
        return {
          target: "outlook",
          mode: "deeplink",
          summary: `Opened Outlook compose draft to ${toEmail || toName}.`,
          launch_url: `https://outlook.office.com/mail/deeplink/compose?to=${encTo}&subject=${encSub}&body=${encBody}`,
          external_id: null,
          clipboard_text: null,
        };
      }

      // smtp
      const smtpConnector = connectors.find(
        (c) => c.enabled && c.connector_type.toLowerCase() === "smtp"
      );
      if (request.meeting_id && smtpConnector) {
        const logs = dispatchLogsByMeeting.get(request.meeting_id) ?? [];
        const sentAt = Math.floor(Date.now() / 1000);
        const externalId = `smtp-${sentAt}`;
        logs.push({
          id: `log-email-${sentAt}`,
          meeting_id: request.meeting_id,
          connector_id: smtpConnector.id,
          idempotency_key: `email:${request.meeting_id}:${toEmail}:${sentAt}`,
          status: "SENT",
          error_message: null,
          sent_at: sentAt,
        });
        dispatchLogsByMeeting.set(request.meeting_id, logs);
        return {
          target: "smtp",
          mode: "connector",
          summary: `Sent email to ${toEmail} via ${smtpConnector.name}.`,
          launch_url: null,
          external_id: externalId,
          clipboard_text: null,
        };
      }

      return {
        target: "smtp",
        mode: "clipboard",
        summary: `Prepared SMTP email draft for ${toEmail || toName}.`,
        launch_url: null,
        external_id: null,
        clipboard_text: fullClipboard,
      };
    },

    async executeCalendarAction(
      request: CalendarActionRequest
    ): Promise<ActionCardExecutionReceipt> {
      const encTitle = encodeURIComponent(request.title.trim());
      const encLocation = encodeURIComponent((request.location ?? "").trim());
      const encNotes = encodeURIComponent((request.notes ?? "").trim());
      const formatCalStamp = (iso: string) =>
        iso.replace(/[-:]/g, "").replace(/\.\d+/, "");
      const startStamp = formatCalStamp(request.start_iso);
      const endStamp = formatCalStamp(request.end_iso);

      if (request.target === "google_calendar") {
        const attendeesParam =
          request.attendee_emails && request.attendee_emails.length > 0
            ? `&add=${encodeURIComponent(request.attendee_emails.join(","))}`
            : "";
        return {
          target: "google_calendar",
          mode: "deeplink",
          summary: `Opened Google Calendar event '${request.title}'.`,
          launch_url: `https://calendar.google.com/calendar/render?action=TEMPLATE&text=${encTitle}&dates=${startStamp}/${endStamp}&location=${encLocation}&details=${encNotes}${attendeesParam}`,
          external_id: null,
          clipboard_text: null,
        };
      }

      if (request.target === "outlook_calendar") {
        return {
          target: "outlook_calendar",
          mode: "deeplink",
          summary: `Opened Outlook Calendar event '${request.title}'.`,
          launch_url: `https://outlook.office.com/calendar/0/deeplink/compose?subject=${encTitle}&startdt=${encodeURIComponent(request.start_iso)}&enddt=${encodeURIComponent(request.end_iso)}&location=${encLocation}&body=${encNotes}`,
          external_id: null,
          clipboard_text: null,
        };
      }

      if (request.target === "ics") {
        const icsContent = [
          "BEGIN:VCALENDAR",
          "VERSION:2.0",
          "PRODID:-//Helpy//Smart Calendar//EN",
          "BEGIN:VEVENT",
          `SUMMARY:${request.title}`,
          `DTSTART:${startStamp}`,
          `DTEND:${endStamp}`,
          ...(request.location ? [`LOCATION:${request.location}`] : []),
          ...(request.notes ? [`DESCRIPTION:${request.notes}`] : []),
          "END:VEVENT",
          "END:VCALENDAR",
        ].join("\r\n");
        return {
          target: "ics",
          mode: "ics_file",
          summary: `Exported .ics invite for '${request.title}'.`,
          launch_url: null,
          external_id: `ics-${Date.now()}`,
          clipboard_text: icsContent,
        };
      }

      return {
        target: "apple_calendar",
        mode: "eventkit",
        summary: `Added '${request.title}' to Apple Calendar.`,
        launch_url: null,
        external_id: `evt-${Date.now()}`,
        clipboard_text: null,
      };
    },

    async executeReminderAction(
      request: ReminderActionRequest
    ): Promise<ActionCardExecutionReceipt> {
      const titleEnc = encodeURIComponent(request.title.trim());
      const notesEnc = encodeURIComponent((request.notes ?? "").trim());
      if (request.target === "linear") {
        return {
          target: "linear",
          mode: "deeplink",
          summary: `Prepared Linear issue '${request.title}'.`,
          launch_url: `https://linear.app/new?title=${titleEnc}&description=${notesEnc}`,
          external_id: null,
          clipboard_text: `${request.title}\n${request.notes ?? ""}`.trim(),
        };
      }
      if (request.target === "jira") {
        return {
          target: "jira",
          mode: "deeplink",
          summary: `Prepared Jira task '${request.title}'.`,
          launch_url: `https://jira.atlassian.com/secure/CreateIssue!default.jspa?summary=${titleEnc}`,
          external_id: null,
          clipboard_text: `${request.title}\n${request.notes ?? ""}`.trim(),
        };
      }
      if (request.target === "notion") {
        return {
          target: "notion",
          mode: "clipboard",
          summary: `Copied Notion task '${request.title}' to clipboard.`,
          launch_url: "https://www.notion.so/",
          external_id: null,
          clipboard_text: `- [ ] ${request.title}\n${request.notes ?? ""}`.trim(),
        };
      }
      return {
        target: "apple_reminders",
        mode: "applescript",
        summary: `Added '${request.title}' to Apple Reminders.`,
        launch_url: null,
        external_id: `rem-${Date.now()}`,
        clipboard_text: null,
      };
    },

    async setMeetingProject(meetingId: string, projectName: string): Promise<string> {
      const normalized = projectName.trim() || "General";
      if (normalized.toLowerCase() === "general") {
        meetingProjects.delete(meetingId);
        return "General";
      }
      meetingProjects.set(meetingId, normalized);
      return normalized;
    },

    async onMeetingStateChanged(cb) {
      stateListeners.add(cb);
      return () => stateListeners.delete(cb);
    },

    async onAudioLevels(cb) {
      levelListeners.add(cb);
      return () => levelListeners.delete(cb);
    },

    async onTranscriptSegment(cb) {
      segmentListeners.add(cb);
      return () => segmentListeners.delete(cb);
    },

    async onDispatchUpdated(cb) {
      dispatchListeners.add(cb);
      return () => dispatchListeners.delete(cb);
    },

    async onTrayStartMeeting() {
      return () => {};
    },

    async onTrayStopMeeting() {
      return () => {};
    },

    async onCallDetected(cb) {
      callDetectedListeners.add(cb);
      return () => callDetectedListeners.delete(cb);
    },

    async onRuntimeProgress(cb) {
      runtimeProgressListeners.add(cb);
      return () => runtimeProgressListeners.delete(cb);
    },
  };
}

let defaultClient: HelpyClient | null = null;

export function getHelpyClient(): HelpyClient {
  if (!defaultClient) {
    defaultClient = isTauriRuntime() ? new TauriHelpyClient() : createInMemoryHelpyClient();
  }
  return defaultClient;
}
