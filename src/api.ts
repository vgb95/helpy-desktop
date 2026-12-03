import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppSettings,
  AppSnapshot,
  AudioDiagnosticReport,
  AudioLevels,
  Connector,
  DispatchReceipt,
  DispatchUpdatedEvent,
  Meeting,
  MeetingDetail,
  MeetingInsights,
  MeetingSearchResult,
  TranscriptSegment,
} from "./types";

export interface HelpyClient {
  getAppSnapshot(): Promise<AppSnapshot>;
  startMeeting(title?: string | null, useFixtureAudio?: boolean): Promise<MeetingDetail>;
  stopMeeting(meetingId?: string | null): Promise<MeetingDetail>;
  retryMeeting(meetingId: string): Promise<MeetingDetail>;
  updateManualNotes(meetingId: string, manualNotes: string): Promise<Meeting>;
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
  onMeetingStateChanged(cb: (meeting: Meeting) => void): Promise<() => void>;
  onAudioLevels(cb: (levels: AudioLevels) => void): Promise<() => void>;
  onTranscriptSegment(cb: (segment: TranscriptSegment) => void): Promise<() => void>;
  onDispatchUpdated(cb: (event: DispatchUpdatedEvent) => void): Promise<() => void>;
  onTrayStartMeeting(cb: () => void): Promise<() => void>;
  onTrayStopMeeting(cb: () => void): Promise<() => void>;
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

class TauriHelpyClient implements HelpyClient {
  getAppSnapshot(): Promise<AppSnapshot> {
    return invoke<AppSnapshot>("get_app_snapshot");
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
}

export function createInMemoryHelpyClient(): HelpyClient {
  const nowSec = Math.floor(Date.now() / 1000);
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
  };

  const secrets = new Map<string, string>();
  const connectors: Connector[] = [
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
  ];

  const meetings: Meeting[] = [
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
  ];

  const segmentsByMeeting = new Map<string, TranscriptSegment[]>([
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
  ]);
  const dispatchLogsByMeeting = new Map<string, MeetingDetail["dispatch_logs"]>([
    ["mtg-demo-1", []],
  ]);
  const actionChecksByMeeting = new Map<string, boolean[]>([
    ["mtg-demo-1", [false, false]],
  ]);

  let activeRecordingId: string | null = null;
  let nextSegmentId = 10;

  const stateListeners = new Set<(m: Meeting) => void>();
  const levelListeners = new Set<(l: AudioLevels) => void>();
  const segmentListeners = new Set<(s: TranscriptSegment) => void>();
  const dispatchListeners = new Set<(e: DispatchUpdatedEvent) => void>();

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
          text: "Captured local meeting notes and action items for post-call review.",
        };
        segs.push(seg);
        segmentsByMeeting.set(targetId, segs);
        segmentListeners.forEach((cb) => cb(seg));
      }

      meeting.status = "READY_FOR_REVIEW";
      const summary = meeting.manual_notes.trim()
        ? `Summary prioritized from manual notes: ${meeting.manual_notes.trim()}`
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
  };
}

let defaultClient: HelpyClient | null = null;

export function getHelpyClient(): HelpyClient {
  if (!defaultClient) {
    defaultClient = isTauriRuntime() ? new TauriHelpyClient() : createInMemoryHelpyClient();
  }
  return defaultClient;
}
