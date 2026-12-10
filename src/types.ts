export type MeetingStatus =
  | "IDLE"
  | "RECORDING"
  | "FINALIZING_TRANSCRIPT"
  | "GENERATING_INSIGHTS"
  | "READY_FOR_REVIEW"
  | "DISPATCHING"
  | "COMPLETED"
  | "FAILED";

export type Speaker = "me" | "others";

export type DispatchStatus = "PENDING" | "SENT" | "FAILED";

export type MeetingLanguage = "es" | "en" | "auto";
export type SttLanguageOption = "auto" | "es" | "en";
export type ActionOwner = "me" | "other" | "unassigned";
export type ActionPriority = "high" | "medium" | "low";
export type SuggestionType =
  | "email_draft"
  | "chat_message"
  | "question_unresolved"
  | "risk_alert";

export interface ActionItem {
  task: string;
  owner: ActionOwner;
  due_hint: string | null;
  priority: ActionPriority;
}

export interface FollowUpSuggestion {
  type: SuggestionType;
  title: string;
  suggested_content: string;
}

export interface EmailDraftAction {
  recipient_name: string;
  recipient_email?: string | null;
  subject: string;
  body: string;
  context_reason?: string | null;
}

export interface CalendarEventAction {
  title: string;
  start_iso: string;
  end_iso: string;
  duration_minutes: number;
  attendees: string[];
  attendee_emails: string[];
  location?: string | null;
  notes?: string | null;
}

export interface ResolvedContact {
  display_name: string;
  email: string;
  organization?: string | null;
  source: string;
}

export type EmailActionTarget = "apple_mail" | "gmail" | "outlook" | "smtp" | "copy";

export interface EmailActionRequest {
  meeting_id?: string | null;
  target: EmailActionTarget;
  to_name: string;
  to_email: string;
  subject: string;
  body: string;
}

export type CalendarActionTarget =
  | "apple_calendar"
  | "google_calendar"
  | "outlook_calendar"
  | "ics";

export interface CalendarActionRequest {
  meeting_id?: string | null;
  target: CalendarActionTarget;
  title: string;
  start_iso: string;
  end_iso: string;
  duration_minutes?: number;
  attendees?: string[];
  attendee_emails?: string[];
  location?: string | null;
  notes?: string | null;
}

export interface MessageDraftAction {
  channel: "whatsapp" | "slack" | "teams" | string;
  recipient: string;
  message: string;
  context_reason?: string | null;
}

export interface ProposalDraftAction {
  client_name: string;
  title: string;
  scope_summary: string;
  deliverables: string[];
  pricing_notes?: string | null;
  next_step?: string | null;
  markdown_body: string;
}

export interface ReminderTaskAction {
  title: string;
  due_iso?: string | null;
  priority: ActionPriority;
  target: "apple_reminders" | "linear" | "jira" | "notion" | string;
  notes?: string | null;
}

export interface ReminderActionRequest {
  meeting_id?: string | null;
  target: string;
  title: string;
  due_iso?: string | null;
  priority?: string | null;
  notes?: string | null;
}

export interface UninstallRuntimeReceipt {
  freed_mb: number;
  removed_files: number;
  runtime_status: LocalRuntimeStatus;
}

export interface MeetingInsights {
  title: string;
  language: MeetingLanguage;
  executive_summary: string;
  key_decisions: string[];
  action_items: ActionItem[];
  follow_up_suggestions: FollowUpSuggestion[];
  open_questions: string[];
  email_drafts?: EmailDraftAction[];
  calendar_events?: CalendarEventAction[];
  message_drafts?: MessageDraftAction[];
  proposal_drafts?: ProposalDraftAction[];
  reminder_tasks?: ReminderTaskAction[];
  generation_source?: string | null;
}

export interface Meeting {
  id: string;
  title: string | null;
  status: MeetingStatus;
  last_valid_status: MeetingStatus | null;
  last_error: string | null;
  started_at: number;
  ended_at: number | null;
  manual_notes: string;
  insights_json: string | null;
  created_at: number;
}

export interface TranscriptSegment {
  id: number;
  meeting_id: string;
  speaker: Speaker;
  start_ms: number;
  end_ms: number;
  text: string;
}

export interface Connector {
  id: string;
  connector_type: string;
  name: string;
  config_json: string;
  enabled: boolean;
  auto_dispatch: boolean;
}

export interface DispatchLog {
  id: string;
  meeting_id: string;
  connector_id: string;
  idempotency_key: string;
  status: DispatchStatus;
  error_message: string | null;
  sent_at: number | null;
}

export interface MeetingSearchResult {
  meeting: Meeting;
  snippet: string;
  rank: number;
}

export interface AudioLevels {
  mic_rms: number;
  system_rms: number;
}

