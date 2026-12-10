import { useEffect, useRef, useState } from "react";
import {
  AudioLines,
  Check,
  Compass,
  Cpu,
  Hash,
  KeyRound,
  Mail,
  MessageSquare,
  Plug,
  Search,
  Sparkles,
  Trash2,
  Wand2,
} from "lucide-react";
import { useI18n } from "../i18n";
import type {
  AppSettings,
  AudioDiagnosticReport,
  Connector,
  ExecutionMode,
  LlmBackendOption,
  LocalRuntimeStatus,
  MacOsPermissionsStatus,
  Meeting,
  MeetingSearchResult,
  ModelPreset,
  RuntimeProgressEvent,
  SttBackendOption,
  SttModelOption,
  ThemeOption,
  UiLanguage,
  UninstallRuntimeReceipt,
} from "../types";

interface HistorySettingsViewProps {
  meetings: Meeting[];
  connectors: Connector[];
  settings: AppSettings;
  presets: ModelPreset[];
  runtimeStatus?: LocalRuntimeStatus | null;
  runtimeProgress?: RuntimeProgressEvent | null;
  onSelectMeeting: (meetingId: string) => void;
  onSearchMeetings: (query: string) => Promise<MeetingSearchResult[]>;
  onSaveSettings: (settings: AppSettings) => Promise<void>;
  onSaveSecret: (key: string, value: string) => Promise<void>;
  onSaveConnector: (connector: Connector) => Promise<void>;
  onDeleteConnector: (connectorId: string) => Promise<void>;
  onTestConnector: (connectorId: string) => Promise<string>;
  onTestAudio: () => Promise<AudioDiagnosticReport>;
  onTestLlm: () => Promise<string>;
  onProvisionLocalRuntime?: (packId?: string | null) => Promise<LocalRuntimeStatus>;
  onUninstallLocalRuntime?: () => Promise<UninstallRuntimeReceipt>;
  onFactoryReset?: () => Promise<void>;
  onDeleteMeeting?: (meetingId: string) => void | Promise<void>;
  permissionsStatus?: MacOsPermissionsStatus | null;
  onRequestPermission?: (
    kind: keyof MacOsPermissionsStatus
  ) => Promise<void> | void;
  onOpenOnboarding: () => void;
  onOpenTour?: () => void;
}

type SectionFilter = "all" | "history" | "ai" | "connectors";

const CONNECTOR_CONFIG_TEMPLATES: Record<string, string> = {
  markdown: JSON.stringify({ output_dir: "~/Documents/HelpyNotes" }, null, 2),
  slack_webhook: JSON.stringify(
    { webhook_secret_key: "slack_webhook_url" },
    null,
    2
  ),
  telegram: JSON.stringify(
    { chat_id: "-1001234567890", secret_key: "telegram_bot_token" },
    null,
    2
  ),
  teams_webhook: JSON.stringify(
    { webhook_secret_key: "teams_webhook_url" },
    null,
    2
  ),
  smtp: JSON.stringify(
    {
      host: "smtp.gmail.com",
      port: 587,
      tls_mode: "start_tls",
      username: "user@example.invalid",
      from: "user@example.invalid",
      to: ["team@example.invalid"],
      password_secret_key: "smtp_app_password",
    },
    null,
    2
  ),
  email_draft: JSON.stringify({ to: ["team@example.invalid"] }, null, 2),
  webhook: JSON.stringify(
    {
      url: "https://example.invalid/webhook",
      signing_secret_key: "webhook_signing_secret",
    },
    null,
    2
  ),
  whatsapp: JSON.stringify(
    { driver: "wa_me_link", phone_number: "15551234567" },
    null,
    2
  ),
  linear: JSON.stringify(
    { team_id: "ENG", api_key_secret_key: "linear_api_key" },
    null,
    2
  ),
  jira: JSON.stringify(
    {
      base_url: "https://your-org.atlassian.net",
      project_key: "HLP",
      issue_type: "Task",
      email: "pm@company.com",
      api_token_secret_key: "jira_api_token",
    },
    null,
    2
  ),
};

const QUICK_CONNECTOR_PRESETS = [
  {
    id: "conn-markdown-vault",
    type: "markdown",
    name: "Local Markdown Vault",
    secretKey: "",
    labelKey: "history.presetMarkdown",
  },
  {
    id: "conn-slack-team",
    type: "slack_webhook",
    name: "Slack",
    secretKey: "slack_webhook_url",
    labelKey: "history.presetSlack",
  },
  {
    id: "conn-email-draft",
    type: "email_draft",
    name: "Email Follow-Up Draft",
    secretKey: "",
    labelKey: "history.presetEmail",
  },
  {
    id: "conn-telegram-bot",
    type: "telegram",
    name: "Telegram Dispatch",
    secretKey: "telegram_bot_token",
    labelKey: "history.presetTelegram",
  },
  {
    id: "conn-teams-channel",
    type: "teams_webhook",
    name: "Microsoft Teams",
    secretKey: "teams_webhook_url",
    labelKey: "history.presetTeams",
  },
  {
    id: "conn-linear-team",
    type: "linear",
    name: "Linear Issues",
    secretKey: "linear_api_key",
    labelKey: "history.presetLinear",
  },
  {
    id: "conn-jira-project",
    type: "jira",
    name: "Jira Software",
    secretKey: "jira_api_token",
    labelKey: "history.presetJira",
  },
];

