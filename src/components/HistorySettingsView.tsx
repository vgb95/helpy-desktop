import { useEffect, useState } from "react";
import {
  AudioLines,
  KeyRound,
  Plug,
  Search,
  Trash2,
} from "lucide-react";
import type {
  AppSettings,
  AudioDiagnosticReport,
  Connector,
  LlmBackendOption,
  Meeting,
  MeetingSearchResult,
  SttBackendOption,
  SttModelOption,
} from "../types";

interface HistorySettingsViewProps {
  meetings: Meeting[];
  connectors: Connector[];
  settings: AppSettings;
  onSelectMeeting: (meetingId: string) => void;
  onSearchMeetings: (query: string) => Promise<MeetingSearchResult[]>;
  onSaveSettings: (settings: AppSettings) => Promise<void>;
  onSaveSecret: (key: string, value: string) => Promise<void>;
  onSaveConnector: (connector: Connector) => Promise<void>;
  onDeleteConnector: (connectorId: string) => Promise<void>;
  onTestConnector: (connectorId: string) => Promise<string>;
  onTestAudio: () => Promise<AudioDiagnosticReport>;
}

const CONNECTOR_CONFIG_TEMPLATES: Record<string, string> = {
  markdown: JSON.stringify({ output_dir: "~/Documents/HelpyNotes" }, null, 2),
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
};