export interface MeetingDetail {
  meeting: Meeting;
  segments: TranscriptSegment[];
  dispatch_logs: DispatchLog[];
  action_checks: boolean[];
  project_name?: string | null;
}

export type SttModelOption = "large-v3-turbo-q5" | "small-q5";
export type SttBackendOption =
  | "bundled_local"
  | "whisper_cpp"
  | "mlx_whisper"
  | "mock"
  | "groq_whisper"
  | "openai_whisper";
export type LlmBackendOption = "ollama" | "llama_server" | "remote" | "openrouter";
export type ExecutionMode = "local" | "cloud" | "hybrid";
export type ThemeOption = "dark" | "light" | "system";
export type UiLanguage = "en" | "es";
export type SubscriptionStatus = "active" | "trialing" | "past_due" | "unpaid" | "canceled";
export type MacOsPermissionState = "granted" | "denied" | "not_determined";

export interface MacOsPermissionsStatus {
  microphone: MacOsPermissionState;
  screen_recording: MacOsPermissionState;
  speech_recognition: MacOsPermissionState;
  calendar: MacOsPermissionState;
  contacts: MacOsPermissionState;
}

export interface HardwareProfile {
  os: string;
  arch: string;
  cpu_cores: number;
  total_ram_gb: number;
  is_apple_silicon: boolean;
}

export interface ResourceGuardPolicy {
  recommended_threads: number;
  background_qos: boolean;
  llm_idle_shutdown_seconds: number;
  max_call_ram_mb: number;
  eu_zdr_local_compliant: boolean;
}

export interface LocalModelPack {
  id: string;
  name: string;
  vad_component: string;
  stt_component: string;
  llm_component: string;
  disk_mb: number;
  peak_ram_mb: number;
  recommended_min_ram_gb: number;
  description: string;
}

export interface LocalRuntimeStatus {
  hardware: HardwareProfile;
  policy: ResourceGuardPolicy;
  selected_pack: LocalModelPack;
  available_packs: LocalModelPack[];
  runtime_dir: string;
  bundle_ready: boolean;
  runtime_mode: string;
  status_message: string;
  llm_engine_ready?: boolean;
  llm_model_ready?: boolean;
  llm_server_running?: boolean;
  llm_model_file?: string | null;
  llm_model_size_mb?: number;
  llm_endpoint?: string;
  stt_engine_ready?: boolean;
  stt_model_ready?: boolean;
}

export interface RuntimeProgressEvent {
  stage: string;
  percent: number;
  downloaded_mb?: number | null;
  total_mb?: number | null;
  detail?: string | null;
}

export interface SyncReceipt {
  synced: boolean;
  endpoint: string;
  org_name: string;
  synced_at: number;
  total_team_meetings: number;
  message: string;
}

export interface ShareLinkReceipt {
  share_id: string;
  share_url: string;
  title: string;
  created_at: number;
}

export interface ModelPreset {
  id: string;
  name: string;
  kind: string;
  execution_mode: ExecutionMode;
  backend: string;
  base_url: string;
  model: string;
  secret_key: string | null;
  description: string;
  is_free: boolean;
}

export interface DetectedCallEvent {
  app_name: string;
  suggested_title: string;
  detected_at: number;
}

export interface CalendarAttendee {
  name: string | null;
  email: string | null;
}

export interface CalendarEvent {
  id: string;
  title: string;
  start_at: number;
  end_at: number;
  attendees: CalendarAttendee[];
  notes: string | null;
  meeting_url: string | null;
}

export interface CalendarQueryResponse {
  status: string;
  events: CalendarEvent[];
}

export interface PreMeetingBrief {
  event: CalendarEvent;
  related_meetings: MeetingSearchResult[];
  open_action_items: string[];
  last_summary: string | null;
}

export interface MeetingAnalytics {
  meeting_id: string;
  title: string;
  started_at: number;
  duration_seconds: number;
  me_talk_ms: number;
  others_talk_ms: number;
  talk_to_listen_ratio: number;
  longest_me_monologue_ms: number;
  action_items_total: number;
  action_items_completed: number;
  speed_to_follow_up_seconds: number | null;
  risk_alert_count: number;
}

export interface DailyMeetingStat {
  date: string;
  meeting_count: number;
  total_minutes: number;
}

export interface TrackerHit {
  keyword: string;
  match_count: number;
  meeting_ids: string[];
}

export interface ProjectTelemetryRollup {
  project_name: string;
  meeting_count: number;
  total_minutes: number;
  action_items_total: number;
  action_items_completed: number;
  action_completion_rate: number;
}

export interface MemoryMatch {
  meeting_id: string;
  title: string;
  project_name?: string;
  started_at: number;
  similarity_score: number;
  relevance_score?: number;
  matched_terms: string[];
  matched_concepts?: string[];
  excerpt: string;
  key_decisions: string[];
  past_decisions?: string[];
  open_action_items: string[];
}