export function HistorySettingsView({
  meetings,
  connectors,
  settings,
  presets,
  runtimeStatus = null,
  runtimeProgress = null,
  onSelectMeeting,
  onSearchMeetings,
  onSaveSettings,
  onSaveSecret,
  onSaveConnector,
  onDeleteConnector,
  onTestConnector,
  onTestAudio,
  onTestLlm,
  onProvisionLocalRuntime,
  onUninstallLocalRuntime,
  onFactoryReset,
  onDeleteMeeting,
  permissionsStatus = null,
  onRequestPermission,
  onOpenOnboarding,
  onOpenTour,
}: HistorySettingsViewProps) {
  const { setLanguage, t } = useI18n();
  const [confirmReset, setConfirmReset] = useState(false);
  const [confirmDeleteMeetingId, setConfirmDeleteMeetingId] = useState<string | null>(null);
  const [resetBusy, setResetBusy] = useState(false);
  const [activeSection, setActiveSection] = useState<SectionFilter>("all");
  const [searchQuery, setSearchQuery] = useState("");
  const [searchHits, setSearchHits] = useState<MeetingSearchResult[] | null>(null);

  const [settingsDraft, setSettingsDraft] = useState<AppSettings>(settings);
  const [byokSecretValue, setByokSecretValue] = useState("");
  const [openRouterKeyValue, setOpenRouterKeyValue] = useState("");
  const [groqKeyValue, setGroqKeyValue] = useState("");
  const [settingsFeedback, setSettingsFeedback] = useState<string | null>(null);

  const [bundleBusy, setBundleBusy] = useState(false);
  const [uninstallBusy, setUninstallBusy] = useState(false);
  const [confirmUninstallAi, setConfirmUninstallAi] = useState(false);
  const [uninstallFeedback, setUninstallFeedback] = useState<string | null>(null);
  const searchDebounceRef = useRef<number | null>(null);
  const searchSeqRef = useRef(0);
  const [localRuntime, setLocalRuntime] = useState<LocalRuntimeStatus | null>(
    runtimeStatus
  );

  const [audioReport, setAudioReport] = useState<AudioDiagnosticReport | null>(null);
  const [llmFeedback, setLlmFeedback] = useState<string | null>(null);

  const [connId, setConnId] = useState("conn-new");
  const [connType, setConnType] = useState("markdown");
  const [connName, setConnName] = useState("Obsidian Vault");
  const [connConfigJson, setConnConfigJson] = useState(
    CONNECTOR_CONFIG_TEMPLATES.markdown
  );
  const [connAutoDispatch, setConnAutoDispatch] = useState(false);
  const [connSecretKey, setConnSecretKey] = useState("");
  const [connSecretValue, setConnSecretValue] = useState("");
  const [connectorFeedback, setConnectorFeedback] = useState<string | null>(null);

  const [slackWebhookUrl, setSlackWebhookUrl] = useState("");
  const [teamsWebhookUrl, setTeamsWebhookUrl] = useState("");
  const [gmailEmail, setGmailEmail] = useState("");
  const [gmailAppPassword, setGmailAppPassword] = useState("");
  const [outlookEmail, setOutlookEmail] = useState("");
  const [outlookAppPassword, setOutlookAppPassword] = useState("");
  const [visualBusyId, setVisualBusyId] = useState<string | null>(null);

  useEffect(() => {
    setSettingsDraft(settings);
  }, [settings]);

  useEffect(() => {
    setLocalRuntime(runtimeStatus);
  }, [runtimeStatus]);

  useEffect(() => {
    return () => {
      if (searchDebounceRef.current !== null) {
        window.clearTimeout(searchDebounceRef.current);
      }
    };
  }, []);

  const handleSearchChange = (value: string) => {
    setSearchQuery(value);
    if (searchDebounceRef.current !== null) {
      window.clearTimeout(searchDebounceRef.current);
      searchDebounceRef.current = null;
    }
    const seq = ++searchSeqRef.current;
    if (!value.trim()) {
      setSearchHits(null);
      return;
    }
    searchDebounceRef.current = window.setTimeout(() => {
      searchDebounceRef.current = null;
      void onSearchMeetings(value).then((hits) => {
        if (seq === searchSeqRef.current) {
          setSearchHits(hits);
        }
      });
    }, 180);
  };

  const applyPreset = (preset: ModelPreset) => {
    if (preset.kind === "llm") {
      setSettingsDraft((prev) => ({
        ...prev,
        execution_mode: preset.execution_mode,
        llm_backend: preset.backend as LlmBackendOption,
        llm_base_url: preset.base_url,
        llm_model: preset.model,
        byok_secret_key: preset.secret_key,
      }));
      setSettingsFeedback(`${preset.name}: ${t("history.settingsSaved")}`);
    } else {
      setSettingsDraft((prev) => ({
        ...prev,
        stt_backend: preset.backend as SttBackendOption,
        stt_cloud_base_url: preset.base_url || prev.stt_cloud_base_url,
        stt_cloud_model:
          preset.backend === "groq_whisper" ? preset.model : prev.stt_cloud_model,
        stt_secret_key: preset.secret_key ?? prev.stt_secret_key,
      }));
      setSettingsFeedback(`${preset.name}: ${t("history.settingsSaved")}`);
    }
  };

  const handlePrepareBundle = async () => {
    if (!onProvisionLocalRuntime) {
      return;
    }
    setBundleBusy(true);
    setSettingsFeedback(null);
    setUninstallFeedback(null);
    try {
      const updated = await onProvisionLocalRuntime(
        settingsDraft.local_runtime_pack || "auto"
      );
      setLocalRuntime(updated);
      setSettingsFeedback(updated.status_message);
    } catch (err) {
      setSettingsFeedback(err instanceof Error ? err.message : String(err));
    } finally {
      setBundleBusy(false);
    }
  };

  const handleUninstallLocalAi = async () => {
    if (!onUninstallLocalRuntime) {
      return;
    }
    setUninstallBusy(true);
    setSettingsFeedback(null);
    try {
      const receipt = await onUninstallLocalRuntime();
      setLocalRuntime(receipt.runtime_status);
      setConfirmUninstallAi(false);
      setUninstallFeedback(
        t("history.uninstallLocalAiDone", {
          files: receipt.removed_files,
          mb: receipt.freed_mb,
        })
      );
    } catch (err) {
      setSettingsFeedback(err instanceof Error ? err.message : String(err));
    } finally {
      setUninstallBusy(false);
    }
  };

  const handleSaveSettingsSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setSettingsFeedback(null);
    let nextSettings = { ...settingsDraft };

    if (byokSecretValue.trim()) {
      const secretKey = nextSettings.byok_secret_key?.trim() || "byok_api_key";
      await onSaveSecret(secretKey, byokSecretValue.trim());
      nextSettings = { ...nextSettings, byok_secret_key: secretKey };
      setByokSecretValue("");
    }
    if (openRouterKeyValue.trim()) {
      await onSaveSecret("openrouter_api_key", openRouterKeyValue.trim());
      setOpenRouterKeyValue("");
    }
    if (groqKeyValue.trim()) {
      await onSaveSecret("groq_api_key", groqKeyValue.trim());
      setGroqKeyValue("");
    }

    await onSaveSettings(nextSettings);
    setSettingsFeedback(t("history.settingsSaved"));
  };

  const handleSaveConnectorSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setConnectorFeedback(null);
    if (connSecretKey.trim() && connSecretValue.trim()) {
      await onSaveSecret(connSecretKey.trim(), connSecretValue.trim());
      setConnSecretValue("");
    }
    await onSaveConnector({
      id: connId.trim(),
      connector_type: connType,
      name: connName.trim(),
      config_json: connConfigJson,
      enabled: true,
      auto_dispatch: connAutoDispatch,
    });
    setConnectorFeedback(`Saved connector '${connName.trim()}'.`);
  };

  const handleTestConnector = async (connectorId: string) => {
    setConnectorFeedback(null);
    try {
      const summary = await onTestConnector(connectorId);
      setConnectorFeedback(summary);
    } catch (err) {
      setConnectorFeedback(err instanceof Error ? err.message : String(err));
    }
  };

  const handleVisualConnect = async (
    cardId: "slack" | "teams" | "gmail" | "outlook"
  ) => {
    setConnectorFeedback(null);
    setVisualBusyId(cardId);
    try {
      if (cardId === "slack") {
        const url = slackWebhookUrl.trim();
        if (!url) {
          setConnectorFeedback(t("history.visualMissingField"));
          return;
        }
        await onSaveSecret("slack_webhook_url", url);
        await onSaveConnector({
          id: "conn-slack-team",
          connector_type: "slack_webhook",
          name: "Slack",
          config_json: JSON.stringify({ webhook_secret_key: "slack_webhook_url" }),
          enabled: true,
          auto_dispatch: false,
        });
        setSlackWebhookUrl("");
        setConnectorFeedback("Slack connected and webhook saved in macOS Keychain.");
      } else if (cardId === "teams") {
        const url = teamsWebhookUrl.trim();
        if (!url) {
          setConnectorFeedback(t("history.visualMissingField"));
          return;
        }
        await onSaveSecret("teams_webhook_url", url);
        await onSaveConnector({
          id: "conn-teams-channel",
          connector_type: "teams_webhook",
          name: "Microsoft Teams",
          config_json: JSON.stringify({ webhook_secret_key: "teams_webhook_url" }),
          enabled: true,
          auto_dispatch: false,
        });
        setTeamsWebhookUrl("");
        setConnectorFeedback("Microsoft Teams connected and webhook saved in macOS Keychain.");
      } else if (cardId === "gmail") {
        const email = gmailEmail.trim();
        const password = gmailAppPassword.trim();
        if (!email || !password) {
          setConnectorFeedback(t("history.visualMissingField"));
          return;
        }
        await onSaveSecret("gmail_app_password", password);
        await onSaveConnector({
          id: "conn-gmail-smtp",
          connector_type: "smtp",
          name: "Gmail",
          config_json: JSON.stringify({
            host: "smtp.gmail.com",
            port: 587,
            tls_mode: "start_tls",
            username: email,
            from: email,
            to: [email],
            password_secret_key: "gmail_app_password",
          }),
          enabled: true,
          auto_dispatch: false,
        });
        setGmailAppPassword("");
        setConnectorFeedback(`Gmail (${email}) connected and password saved in macOS Keychain.`);
      } else {
        const email = outlookEmail.trim();
        const password = outlookAppPassword.trim();
        if (!email || !password) {
          setConnectorFeedback(t("history.visualMissingField"));
          return;
        }
        await onSaveSecret("outlook_app_password", password);
        await onSaveConnector({
          id: "conn-outlook-smtp",
          connector_type: "smtp",
          name: "Outlook",
          config_json: JSON.stringify({
            host: "smtp.office365.com",
            port: 587,
            tls_mode: "start_tls",
            username: email,
            from: email,
            to: [email],
            password_secret_key: "outlook_app_password",
          }),
          enabled: true,
          auto_dispatch: false,
        });
        setOutlookAppPassword("");
        setConnectorFeedback(`Outlook (${email}) connected and password saved in macOS Keychain.`);
      }
    } finally {
      setVisualBusyId(null);
    }
  };

  const handleTestAudio = async () => {
    const report = await onTestAudio();
    setAudioReport(report);
  };

  const handleTestLlm = async () => {
    setLlmFeedback(null);
    try {
      const msg = await onTestLlm();
      setLlmFeedback(msg);
    } catch (err) {
      setLlmFeedback(err instanceof Error ? err.message : String(err));
    }
  };

  const displayedMeetings = searchHits
    ? searchHits.map((hit) => ({
        meeting: hit.meeting,
        snippet: hit.snippet,
      }))
    : meetings.map((m) => ({ meeting: m, snippet: m.manual_notes }));

  const showSection = (section: Exclude<SectionFilter, "all">) =>
    activeSection === "all" || activeSection === section;

  const activeRuntime = localRuntime ?? runtimeStatus;

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-1 rounded-xl border border-stone-200 bg-white p-1 dark:border-zinc-800 dark:bg-zinc-900">
          {(
            [
              ["all", t("history.filterAll")],
              ["history", t("history.filterHistory")],
              ["ai", t("history.filterAi")],
              ["connectors", t("history.filterConnectors")],
            ] as Array<[SectionFilter, string]>
          ).map(([id, label]) => (
            <button
              key={id}
              type="button"
              onClick={() => setActiveSection(id)}
              className={`rounded-lg px-3 py-1.5 text-xs font-medium transition ${
                activeSection === id
                  ? "bg-indigo-600 text-white"
                  : "text-stone-600 hover:text-stone-900 dark:text-zinc-400 dark:hover:text-zinc-100"
              }`}
            >
              {label}
            </button>
          ))}
        </div>

        <div className="flex flex-wrap items-center gap-2">
          {onOpenTour && (
            <button
              type="button"
              onClick={onOpenTour}
              className="inline-flex items-center gap-1.5 rounded-lg border border-[#0A66FF]/35 bg-[#0A66FF]/10 px-3 py-1.5 text-xs font-medium text-[#0A66FF] hover:bg-[#0A66FF]/15 dark:text-sky-300"
            >
              <Compass className="h-3.5 w-3.5" aria-hidden="true" />
              {t("history.replayTour")}
            </button>
          )}
          <button
            type="button"
            onClick={onOpenOnboarding}
            className="inline-flex items-center gap-1.5 rounded-lg border border-stone-300 bg-white px-3 py-1.5 text-xs font-medium text-stone-800 hover:bg-stone-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-200 dark:hover:bg-zinc-800"
          >
            <Wand2 className="h-3.5 w-3.5 text-indigo-400" aria-hidden="true" />
            {t("history.setupWizard")}
          </button>
        </div>
      </div>

      {showSection("history") && (
        <section className="rounded-3xl border border-[#E8E6E1] bg-white p-6 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/80">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <h2 className="text-base font-semibold text-stone-900 dark:text-zinc-100">
              {t("history.meetingHistoryTitle")}
            </h2>
            <div className="relative w-full sm:w-80">
              <Search
                className="pointer-events-none absolute top-2.5 left-3 h-4 w-4 text-stone-400 dark:text-zinc-500"
                aria-hidden="true"
              />
              <input
                type="search"
                aria-label={t("history.searchMeetingsAria")}
                value={searchQuery}
                onChange={(e) => void handleSearchChange(e.target.value)}
                placeholder={t("history.searchPlaceholder")}
                className="w-full rounded-lg border border-stone-200 bg-stone-50 py-2 pr-3 pl-9 text-xs text-stone-900 placeholder:text-stone-400 focus:border-indigo-500 focus:bg-white focus:outline-none dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100 dark:placeholder:text-zinc-500"
              />
            </div>
          </div>

          <ul className="mt-4 divide-y divide-stone-100 dark:divide-zinc-800">
            {displayedMeetings.length === 0 ? (
              <li className="py-4 text-sm text-stone-500 dark:text-zinc-400">
                {t("history.noMatchingMeetings")}
              </li>
            ) : (
              displayedMeetings.map(({ meeting, snippet }) => (
                <li key={meeting.id} className="flex items-center justify-between gap-2 py-3">
                  <button
                    type="button"
                    onClick={() => onSelectMeeting(meeting.id)}
                    className="flex min-w-0 flex-1 items-start justify-between gap-3 rounded-lg p-2 text-left hover:bg-stone-50 dark:hover:bg-zinc-800/70"
                  >
                    <div className="min-w-0 flex-1">
                      <p className="truncate text-sm font-medium text-stone-900 dark:text-zinc-100">
                        {meeting.title || t("history.untitledMeeting")}
                      </p>
                      {snippet && (
                        <p className="mt-0.5 truncate text-xs text-stone-500 dark:text-zinc-400">
                          {snippet}
                        </p>
                      )}
                    </div>
                    <span className="shrink-0 rounded-full bg-stone-100 px-2.5 py-0.5 text-[11px] font-medium text-stone-700 dark:bg-zinc-800 dark:text-zinc-300">
                      {t(`status.${meeting.status}`)}
                    </span>
                  </button>
                  {onDeleteMeeting && (
                    confirmDeleteMeetingId === meeting.id ? (
                      <button
                        type="button"
                        data-testid={`history-confirm-delete-${meeting.id}`}
                        onClick={() => {
                          setConfirmDeleteMeetingId(null);
                          void onDeleteMeeting(meeting.id);
                        }}
                        className="shrink-0 rounded-lg bg-rose-600 px-2.5 py-1.5 text-[11px] font-semibold text-white hover:bg-rose-500"
                      >
                        {t("history.confirmDeleteMeeting")}
                      </button>
                    ) : (
                      <button
                        type="button"
                        disabled={meeting.status === "RECORDING"}
                        data-testid={`history-delete-${meeting.id}`}
                        aria-label={t("sidebar.deleteItemAria", {
                          title: meeting.title || t("history.untitledMeeting"),
                        })}
                        onClick={() => setConfirmDeleteMeetingId(meeting.id)}
                        className="inline-flex shrink-0 items-center gap-1 rounded-lg border border-stone-200 px-2.5 py-1.5 text-[11px] font-medium text-rose-600 hover:bg-rose-50 disabled:opacity-40 dark:border-zinc-700 dark:text-rose-400 dark:hover:bg-rose-500/15"
                      >
                        <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                        <span>{t("history.deleteMeetingButton")}</span>
                      </button>
                    )
                  )}
                </li>
              ))
            )}
          </ul>
        </section>
      )}

      {showSection("ai") && (
        <section className="rounded-3xl border border-[#E8E6E1] bg-white p-6 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/80">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div>
              <h2 className="text-base font-semibold text-stone-900 dark:text-zinc-100">
                {t("history.aiSettingsTitle")}
              </h2>
              <p className="text-xs text-stone-500 dark:text-zinc-400">
                {t("history.aiSettingsSubtitle")}
              </p>
            </div>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => void handleTestLlm()}
                className="inline-flex items-center gap-1.5 rounded-lg border border-stone-300 bg-white px-3 py-1.5 text-xs font-medium text-stone-800 hover:bg-stone-50 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-200 dark:hover:bg-zinc-800"
              >
                <Sparkles className="h-3.5 w-3.5 text-indigo-400" aria-hidden="true" />
                {t("history.testLlm")}
              </button>
              <button
                type="button"
                onClick={() => void handleTestAudio()}
                className="inline-flex items-center gap-1.5 rounded-lg border border-stone-300 bg-white px-3 py-1.5 text-xs font-medium text-stone-800 hover:bg-stone-50 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-200 dark:hover:bg-zinc-800"
              >
                <AudioLines className="h-3.5 w-3.5 text-emerald-400" aria-hidden="true" />
                {t("history.testAudio")}
              </button>
            </div>
          </div>

          {/* Bundled EU/ZDR Local Runtime Status Card */}
          <div
            data-testid="local-runtime-card"
            className="mt-4 space-y-2.5 rounded-xl border border-teal-500/30 bg-teal-500/8 px-4 py-3"
          >
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="space-y-1">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="text-xs font-semibold text-stone-900 dark:text-zinc-100">
                    {t("history.bundleCardTitle")}
                  </span>
                  <span className="rounded-full bg-teal-500/15 px-2 py-0.5 text-[10px] font-semibold text-teal-700 dark:text-teal-300">
                    {activeRuntime?.bundle_ready
                      ? t("history.bundleReadyStatus", {
                          mode: activeRuntime.runtime_mode,
                        })
                      : t("history.bundlePendingStatus")}
                  </span>
                </div>
                <p className="font-mono text-[11px] text-stone-600 dark:text-zinc-300">
                  {t("history.bundleCardMeta", {
                    cores: activeRuntime?.hardware.cpu_cores ?? 8,
                    ram: activeRuntime?.hardware.total_ram_gb ?? 16,
                    threads: activeRuntime?.policy.recommended_threads ?? 4,
                  })}
                </p>
                <div className="flex flex-wrap items-center gap-1.5 pt-0.5 text-[10px] font-semibold">
                  <span className="rounded-full border border-stone-300/80 bg-white/80 px-2 py-0.5 text-stone-700 dark:border-zinc-700 dark:bg-zinc-950/70 dark:text-zinc-300">
                    {t("onboarding.chipEngineLabel")}:{" "}
                    {activeRuntime?.llm_engine_ready
                      ? t("onboarding.statusReady")
                      : t("onboarding.statusAutoInstall")}
                  </span>
                  <span className="rounded-full border border-stone-300/80 bg-white/80 px-2 py-0.5 text-stone-700 dark:border-zinc-700 dark:bg-zinc-950/70 dark:text-zinc-300">
                    {t("onboarding.chipModelLabel")}:{" "}
                    {activeRuntime?.llm_model_ready
                      ? activeRuntime.selected_pack.llm_component
                      : `~${activeRuntime?.llm_model_size_mb ?? 1930} MB`}
                  </span>
                  <span className="rounded-full border border-stone-300/80 bg-white/80 px-2 py-0.5 text-stone-700 dark:border-zinc-700 dark:bg-zinc-950/70 dark:text-zinc-300">
                    {t("onboarding.chipServerLabel")}:{" "}
                    {activeRuntime?.llm_server_running
                      ? t("onboarding.statusLive")
                      : t("onboarding.statusLazyStart")}
                  </span>
                </div>
              </div>
              <div className="flex flex-wrap items-center gap-2">
                {onProvisionLocalRuntime && (
                  <button
                    type="button"
                    disabled={bundleBusy || uninstallBusy}
                    onClick={() => void handlePrepareBundle()}
                    className="inline-flex items-center gap-1.5 rounded-lg bg-teal-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-teal-500 disabled:opacity-50"
                  >
                    <Cpu className="h-3.5 w-3.5" aria-hidden="true" />
                    {bundleBusy
                      ? t("history.preparingBundle")
                      : activeRuntime?.bundle_ready
                        ? t("onboarding.upgradeLocalBundle")
                        : t("history.prepareLocalBundle")}
                  </button>
                )}
                {onUninstallLocalRuntime && (
                  confirmUninstallAi ? (
                    <button
                      type="button"
                      data-testid="confirm-uninstall-local-ai-button"
                      disabled={uninstallBusy}
                      onClick={() => void handleUninstallLocalAi()}
                      className="inline-flex items-center gap-1.5 rounded-lg bg-rose-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-rose-500 disabled:opacity-50"
                    >
                      <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                      {t("history.confirmUninstallLocalAi")}
                    </button>
                  ) : (
                    <button
                      type="button"
                      data-testid="uninstall-local-ai-button"
                      disabled={bundleBusy || uninstallBusy}
                      onClick={() => setConfirmUninstallAi(true)}
                      className="inline-flex items-center gap-1.5 rounded-lg border border-rose-300 bg-white px-3 py-1.5 text-xs font-medium text-rose-600 hover:bg-rose-50 disabled:opacity-45 dark:border-rose-500/40 dark:bg-zinc-900 dark:text-rose-300 dark:hover:bg-rose-500/15"
                    >
                      <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                      {t("history.uninstallLocalAiButton")}
                    </button>
                  )
                )}
              </div>
            </div>
            {uninstallFeedback && (
              <p
                data-testid="uninstall-local-ai-feedback"
                className="rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-3 py-1.5 text-xs font-medium text-emerald-800 dark:text-emerald-200"
              >
                {uninstallFeedback}
              </p>
            )}
            {bundleBusy && runtimeProgress && (
              <div className="space-y-1">
                <div className="flex items-center justify-between text-[11px] text-stone-600 dark:text-zinc-300">
                  <span>{runtimeProgress.detail ?? t("history.preparingBundle")}</span>
                  <span className="font-mono">{runtimeProgress.percent}%</span>
                </div>
                <div className="h-1.5 w-full overflow-hidden rounded-full bg-stone-200 dark:bg-zinc-800">
                  <div
                    className="h-full bg-gradient-to-r from-[#0A66FF] to-teal-500 transition-all duration-300"
                    style={{ width: `${runtimeProgress.percent}%` }}
                  />
                </div>
              </div>
            )}
          </div>

          {presets.length > 0 && (
            <div className="mt-4">
              <p className="text-[11px] font-semibold tracking-wide text-stone-500 uppercase dark:text-zinc-400">
                {t("history.quickPresets")}
              </p>
              <div className="mt-2 flex flex-wrap gap-2">
                {presets.map((preset) => (
                  <button
                    key={preset.id}
                    type="button"
                    onClick={() => applyPreset(preset)}
                    className="rounded-lg border border-stone-200 bg-stone-50 px-2.5 py-1.5 text-xs font-medium text-stone-700 hover:border-indigo-500 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-200"
                  >
                    {preset.name}
                  </button>
                ))}
              </div>
            </div>
          )}

          {llmFeedback && (
            <p
              data-testid="llm-connection-feedback"
              className="mt-3 rounded-xl border border-indigo-500/30 bg-indigo-500/10 px-3.5 py-2 text-xs text-indigo-700 dark:text-indigo-200"
            >
              {llmFeedback}
            </p>
          )}

          {audioReport && (
            <p
              data-testid="audio-diagnostic-feedback"
              className="mt-3 rounded-xl border border-emerald-500/30 bg-emerald-500/10 px-3.5 py-2 text-xs text-emerald-700 dark:text-emerald-200"
            >
              {audioReport.message}
            </p>
          )}

          {permissionsStatus && (
            <div
              data-testid="macos-permissions-card"
              className="mt-4 rounded-xl border border-stone-200 bg-stone-50/70 p-4 dark:border-zinc-800 dark:bg-zinc-950/60"
            >
              <p className="text-xs font-semibold text-stone-900 dark:text-zinc-100">
                {t("history.permissionsCardTitle")}
              </p>
              <p className="mt-0.5 text-[11px] text-stone-500 dark:text-zinc-400">
                {t("history.permissionsCardSubtitle")}
              </p>
              <div className="mt-3 grid gap-2 sm:grid-cols-2 lg:grid-cols-5">
                {(
                  [
                    ["microphone", t("onboarding.permMic")],
                    ["speech_recognition", t("onboarding.permSpeech")],
                    ["screen_recording", t("onboarding.permScreen")],
                    ["calendar", t("onboarding.permCalendar")],
                    ["contacts", t("onboarding.permContacts")],
                  ] as Array<[keyof MacOsPermissionsStatus, string]>
                ).map(([permKey, label]) => {
                  const granted = permissionsStatus[permKey] === "granted";
                  return (
                    <div
                      key={permKey}
                      className="flex items-center justify-between gap-2 rounded-lg border border-stone-200 bg-white px-2.5 py-2 text-[11px] dark:border-zinc-800 dark:bg-zinc-900"
                    >
                      <div className="min-w-0">
                        <p className="truncate font-medium text-stone-800 dark:text-zinc-200">
                          {label}
                        </p>
                        <span
                          className={
                            granted
                              ? "text-[10px] font-semibold text-emerald-600 dark:text-emerald-400"
                              : "text-[10px] text-amber-600 dark:text-amber-400"
                          }
                        >
                          {granted ? t("onboarding.permGranted") : t("onboarding.permPending")}
                        </span>
                      </div>
                      {!granted && onRequestPermission && (
                        <button
                          type="button"
                          onClick={() => void onRequestPermission(permKey)}
                          className="shrink-0 rounded-md bg-[#0A66FF]/10 px-2 py-1 text-[10px] font-semibold text-[#0A66FF] hover:bg-[#0A66FF]/20 dark:text-sky-300"
                        >
                          {t("onboarding.permGrantOnce")}
                        </button>
                      )}
                    </div>
                  );
                })}
              </div>
            </div>
          )}
          {audioReport && (
            <div
              data-testid="audio-diagnostic-report"
              className="mt-3 rounded-xl border border-stone-200 bg-stone-50 px-3.5 py-2.5 text-xs text-stone-700 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-300"
            >
              <p className="font-medium text-stone-900 dark:text-zinc-100">
                {audioReport.message}
              </p>
            </div>
          )}

          <form
            onSubmit={(e) => void handleSaveSettingsSubmit(e)}
            className="mt-4 grid gap-4 sm:grid-cols-2"
          >
            <div>
              <label
                htmlFor="execution-mode-select"
                className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
              >
                {t("history.executionMode")}
              </label>
              <select
                id="execution-mode-select"
                value={settingsDraft.execution_mode}
                onChange={(e) =>
                  setSettingsDraft({
                    ...settingsDraft,
                    execution_mode: e.target.value as ExecutionMode,
                  })
                }
                className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-2 text-xs text-stone-900 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
              >
                <option value="local">{t("history.modeLocal")}</option>
                <option value="cloud">{t("history.modeCloud")}</option>
                <option value="hybrid">{t("history.modeHybrid")}</option>
              </select>
            </div>

            <div>
              <label
                htmlFor="theme-select"
                className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
              >
                {t("history.uiTheme")}
              </label>
              <select
                id="theme-select"
                value={settingsDraft.theme}
                onChange={(e) =>
                  setSettingsDraft({
                    ...settingsDraft,
                    theme: e.target.value as ThemeOption,
                  })
                }
                className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-2 text-xs text-stone-900 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
              >
                <option value="dark">{t("history.themeDark")}</option>
                <option value="light">{t("history.themeLight")}</option>
                <option value="system">{t("history.themeSystem")}</option>
              </select>
            </div>

            <div>
              <label
                htmlFor="ui-language-select"
                className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
              >
                {t("history.uiLanguage")}
              </label>
              <select
                id="ui-language-select"
                value={settingsDraft.ui_language}
                onChange={(e) => {
                  const nextLang = e.target.value as UiLanguage;
                  setSettingsDraft({
                    ...settingsDraft,
                    ui_language: nextLang,
                  });
                  setLanguage(nextLang);
                }}
                className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-2 text-xs text-stone-900 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
              >
                <option value="en">{t("history.langEn")}</option>
                <option value="es">{t("history.langEs")}</option>
              </select>
            </div>

            <div>
              <label
                htmlFor="stt-language-select"
                className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
              >
                {t("history.sttLanguage")}
              </label>
              <select
                id="stt-language-select"
                aria-label={t("history.sttLanguage")}
                value={settingsDraft.stt_language ?? "auto"}
                onChange={(e) =>
                  setSettingsDraft({
                    ...settingsDraft,
                    stt_language: e.target.value,
                  })
                }
                className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-2 text-xs text-stone-900 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
              >
                <option value="auto">{t("history.sttLangAuto")}</option>
                <option value="es">{t("history.sttLangEs")}</option>
                <option value="en">{t("history.sttLangEn")}</option>
              </select>
            </div>

            <details className="sm:col-span-2 rounded-2xl border border-[#E8E6E1] bg-[#FAF9F6] p-4 dark:border-zinc-800 dark:bg-zinc-950/60">
              <summary className="cursor-pointer select-none text-xs font-semibold text-stone-800 dark:text-zinc-200">
                {t("history.advancedAiToggle")}{" "}
                <span className="ml-1 font-normal text-stone-500 dark:text-zinc-400">
                  — {t("history.advancedAiHint")}
                </span>
              </summary>
              <div className="mt-4 grid gap-4 sm:grid-cols-2">
                <div>
                  <label
                    htmlFor="local-runtime-pack-select"
                    className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    {t("history.localRuntimePack")}
                  </label>
                  <select
                    id="local-runtime-pack-select"
                    value={settingsDraft.local_runtime_pack}
                    onChange={(e) =>
                      setSettingsDraft({
                        ...settingsDraft,
                        local_runtime_pack: e.target.value,
                      })
                    }
                    className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-2 text-xs text-stone-900 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  >
                    <option value="auto">{t("history.packAuto")}</option>
                    {(activeRuntime?.available_packs ?? []).map((pack) => (
                      <option key={pack.id} value={pack.id}>
                        {pack.name}
                      </option>
                    ))}
                  </select>
                  <p className="mt-1 text-[10px] text-stone-500 dark:text-zinc-400">
                    {t("onboarding.packTiersSummary")}
                  </p>
                </div>

                <div>
                  <label
                    htmlFor="stt-model-select"
                    className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    {t("history.localWhisperModel")}
                  </label>
                  <select
                    id="stt-model-select"
                    value={settingsDraft.stt_model}
                    onChange={(e) =>
                      setSettingsDraft({
                        ...settingsDraft,
                        stt_model: e.target.value as SttModelOption,
                      })
                    }
                    className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-2 text-xs text-stone-900 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  >
                    <option value="large-v3-turbo-q5">High Accuracy (Recommended)</option>
                    <option value="small-q5">Fast & Lightweight</option>
                  </select>
                </div>

                <div>
                  <label
                    htmlFor="stt-backend-select"
                    className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    {t("history.sttBackend")}
                  </label>
                  <select
                    id="stt-backend-select"
                    value={settingsDraft.stt_backend}
                    onChange={(e) =>
                      setSettingsDraft({
                        ...settingsDraft,
                        stt_backend: e.target.value as SttBackendOption,
                      })
                    }
                    className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-2 text-xs text-stone-900 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  >
                    <option value="bundled_local">{t("history.sttBundledLocal")}</option>
                    <option value="whisper_cpp">whisper.cpp</option>
                    <option value="mlx_whisper">mlx-whisper (Apple Silicon)</option>
                    <option value="groq_whisper">Groq Whisper Turbo (Cloud)</option>
                    <option value="openai_whisper">OpenAI Whisper (Cloud)</option>
                    <option value="mock">Deterministic Mock STT</option>
                  </select>
                </div>

                <div>
                  <label
                    htmlFor="llm-backend-select"
                    className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    {t("history.llmBackend")}
                  </label>
                  <select
                    id="llm-backend-select"
                    value={settingsDraft.llm_backend}
                    onChange={(e) =>
                      setSettingsDraft({
                        ...settingsDraft,
                        llm_backend: e.target.value as LlmBackendOption,
                      })
                    }
                    className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-2 text-xs text-stone-900 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  >
                    <option value="ollama">Local Ollama</option>
                    <option value="openrouter">OpenRouter (Free / Cloud)</option>
                    <option value="llama_server">Local Built-in AI</option>
                    <option value="remote">Custom OpenAI-Compatible API</option>
                  </select>
                </div>

                <div>
                  <label
                    htmlFor="llm-model-select"
                    className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    {t("history.llmModel")}
                  </label>
                  <input
                    id="llm-model-select"
                    type="text"
                    list="helpy-llm-models"
                    value={settingsDraft.llm_model}
                    onChange={(e) =>
                      setSettingsDraft({ ...settingsDraft, llm_model: e.target.value })
                    }
                    className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-2 text-xs text-stone-900 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  />
                  <datalist id="helpy-llm-models">
                    <option value="openrouter/free" />
                    <option value="qwen2.5:7b-instruct-q4_K_M" />
                    <option value="gemma3:4b" />
                  </datalist>
                </div>

                <div>
                  <label
                    htmlFor="llm-base-url"
                    className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    {t("history.llmBaseUrl")}
                  </label>
                  <input
                    id="llm-base-url"
                    type="url"
                    value={settingsDraft.llm_base_url}
                    onChange={(e) =>
                      setSettingsDraft({ ...settingsDraft, llm_base_url: e.target.value })
                    }
                    className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-2 text-xs text-stone-900 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  />
                </div>

                <div>
                  <label
                    htmlFor="byok-key-name"
                    className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    {t("history.byokKeyName")}
                  </label>
                  <input
                    id="byok-key-name"
                    type="text"
                    value={settingsDraft.byok_secret_key ?? ""}
                    onChange={(e) =>
                      setSettingsDraft({
                        ...settingsDraft,
                        byok_secret_key: e.target.value || null,
                      })
                    }
                    placeholder="byok_api_key"
                    className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-2 text-xs text-stone-900 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  />
                </div>

                <div>
                  <label
                    htmlFor="openrouter-secret-value"
                    className="flex items-center gap-1.5 text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    <KeyRound className="h-3.5 w-3.5 text-indigo-400" aria-hidden="true" />
                    {t("history.openRouterKey")}
                  </label>
                  <input
                    id="openrouter-secret-value"
                    type="password"
                    value={openRouterKeyValue}
                    onChange={(e) => setOpenRouterKeyValue(e.target.value)}
                    placeholder="sk-or-v1-..."
                    className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-2 text-xs text-stone-900 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  />
                </div>

                <div>
                  <label
                    htmlFor="groq-secret-value"
                    className="flex items-center gap-1.5 text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    <KeyRound className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
                    {t("history.groqKey")}
                  </label>
                  <input
                    id="groq-secret-value"
                    type="password"
                    value={groqKeyValue}
                    onChange={(e) => setGroqKeyValue(e.target.value)}
                    placeholder="gsk_..."
                    className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-2 text-xs text-stone-900 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  />
                </div>

                <div className="sm:col-span-2">
                  <label
                    htmlFor="sync-api-url"
                    className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    {t("history.syncApiUrl")}
                  </label>
                  <input
                    id="sync-api-url"
                    type="url"
                    value={settingsDraft.sync_api_url ?? ""}
                    onChange={(e) =>
                      setSettingsDraft({
                        ...settingsDraft,
                        sync_api_url: e.target.value || null,
                      })
                    }
                    placeholder="http://127.0.0.1:8787"
                    className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-2 text-xs text-stone-900 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  />
                </div>

                <div className="sm:col-span-2">
                  <label
                    htmlFor="byok-secret-value"
                    className="flex items-center gap-1.5 text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    <KeyRound className="h-3.5 w-3.5 text-stone-500 dark:text-zinc-400" aria-hidden="true" />
                    {t("history.byokSecretLabel")}
                  </label>
                  <input
                    id="byok-secret-value"
                    type="password"
                    value={byokSecretValue}
                    onChange={(e) => setByokSecretValue(e.target.value)}
                    placeholder="Saved safely in macOS Keychain"
                    className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-2 text-xs text-stone-900 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  />
                </div>
              </div>
            </details>

            <div className="sm:col-span-2">
              <label
                htmlFor="custom-vocab-input"
                className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
              >
                {t("history.customVocab")}
              </label>
              <input
                id="custom-vocab-input"
                type="text"
                value={settingsDraft.custom_vocabulary ?? ""}
                onChange={(e) =>
                  setSettingsDraft({
                    ...settingsDraft,
                    custom_vocabulary: e.target.value || null,
                  })
                }
                placeholder="Helpy, EventKit, OpenRouter, Silero"
                className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-2 text-xs text-stone-900 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
              />
            </div>

            <div className="flex flex-wrap items-center justify-between gap-3 sm:col-span-2">
              <div className="flex flex-wrap items-center gap-4">
                <label className="inline-flex cursor-pointer items-center gap-2 text-xs text-stone-700 dark:text-zinc-300">
                  <input
                    type="checkbox"
                    checked={settingsDraft.auto_dispatch_enabled}
                    onChange={(e) =>
                      setSettingsDraft({
                        ...settingsDraft,
                        auto_dispatch_enabled: e.target.checked,
                      })
                    }
                    className="h-4 w-4 rounded border-stone-300 dark:border-zinc-700"
                  />
                  {t("history.autoDispatch")}
                </label>

                <label className="inline-flex cursor-pointer items-center gap-2 text-xs text-stone-700 dark:text-zinc-300">
                  <input
                    type="checkbox"
                    checked={settingsDraft.call_detector_enabled}
                    onChange={(e) =>
                      setSettingsDraft({
                        ...settingsDraft,
                        call_detector_enabled: e.target.checked,
                      })
                    }
                    className="h-4 w-4 rounded border-stone-300 dark:border-zinc-700"
                  />
                  {t("history.callDetector")}
                </label>

                <label className="inline-flex cursor-pointer items-center gap-2 text-xs text-stone-700 dark:text-zinc-300">
                  <input
                    type="checkbox"
                    checked={settingsDraft.calendar_sync_enabled}
                    onChange={(e) =>
                      setSettingsDraft({
                        ...settingsDraft,
                        calendar_sync_enabled: e.target.checked,
                      })
                    }
                    className="h-4 w-4 rounded border-stone-300 dark:border-zinc-700"
                  />
                  {t("history.calendarSync")}
                </label>

                <label className="inline-flex cursor-pointer items-center gap-2 text-xs text-stone-700 dark:text-zinc-300">
                  <input
                    type="checkbox"
                    checked={settingsDraft.low_impact_mode}
                    onChange={(e) =>
                      setSettingsDraft({
                        ...settingsDraft,
                        low_impact_mode: e.target.checked,
                      })
                    }
                    className="h-4 w-4 rounded border-stone-300 dark:border-zinc-700"
                  />
                  {t("history.lowImpactMode")}
                </label>
              </div>

              <button
                type="submit"
                className="rounded-lg bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500"
              >
                {t("history.saveSettings")}
              </button>
            </div>
          </form>

          {settingsFeedback && (
            <p className="mt-3 text-xs font-medium text-emerald-600 dark:text-emerald-400">
              {settingsFeedback}
            </p>
          )}

          {onFactoryReset && (
            <div className="mt-5 rounded-xl border border-rose-500/30 bg-rose-500/5 p-4">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                  <p className="text-xs font-semibold text-rose-700 dark:text-rose-300">
                    {t("history.resetTitle")}
                  </p>
                  <p className="mt-0.5 text-[11px] text-stone-600 dark:text-zinc-400">
                    {t("history.resetDesc")}
                  </p>
                </div>
                {confirmReset ? (
                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      disabled={resetBusy}
                      onClick={() => {
                        setResetBusy(true);
                        void onFactoryReset().finally(() => {
                          setResetBusy(false);
                          setConfirmReset(false);
                        });
                      }}
                      className="inline-flex items-center gap-1.5 rounded-lg bg-rose-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-rose-500 disabled:opacity-50"
                    >
                      <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                      {resetBusy ? t("history.resetting") : t("history.confirmReset")}
                    </button>
                    <button
                      type="button"
                      disabled={resetBusy}
                      onClick={() => setConfirmReset(false)}
                      className="rounded-lg border border-stone-300 px-3 py-1.5 text-xs font-medium text-stone-700 hover:bg-stone-100 dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-zinc-800"
                    >
                      {t("history.cancelReset")}
                    </button>
                  </div>
                ) : (
                  <button
                    type="button"
                    onClick={() => setConfirmReset(true)}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-rose-500/40 px-3 py-1.5 text-xs font-semibold text-rose-700 hover:bg-rose-500/10 dark:text-rose-300"
                  >
                    <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                    {t("history.resetButton")}
                  </button>
                )}
              </div>
            </div>
          )}
        </section>
      )}

      {showSection("connectors") && (
        <section className="space-y-6 rounded-3xl border border-[#E8E6E1] bg-white p-6 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/80">
          <div className="flex items-center gap-2.5">
            <div className="flex h-9 w-9 items-center justify-center rounded-2xl bg-[#0A66FF]/10 text-[#0A66FF]">
              <Plug className="h-4 w-4" aria-hidden="true" />
            </div>
            <div>
              <h2 className="text-base font-semibold text-[#181613] dark:text-zinc-100">
                {t("history.connectorsTitle")}
              </h2>
              <p className="text-xs text-stone-500 dark:text-zinc-400">
                {t("history.visualHubSubtitle")}
              </p>
            </div>
          </div>

          {/* Visual 1-Click Connector Hub */}
          <div data-testid="visual-connector-hub" className="space-y-3">
            <p className="text-xs font-semibold tracking-wide text-stone-500 uppercase dark:text-zinc-400">
              {t("history.visualHubTitle")}
            </p>
            <div className="grid gap-4 md:grid-cols-2">
              {/* Slack Visual Card */}
              {(() => {
                const slackConnected = connectors.some(
                  (c) =>
                    c.enabled &&
                    (c.connector_type === "slack_webhook" ||
                      c.id === "conn-slack-team")
                );
                return (
                  <div className="flex flex-col justify-between rounded-2xl border border-[#E8E6E1] bg-[#FAF9F6] p-5 transition hover:border-[#4A154B]/40 dark:border-zinc-800 dark:bg-zinc-950/60">
                    <div>
                      <div className="flex items-center justify-between gap-2">
                        <div className="flex items-center gap-2.5">
                          <span className="flex h-9 w-9 items-center justify-center rounded-xl bg-[#4A154B] text-white shadow-xs">
                            <Hash className="h-4 w-4" aria-hidden="true" />
                          </span>
                          <div>
                            <h3 className="text-sm font-semibold text-[#181613] dark:text-zinc-100">
                              Slack
                            </h3>
                            <p className="text-[11px] text-stone-500 dark:text-zinc-400">
                              {t("history.slackDesc")}
                            </p>
                          </div>
                        </div>
                        <span
                          className={`inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-[11px] font-semibold ${
                            slackConnected
                              ? "bg-emerald-500/15 text-emerald-700 dark:text-emerald-300"
                              : "bg-stone-200/80 text-stone-600 dark:bg-zinc-800 dark:text-zinc-400"
                          }`}
                        >
                          {slackConnected && <Check className="h-3 w-3" aria-hidden="true" />}
                          {slackConnected
                            ? t("history.connectedBadge")
                            : t("history.notConnectedBadge")}
                        </span>
                      </div>

                      <div className="mt-4">
                        <label
                          htmlFor="visual-slack-webhook"
                          className="block text-[11px] font-medium text-stone-600 dark:text-zinc-300"
                        >
                          Slack {t("history.webhookUrlLabel")}
                        </label>
                        <input
                          id="visual-slack-webhook"
                          type="url"
                          value={slackWebhookUrl}
                          onChange={(e) => setSlackWebhookUrl(e.target.value)}
                          placeholder="https://hooks.slack.com/services/..."
                          className="mt-1 w-full rounded-xl border border-[#E8E6E1] bg-white px-3 py-2 text-xs text-[#181613] focus:border-[#0A66FF] focus:outline-none dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
                        />
                      </div>
                    </div>

                    <button
                      type="button"
                      data-testid="visual-connect-slack"
                      disabled={visualBusyId === "slack"}
                      onClick={() => void handleVisualConnect("slack")}
                      className="mt-4 inline-flex w-fit items-center gap-1.5 rounded-full bg-[#181613] px-4 py-2 text-xs font-semibold text-white transition hover:bg-stone-800 disabled:opacity-50 dark:bg-[#0A66FF] dark:hover:bg-blue-600"
                    >
                      {slackConnected
                        ? t("history.updateConnectionButton")
                        : t("history.connectButton")}{" "}
                      Slack
                    </button>
                  </div>
                );
              })()}

              {/* Microsoft Teams Visual Card */}
              {(() => {
                const teamsConnected = connectors.some(
                  (c) =>
                    c.enabled &&
                    (c.connector_type === "teams_webhook" ||
                      c.id === "conn-teams-channel")
                );
                return (
                  <div className="flex flex-col justify-between rounded-2xl border border-[#E8E6E1] bg-[#FAF9F6] p-5 transition hover:border-[#5B5FC7]/40 dark:border-zinc-800 dark:bg-zinc-950/60">
                    <div>
                      <div className="flex items-center justify-between gap-2">
                        <div className="flex items-center gap-2.5">
                          <span className="flex h-9 w-9 items-center justify-center rounded-xl bg-[#5B5FC7] text-white shadow-xs">
                            <MessageSquare className="h-4 w-4" aria-hidden="true" />
                          </span>
                          <div>
                            <h3 className="text-sm font-semibold text-[#181613] dark:text-zinc-100">
                              Microsoft Teams
                            </h3>
                            <p className="text-[11px] text-stone-500 dark:text-zinc-400">
                              {t("history.teamsDesc")}
                            </p>
                          </div>
                        </div>
                        <span
                          className={`inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-[11px] font-semibold ${
                            teamsConnected
                              ? "bg-emerald-500/15 text-emerald-700 dark:text-emerald-300"
                              : "bg-stone-200/80 text-stone-600 dark:bg-zinc-800 dark:text-zinc-400"
                          }`}
                        >
                          {teamsConnected && <Check className="h-3 w-3" aria-hidden="true" />}
                          {teamsConnected
                            ? t("history.connectedBadge")
                            : t("history.notConnectedBadge")}
                        </span>
                      </div>

                      <div className="mt-4">
                        <label
                          htmlFor="visual-teams-webhook"
                          className="block text-[11px] font-medium text-stone-600 dark:text-zinc-300"
                        >
                          Teams {t("history.webhookUrlLabel")}
                        </label>
                        <input
                          id="visual-teams-webhook"
                          type="url"
                          value={teamsWebhookUrl}
                          onChange={(e) => setTeamsWebhookUrl(e.target.value)}
                          placeholder="https://outlook.office.com/webhook/..."
                          className="mt-1 w-full rounded-xl border border-[#E8E6E1] bg-white px-3 py-2 text-xs text-[#181613] focus:border-[#0A66FF] focus:outline-none dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
                        />
                      </div>
                    </div>

                    <button
                      type="button"
                      data-testid="visual-connect-teams"
                      disabled={visualBusyId === "teams"}
                      onClick={() => void handleVisualConnect("teams")}
                      className="mt-4 inline-flex w-fit items-center gap-1.5 rounded-full bg-[#181613] px-4 py-2 text-xs font-semibold text-white transition hover:bg-stone-800 disabled:opacity-50 dark:bg-[#0A66FF] dark:hover:bg-blue-600"
                    >
                      {teamsConnected
                        ? t("history.updateConnectionButton")
                        : t("history.connectButton")}{" "}
                      Teams
                    </button>
                  </div>
                );
              })()}

              {/* Gmail Visual Card */}
              {(() => {
                const gmailConnected = connectors.some(
                  (c) =>
                    c.enabled &&
                    (c.id === "conn-gmail-smtp" ||
                      (c.connector_type === "smtp" &&
                        c.name.toLowerCase().includes("gmail")))
                );
                return (
                  <div className="flex flex-col justify-between rounded-2xl border border-[#E8E6E1] bg-[#FAF9F6] p-5 transition hover:border-[#EA4335]/40 dark:border-zinc-800 dark:bg-zinc-950/60">
                    <div>
                      <div className="flex items-center justify-between gap-2">
                        <div className="flex items-center gap-2.5">
                          <span className="flex h-9 w-9 items-center justify-center rounded-xl bg-[#EA4335] text-white shadow-xs">
                            <Mail className="h-4 w-4" aria-hidden="true" />
                          </span>
                          <div>
                            <h3 className="text-sm font-semibold text-[#181613] dark:text-zinc-100">
                              Gmail
                            </h3>
                            <p className="text-[11px] text-stone-500 dark:text-zinc-400">
                              {t("history.gmailDesc")}
                            </p>
                          </div>
                        </div>
                        <span
                          className={`inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-[11px] font-semibold ${
                            gmailConnected
                              ? "bg-emerald-500/15 text-emerald-700 dark:text-emerald-300"
                              : "bg-stone-200/80 text-stone-600 dark:bg-zinc-800 dark:text-zinc-400"
                          }`}
                        >
                          {gmailConnected && <Check className="h-3 w-3" aria-hidden="true" />}
                          {gmailConnected
                            ? t("history.connectedBadge")
                            : t("history.notConnectedBadge")}
                        </span>
                      </div>

                      <div className="mt-4 grid gap-2.5 sm:grid-cols-2">
                        <div>
                          <label
                            htmlFor="visual-gmail-email"
                            className="block text-[11px] font-medium text-stone-600 dark:text-zinc-300"
                          >
                            Gmail {t("history.emailLabel")}
                          </label>
                          <input
                            id="visual-gmail-email"
                            type="email"
                            value={gmailEmail}
                            onChange={(e) => setGmailEmail(e.target.value)}
                            placeholder="you@gmail.com"
                            className="mt-1 w-full rounded-xl border border-[#E8E6E1] bg-white px-3 py-2 text-xs text-[#181613] focus:border-[#0A66FF] focus:outline-none dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
                          />
                        </div>
                        <div>
                          <label
                            htmlFor="visual-gmail-password"
                            className="block text-[11px] font-medium text-stone-600 dark:text-zinc-300"
                          >
                            Gmail {t("history.appPasswordLabel")}
                          </label>
                          <input
                            id="visual-gmail-password"
                            type="password"
                            value={gmailAppPassword}
                            onChange={(e) => setGmailAppPassword(e.target.value)}
                            placeholder="xxxx xxxx xxxx xxxx"
                            className="mt-1 w-full rounded-xl border border-[#E8E6E1] bg-white px-3 py-2 text-xs text-[#181613] focus:border-[#0A66FF] focus:outline-none dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
                          />
                        </div>
                      </div>
                    </div>

                    <button
                      type="button"
                      data-testid="visual-connect-gmail"
                      disabled={visualBusyId === "gmail"}
                      onClick={() => void handleVisualConnect("gmail")}
                      className="mt-4 inline-flex w-fit items-center gap-1.5 rounded-full bg-[#181613] px-4 py-2 text-xs font-semibold text-white transition hover:bg-stone-800 disabled:opacity-50 dark:bg-[#0A66FF] dark:hover:bg-blue-600"
                    >
                      {gmailConnected
                        ? t("history.updateConnectionButton")
                        : t("history.connectButton")}{" "}
                      Gmail
                    </button>
                  </div>
                );
              })()}

              {/* Outlook Visual Card */}
              {(() => {
                const outlookConnected = connectors.some(
                  (c) =>
                    c.enabled &&
                    (c.id === "conn-outlook-smtp" ||
                      (c.connector_type === "smtp" &&
                        c.name.toLowerCase().includes("outlook")))
                );
                return (
                  <div className="flex flex-col justify-between rounded-2xl border border-[#E8E6E1] bg-[#FAF9F6] p-5 transition hover:border-[#0078D4]/40 dark:border-zinc-800 dark:bg-zinc-950/60">
                    <div>
                      <div className="flex items-center justify-between gap-2">
                        <div className="flex items-center gap-2.5">
                          <span className="flex h-9 w-9 items-center justify-center rounded-xl bg-[#0078D4] text-white shadow-xs">
                            <Mail className="h-4 w-4" aria-hidden="true" />
                          </span>
                          <div>
                            <h3 className="text-sm font-semibold text-[#181613] dark:text-zinc-100">
                              Outlook
                            </h3>
                            <p className="text-[11px] text-stone-500 dark:text-zinc-400">
                              {t("history.outlookDesc")}
                            </p>
                          </div>
                        </div>
                        <span
                          className={`inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-[11px] font-semibold ${
                            outlookConnected
                              ? "bg-emerald-500/15 text-emerald-700 dark:text-emerald-300"
                              : "bg-stone-200/80 text-stone-600 dark:bg-zinc-800 dark:text-zinc-400"
                          }`}
                        >
                          {outlookConnected && <Check className="h-3 w-3" aria-hidden="true" />}
                          {outlookConnected
                            ? t("history.connectedBadge")
                            : t("history.notConnectedBadge")}
                        </span>
                      </div>

                      <div className="mt-4 grid gap-2.5 sm:grid-cols-2">
                        <div>
                          <label
                            htmlFor="visual-outlook-email"
                            className="block text-[11px] font-medium text-stone-600 dark:text-zinc-300"
                          >
                            Outlook {t("history.emailLabel")}
                          </label>
                          <input
                            id="visual-outlook-email"
                            type="email"
                            value={outlookEmail}
                            onChange={(e) => setOutlookEmail(e.target.value)}
                            placeholder="you@company.com"
                            className="mt-1 w-full rounded-xl border border-[#E8E6E1] bg-white px-3 py-2 text-xs text-[#181613] focus:border-[#0A66FF] focus:outline-none dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
                          />
                        </div>
                        <div>
                          <label
                            htmlFor="visual-outlook-password"
                            className="block text-[11px] font-medium text-stone-600 dark:text-zinc-300"
                          >
                            Outlook {t("history.appPasswordLabel")}
                          </label>
                          <input
                            id="visual-outlook-password"
                            type="password"
                            value={outlookAppPassword}
                            onChange={(e) => setOutlookAppPassword(e.target.value)}
                            placeholder="App password"
                            className="mt-1 w-full rounded-xl border border-[#E8E6E1] bg-white px-3 py-2 text-xs text-[#181613] focus:border-[#0A66FF] focus:outline-none dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
                          />
                        </div>
                      </div>
                    </div>

                    <button
                      type="button"
                      data-testid="visual-connect-outlook"
                      disabled={visualBusyId === "outlook"}
                      onClick={() => void handleVisualConnect("outlook")}
                      className="mt-4 inline-flex w-fit items-center gap-1.5 rounded-full bg-[#181613] px-4 py-2 text-xs font-semibold text-white transition hover:bg-stone-800 disabled:opacity-50 dark:bg-[#0A66FF] dark:hover:bg-blue-600"
                    >
                      {outlookConnected
                        ? t("history.updateConnectionButton")
                        : t("history.connectButton")}{" "}
                      Outlook
                    </button>
                  </div>
                );
              })()}
            </div>
          </div>

          <details className="rounded-2xl border border-[#E8E6E1] bg-[#FAF9F6] p-4 dark:border-zinc-800 dark:bg-zinc-950/60">
            <summary className="cursor-pointer select-none text-xs font-semibold text-stone-800 dark:text-zinc-200">
              {t("history.customConnectorsToggle")}
            </summary>

            <ul className="mt-3 divide-y divide-stone-100 dark:divide-zinc-800">
              {connectors.map((c) => (
                <li
                  key={c.id}
                  className="flex flex-wrap items-center justify-between gap-3 py-2.5"
                >
                  <div>
                    <p className="text-sm font-medium text-stone-900 dark:text-zinc-100">
                      {c.name}
                    </p>
                  </div>
                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      onClick={() => void handleTestConnector(c.id)}
                      className="rounded-lg border border-stone-300 px-2.5 py-1.5 text-xs font-medium text-stone-700 hover:bg-stone-50 dark:border-zinc-700 dark:text-zinc-200 dark:hover:bg-zinc-800"
                    >
                      {t("history.testConnection")}
                    </button>
                    <button
                      type="button"
                      aria-label={`Delete ${c.name}`}
                      onClick={() => void onDeleteConnector(c.id)}
                      className="rounded-lg border border-stone-200 p-1.5 text-stone-500 hover:bg-red-50 hover:text-red-600 dark:border-zinc-700 dark:text-zinc-400 dark:hover:bg-red-500/10 dark:hover:text-red-400"
                    >
                      <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                    </button>
                  </div>
                </li>
              ))}
            </ul>

            {connectorFeedback && (
              <p
                data-testid="connector-feedback"
                className="mt-3 rounded-lg bg-stone-100 px-3 py-2 text-xs text-stone-700 dark:bg-zinc-800 dark:text-zinc-200"
              >
                {connectorFeedback}
              </p>
            )}

            <div className="mt-4 border-t border-stone-100 pt-4 dark:border-zinc-800">
              <p className="text-[11px] font-semibold tracking-wide text-stone-500 uppercase dark:text-zinc-400">
                {t("history.quickPresetsLabel")}
              </p>
              <div className="mt-2 flex flex-wrap gap-2">
                {QUICK_CONNECTOR_PRESETS.map((preset) => (
                  <button
                    key={preset.id}
                    type="button"
                    onClick={() => {
                      setConnId(preset.id);
                      setConnType(preset.type);
                      setConnName(preset.name);
                      setConnConfigJson(CONNECTOR_CONFIG_TEMPLATES[preset.type] ?? "{}");
                      setConnSecretKey(preset.secretKey);
                    }}
                    className="rounded-lg border border-stone-200 bg-white px-2.5 py-1 text-xs font-medium text-stone-700 hover:bg-stone-100 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-200 dark:hover:bg-zinc-800"
                  >
                    {t(preset.labelKey)}
                  </button>
                ))}
              </div>
            </div>

            <form
              onSubmit={(e) => void handleSaveConnectorSubmit(e)}
              className="mt-4 grid gap-3 sm:grid-cols-3"
            >
              <div>
                <label
                  htmlFor="conn-id"
                  className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
                >
                  {t("history.connectorId")}
                </label>
                <input
                  id="conn-id"
                  type="text"
                  value={connId}
                  onChange={(e) => setConnId(e.target.value)}
                  className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-1.5 text-xs dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                />
              </div>
              <div>
                <label
                  htmlFor="conn-type"
                  className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
                >
                  {t("history.connectorType")}
                </label>
                <select
                  id="conn-type"
                  value={connType}
                  onChange={(e) => {
                    const nextType = e.target.value;
                    setConnType(nextType);
                    setConnConfigJson(CONNECTOR_CONFIG_TEMPLATES[nextType] ?? "{}");
                  }}
                  className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-1.5 text-xs dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                >
                  <option value="markdown">markdown</option>
                  <option value="slack_webhook">slack_webhook</option>
                  <option value="telegram">telegram</option>
                  <option value="teams_webhook">teams_webhook</option>
                  <option value="smtp">smtp</option>
                  <option value="email_draft">email_draft</option>
                  <option value="webhook">webhook</option>
                  <option value="whatsapp">whatsapp</option>
                  <option value="linear">linear</option>
                  <option value="jira">jira</option>
                </select>
              </div>
              <div>
                <label
                  htmlFor="conn-name"
                  className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
                >
                  {t("history.displayName")}
                </label>
                <input
                  id="conn-name"
                  type="text"
                  value={connName}
                  onChange={(e) => setConnName(e.target.value)}
                  className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-1.5 text-xs dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                />
              </div>

              <div className="sm:col-span-3">
                <label
                  htmlFor="conn-config-json"
                  className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
                >
                  {t("history.configJson")}
                </label>
                <textarea
                  id="conn-config-json"
                  rows={3}
                  value={connConfigJson}
                  onChange={(e) => setConnConfigJson(e.target.value)}
                  className="mt-1 w-full rounded-lg border border-stone-200 bg-white p-2.5 font-mono text-xs dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                />
              </div>

              <div>
                <label
                  htmlFor="conn-secret-key"
                  className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
                >
                  {t("history.secretKeyOpt")}
                </label>
                <input
                  id="conn-secret-key"
                  type="text"
                  value={connSecretKey}
                  onChange={(e) => setConnSecretKey(e.target.value)}
                  placeholder="e.g. telegram_bot_token"
                  className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-1.5 text-xs dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                />
              </div>
              <div className="sm:col-span-2">
                <label
                  htmlFor="conn-secret-val"
                  className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
                >
                  {t("history.secretValOpt")}
                </label>
                <input
                  id="conn-secret-val"
                  type="password"
                  value={connSecretValue}
                  onChange={(e) => setConnSecretValue(e.target.value)}
                  placeholder="Secret token or password"
                  className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-1.5 text-xs dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                />
              </div>

              <div className="flex items-center justify-between sm:col-span-3">
                <label className="inline-flex cursor-pointer items-center gap-2 text-xs text-stone-700 dark:text-zinc-300">
                  <input
                    type="checkbox"
                    checked={connAutoDispatch}
                    onChange={(e) => setConnAutoDispatch(e.target.checked)}
                    className="h-4 w-4 rounded border-stone-300 dark:border-zinc-700"
                  />
                  {t("history.autoDispatchHelp")}
                </label>
                <button
                  type="submit"
                  className="rounded-lg bg-indigo-600 px-3.5 py-2 text-xs font-semibold text-white hover:bg-indigo-500"
                >
                  {t("history.saveConnector")}
                </button>
              </div>
            </form>
          </details>
        </section>
      )}
    </div>
  );
}