export function HistorySettingsView({
  meetings,
  connectors,
  settings,
  onSelectMeeting,
  onSearchMeetings,
  onSaveSettings,
  onSaveSecret,
  onSaveConnector,
  onDeleteConnector,
  onTestConnector,
  onTestAudio,
}: HistorySettingsViewProps) {
  const [searchQuery, setSearchQuery] = useState("");
  const [searchHits, setSearchHits] = useState<MeetingSearchResult[] | null>(null);

  const [settingsDraft, setSettingsDraft] = useState<AppSettings>(settings);
  const [byokSecretValue, setByokSecretValue] = useState("");
  const [settingsFeedback, setSettingsFeedback] = useState<string | null>(null);

  const [audioReport, setAudioReport] = useState<AudioDiagnosticReport | null>(null);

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

  useEffect(() => {
    setSettingsDraft(settings);
  }, [settings]);

  const handleSearchChange = async (value: string) => {
    setSearchQuery(value);
    if (!value.trim()) {
      setSearchHits(null);
      return;
    }
    const hits = await onSearchMeetings(value);
    setSearchHits(hits);
  };

  const handleSaveSettingsSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setSettingsFeedback(null);
    await onSaveSettings(settingsDraft);

    if (byokSecretValue.trim()) {
      const secretKey = settingsDraft.byok_secret_key?.trim() || "byok_api_key";
      await onSaveSecret(secretKey, byokSecretValue.trim());
      if (!settingsDraft.byok_secret_key?.trim()) {
        await onSaveSettings({ ...settingsDraft, byok_secret_key: secretKey });
      }
      setByokSecretValue("");
      setSettingsFeedback("Settings saved and BYOK key stored in OS Keychain.");
      return;
    }

    setSettingsFeedback("Settings saved locally.");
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

  const handleTestAudio = async () => {
    const report = await onTestAudio();
    setAudioReport(report);
  };

  const displayedMeetings = searchHits
    ? searchHits.map((hit) => ({
        meeting: hit.meeting,
        snippet: hit.snippet,
      }))
    : meetings.map((m) => ({ meeting: m, snippet: m.manual_notes }));

  return (
    <div className="space-y-6">
      <section className="rounded-2xl border border-stone-200 bg-white p-5 shadow-xs">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <h2 className="text-base font-semibold text-stone-900">
            Meeting History (FTS5 Search)
          </h2>
          <div className="relative w-full sm:w-80">
            <Search
              className="pointer-events-none absolute top-2.5 left-3 h-4 w-4 text-stone-400"
              aria-hidden="true"
            />
            <input
              type="search"
              aria-label="Search meetings"
              value={searchQuery}
              onChange={(e) => void handleSearchChange(e.target.value)}
              placeholder="Search titles, notes, insights, transcripts..."
              className="w-full rounded-lg border border-stone-200 bg-stone-50 py-2 pr-3 pl-9 text-xs text-stone-900 placeholder:text-stone-400 focus:border-stone-400 focus:bg-white focus:outline-none"
            />
          </div>
        </div>

        <ul className="mt-4 divide-y divide-stone-100">
          {displayedMeetings.length === 0 ? (
            <li className="py-4 text-sm text-stone-500">No matching meetings found.</li>
          ) : (
            displayedMeetings.map(({ meeting, snippet }) => (
              <li key={meeting.id} className="py-3">
                <button
                  type="button"
                  onClick={() => onSelectMeeting(meeting.id)}
                  className="flex w-full items-start justify-between gap-3 rounded-lg p-2 text-left hover:bg-stone-50"
                >
                  <div className="min-w-0 flex-1">
                    <p className="truncate text-sm font-medium text-stone-900">
                      {meeting.title || "Untitled Meeting"}
                    </p>
                    {snippet && (
                      <p className="mt-0.5 truncate text-xs text-stone-500">
                        {snippet}
                      </p>
                    )}
                  </div>
                  <span className="shrink-0 rounded-full bg-stone-100 px-2.5 py-0.5 text-[11px] font-medium text-stone-700">
                    {meeting.status}
                  </span>
                </button>
              </li>
            ))
          )}
        </ul>
      </section>

      <section className="rounded-2xl border border-stone-200 bg-white p-5 shadow-xs">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="text-base font-semibold text-stone-900">
              Local AI &amp; Audio Settings
            </h2>
            <p className="text-xs text-stone-500">
              Non-sensitive config persists in SQLite; API keys go straight to OS Keychain.
            </p>
          </div>
          <button
            type="button"
            onClick={() => void handleTestAudio()}
            className="inline-flex items-center gap-1.5 rounded-lg border border-stone-300 bg-white px-3 py-1.5 text-xs font-medium text-stone-800 hover:bg-stone-50"
          >
            <AudioLines className="h-3.5 w-3.5 text-stone-600" aria-hidden="true" />
            Test Audio
          </button>
        </div>

        {audioReport && (
          <div
            data-testid="audio-diagnostic-report"
            className="mt-3 rounded-xl border border-stone-200 bg-stone-50 px-3.5 py-2.5 text-xs text-stone-700"
          >
            <p className="font-medium text-stone-900">{audioReport.message}</p>
            <p className="mt-0.5 font-mono text-[11px] text-stone-500">
              Mic RMS: {audioReport.levels.mic_rms.toFixed(3)} · System RMS:{" "}
              {audioReport.levels.system_rms.toFixed(3)} · Fixture:{" "}
              {audioReport.fixture_available ? "ready" : "missing"}
            </p>
          </div>
        )}

        <form onSubmit={(e) => void handleSaveSettingsSubmit(e)} className="mt-4 grid gap-4 sm:grid-cols-2">
          <div>
            <label htmlFor="stt-model-select" className="block text-xs font-medium text-stone-700">
              Local Whisper Model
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
              className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-2 text-xs text-stone-900"
            >
              <option value="large-v3-turbo-q5">large-v3-turbo-q5 (Recommended)</option>
              <option value="small-q5">small-q5 (Lightweight)</option>
            </select>
          </div>

          <div>
            <label htmlFor="stt-backend-select" className="block text-xs font-medium text-stone-700">
              STT Backend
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
              className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-2 text-xs text-stone-900"
            >
              <option value="whisper_cpp">whisper.cpp</option>
              <option value="mlx_whisper">mlx-whisper (Apple Silicon)</option>
              <option value="mock">Deterministic Mock STT</option>
            </select>
          </div>

          <div>
            <label htmlFor="llm-backend-select" className="block text-xs font-medium text-stone-700">
              LLM Backend (Lazy post-Stop)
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
              className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-2 text-xs text-stone-900"
            >
              <option value="ollama">Ollama (keep_alive=&quot;0&quot;)</option>
              <option value="llama_server">llama-server</option>
              <option value="remote">BYOK OpenAI-Compatible Remote</option>
            </select>
          </div>

          <div>
            <label htmlFor="llm-model-select" className="block text-xs font-medium text-stone-700">
              LLM Model
            </label>
            <input
              id="llm-model-select"
              type="text"
              list="helpy-llm-models"
              value={settingsDraft.llm_model}
              onChange={(e) =>
                setSettingsDraft({ ...settingsDraft, llm_model: e.target.value })
              }
              className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-2 text-xs text-stone-900"
            />
            <datalist id="helpy-llm-models">
              <option value="qwen2.5:7b-instruct-q4_K_M" />
              <option value="gemma3:4b" />
            </datalist>
          </div>

          <div>
            <label htmlFor="llm-base-url" className="block text-xs font-medium text-stone-700">
              LLM Base URL
            </label>
            <input
              id="llm-base-url"
              type="url"
              value={settingsDraft.llm_base_url}
              onChange={(e) =>
                setSettingsDraft({ ...settingsDraft, llm_base_url: e.target.value })
              }
              className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-2 text-xs text-stone-900"
            />
          </div>

          <div>
            <label htmlFor="byok-key-name" className="block text-xs font-medium text-stone-700">
              BYOK Keychain Key Name (Optional)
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
              className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-2 text-xs text-stone-900"
            />
          </div>

          <div className="sm:col-span-2">
            <label htmlFor="byok-secret-value" className="flex items-center gap-1.5 text-xs font-medium text-stone-700">
              <KeyRound className="h-3.5 w-3.5 text-stone-500" aria-hidden="true" />
              BYOK API Key Secret (Stored only in OS Keychain)
            </label>
            <input
              id="byok-secret-value"
              type="password"
              value={byokSecretValue}
              onChange={(e) => setByokSecretValue(e.target.value)}
              placeholder="Enter secret token to store in Keychain (never written to SQLite)"
              className="mt-1 w-full rounded-lg border border-stone-200 bg-white px-3 py-2 text-xs text-stone-900"
            />
          </div>

          <div className="flex items-center justify-between sm:col-span-2">
            <label className="inline-flex cursor-pointer items-center gap-2 text-xs text-stone-700">
              <input
                type="checkbox"
                checked={settingsDraft.auto_dispatch_enabled}
                onChange={(e) =>
                  setSettingsDraft({
                    ...settingsDraft,
                    auto_dispatch_enabled: e.target.checked,
                  })
                }
                className="h-4 w-4 rounded border-stone-300"
              />
              Enable auto-dispatch for connectors marked auto_dispatch
            </label>

            <button
              type="submit"
              className="rounded-lg bg-stone-900 px-4 py-2 text-xs font-semibold text-white hover:bg-stone-800"
            >
              Save Settings
            </button>
          </div>
        </form>

        {settingsFeedback && (
          <p className="mt-3 text-xs font-medium text-emerald-700">{settingsFeedback}</p>
        )}
      </section>

      <section className="rounded-2xl border border-stone-200 bg-white p-5 shadow-xs">
        <div className="flex items-center gap-2">
          <Plug className="h-4 w-4 text-stone-600" aria-hidden="true" />
          <h2 className="text-base font-semibold text-stone-900">
            Delivery Connectors
          </h2>
        </div>

        <ul className="mt-3 divide-y divide-stone-100">
          {connectors.map((c) => (
            <li
              key={c.id}
              className="flex flex-wrap items-center justify-between gap-3 py-2.5"
            >
              <div>
                <p className="text-sm font-medium text-stone-900">
                  {c.name}{" "}
                  <span className="ml-1 rounded bg-stone-100 px-1.5 py-0.5 font-mono text-[11px] text-stone-600">
                    {c.connector_type}
                  </span>
                </p>
                <p className="font-mono text-[11px] text-stone-500">{c.config_json}</p>
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => void handleTestConnector(c.id)}
                  className="rounded-lg border border-stone-300 px-2.5 py-1.5 text-xs font-medium text-stone-700 hover:bg-stone-50"
                >
                  Test Connection
                </button>
                <button
                  type="button"
                  aria-label={`Delete ${c.name}`}
                  onClick={() => void onDeleteConnector(c.id)}
                  className="rounded-lg border border-stone-200 p-1.5 text-stone-500 hover:bg-red-50 hover:text-red-600"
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
            className="mt-3 rounded-lg bg-stone-100 px-3 py-2 text-xs text-stone-700"
          >
            {connectorFeedback}
          </p>
        )}

        <form onSubmit={(e) => void handleSaveConnectorSubmit(e)} className="mt-5 grid gap-3 border-t border-stone-100 pt-4 sm:grid-cols-3">
          <div>
            <label htmlFor="conn-id" className="block text-xs font-medium text-stone-700">
              Connector ID
            </label>
            <input
              id="conn-id"
              type="text"
              value={connId}
              onChange={(e) => setConnId(e.target.value)}
              className="mt-1 w-full rounded-lg border border-stone-200 px-3 py-1.5 text-xs"
            />
          </div>
          <div>
            <label htmlFor="conn-type" className="block text-xs font-medium text-stone-700">
              Type
            </label>
            <select
              id="conn-type"
              value={connType}
              onChange={(e) => {
                const nextType = e.target.value;
                setConnType(nextType);
                setConnConfigJson(CONNECTOR_CONFIG_TEMPLATES[nextType] ?? "{}");
              }}
              className="mt-1 w-full rounded-lg border border-stone-200 px-3 py-1.5 text-xs"
            >
              <option value="markdown">markdown</option>
              <option value="telegram">telegram</option>
              <option value="teams_webhook">teams_webhook</option>
              <option value="smtp">smtp</option>
              <option value="email_draft">email_draft</option>
              <option value="webhook">webhook</option>
              <option value="whatsapp">whatsapp</option>
            </select>
          </div>
          <div>
            <label htmlFor="conn-name" className="block text-xs font-medium text-stone-700">
              Display Name
            </label>
            <input
              id="conn-name"
              type="text"
              value={connName}
              onChange={(e) => setConnName(e.target.value)}
              className="mt-1 w-full rounded-lg border border-stone-200 px-3 py-1.5 text-xs"
            />
          </div>

          <div className="sm:col-span-3">
            <label htmlFor="conn-config-json" className="block text-xs font-medium text-stone-700">
              Non-Secret Config JSON
            </label>
            <textarea
              id="conn-config-json"
              rows={3}
              value={connConfigJson}
              onChange={(e) => setConnConfigJson(e.target.value)}
              className="mt-1 w-full rounded-lg border border-stone-200 bg-stone-50 p-2.5 font-mono text-xs"
            />
          </div>

          <div>
            <label htmlFor="conn-secret-key" className="block text-xs font-medium text-stone-700">
              Keychain Secret Key (Optional)
            </label>
            <input
              id="conn-secret-key"
              type="text"
              value={connSecretKey}
              onChange={(e) => setConnSecretKey(e.target.value)}
              placeholder="e.g. telegram_bot_token"
              className="mt-1 w-full rounded-lg border border-stone-200 px-3 py-1.5 text-xs"
            />
          </div>
          <div className="sm:col-span-2">
            <label htmlFor="conn-secret-val" className="block text-xs font-medium text-stone-700">
              Keychain Secret Value (Never persisted in SQLite)
            </label>
            <input
              id="conn-secret-val"
              type="password"
              value={connSecretValue}
              onChange={(e) => setConnSecretValue(e.target.value)}
              placeholder="Secret token or password"
              className="mt-1 w-full rounded-lg border border-stone-200 px-3 py-1.5 text-xs"
            />
          </div>

          <div className="flex items-center justify-between sm:col-span-3">
            <label className="inline-flex cursor-pointer items-center gap-2 text-xs text-stone-700">
              <input
                type="checkbox"
                checked={connAutoDispatch}
                onChange={(e) => setConnAutoDispatch(e.target.checked)}
                className="h-4 w-4 rounded border-stone-300"
              />
              Auto-dispatch after Stop when READY_FOR_REVIEW
            </label>
            <button
              type="submit"
              className="rounded-lg bg-stone-900 px-3.5 py-2 text-xs font-semibold text-white hover:bg-stone-800"
            >
              Save Connector
            </button>
          </div>
        </form>
      </section>
    </div>
  );
}