export interface MemoryRecallResponse {
  query_used: string;
  total_scanned?: number;
  matches: MemoryMatch[];
  open_commitments: string[];
}

export interface ActionCardExecutionReceipt {
  target: string;
  mode: string;
  summary: string;
  launch_url: string | null;
  external_id: string | null;
  clipboard_text?: string | null;
}

export interface WorkspaceAnalytics {
  total_meetings: number;
  total_call_minutes: number;
  avg_duration_minutes: number;
  avg_talk_to_listen_ratio: number;
  action_completion_rate: number;
  avg_speed_to_follow_up_seconds: number | null;
  total_dispatches_sent: number;
  meetings_by_day: DailyMeetingStat[];
  tracker_hits: TrackerHit[];
  per_meeting: MeetingAnalytics[];
  project_rollups?: ProjectTelemetryRollup[];
}

export interface AppSettings {
  stt_model: SttModelOption;
  stt_backend: SttBackendOption;
  llm_backend: LlmBackendOption;
  llm_base_url: string;
  llm_model: string;
  byok_secret_key: string | null;
  vad_model_path: string | null;
  whisper_binary_path: string | null;
  whisper_model_path: string | null;
  auto_dispatch_enabled: boolean;
  execution_mode: ExecutionMode;
  onboarding_completed: boolean;
  stt_cloud_base_url: string;
  stt_cloud_model: string;
  stt_secret_key: string | null;
  call_detector_enabled: boolean;
  calendar_sync_enabled: boolean;
  theme: ThemeOption;
  custom_vocabulary: string | null;
  ui_language: UiLanguage;
  stt_language?: string | null; // "auto" | "es" | "en"
  local_runtime_pack: string;
  sync_api_url: string | null;
  low_impact_mode: boolean;
  tour_completed: boolean;
}

export type AccountPlan = "starter" | "pro" | "team" | "enterprise";
export type AccountRole = "member" | "manager" | "admin";

export interface AuthSession {
  user_id: string;
  email: string;
  display_name: string;
  organization: string;
  plan: AccountPlan;
  role: AccountRole;
  auth_method: string;
  signed_in_at: number;
  session_secret_key: string;
  subscription_status?: SubscriptionStatus;
  trial_days_remaining?: number | null;
  seats_licensed?: number;
}

export interface SignInRequest {
  mode: string;
  email?: string | null;
  password?: string | null;
  license_key?: string | null;
  sso_domain?: string | null;
  display_name?: string | null;
}

export type SimulationScenario = "enterprise_sales" | "product_sprint";

export interface TrackerKeywordCount {
  keyword: string;
  match_count: number;
}

export interface TeamMemberTelemetry {
  seat_id: string;
  role_label: string;
  is_current_user: boolean;
  total_meetings: number;
  total_call_minutes: number;
  avg_talk_to_listen_ratio: number;
  action_completion_rate: number;
  avg_speed_to_follow_up_seconds: number | null;
  total_dispatches_sent: number;
  tracker_keyword_counts: TrackerKeywordCount[];
}

export interface TeamAdminOverview {
  organization: string;
  plan: AccountPlan;
  privacy_tier: string;
  team_total_meetings: number;
  team_total_call_minutes: number;
  team_avg_talk_to_listen_ratio: number;
  team_action_completion_rate: number;
  team_avg_speed_to_follow_up_seconds: number | null;
  team_tracker_hits: TrackerKeywordCount[];
  members: TeamMemberTelemetry[];
}

export interface AppSnapshot {
  meetings: Meeting[];
  active_meeting: MeetingDetail | null;
  connectors: Connector[];
  settings: AppSettings;
  audio_levels: AudioLevels;
  is_recording: boolean;
  auth_session: AuthSession | null;
}

export interface DispatchReceipt {
  connector_id: string;
  external_id: string | null;
  summary: string;
  dry_run: boolean;
  preview_body: string;
  artifacts: string[];
}

export interface AudioDiagnosticReport {
  mic_available: boolean;
  mic_device_name: string | null;
  system_audio_supported: boolean;
  fixture_available: boolean;
  levels: AudioLevels;
  message: string;
}

export interface DispatchUpdatedEvent {
  meeting_id: string;
  dispatch_logs: DispatchLog[];
  receipt: DispatchReceipt | null;
}

export type CompanionMood = "idle" | "waving" | "listening" | "thinking" | "happy";

export interface CompanionAction {
  id: string;
  label: string;
  action_type: string;
}

export interface CompanionReply {
  answer: string;
  mood: string;
  source_mode: string;
  cited_meeting_ids: string[];
  suggested_actions: CompanionAction[];
}

export interface CompanionMessage {
  id: string;
  role: "user" | "assistant";
  content: string;
  reply?: CompanionReply;
}

export type ViewTab = "meeting" | "insights" | "analytics" | "admin" | "history";
