import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { getHelpyClient, type HelpyClient } from "./api";
import { ActiveMeetingView } from "./components/ActiveMeetingView";
import { HistorySettingsView } from "./components/HistorySettingsView";
import { MenuHeader } from "./components/MenuHeader";
import { PostMeetingView } from "./components/PostMeetingView";
import type {
  AppSettings,
  AudioLevels,
  Connector,
  DispatchReceipt,
  Meeting,
  MeetingDetail,
  MeetingInsights,
  MeetingStatus,
  ViewTab,
} from "./types";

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
};

export function App({ client: injectedClient }: AppProps) {
  const client = useMemo(
    () => injectedClient ?? getHelpyClient(),
    [injectedClient]
  );

  const [activeTab, setActiveTab] = useState<ViewTab>("meeting");
  const [meetings, setMeetings] = useState<Meeting[]>([]);
  const [activeDetail, setActiveDetail] = useState<MeetingDetail | null>(null);
  const [connectors, setConnectors] = useState<Connector[]>([]);
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [audioLevels, setAudioLevels] = useState<AudioLevels>({
    mic_rms: 0,
    system_rms: 0,
  });
  const [isRecording, setIsRecording] = useState(false);
  const [isBusy, setIsBusy] = useState(false);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);

  const activeMeetingIdRef = useRef<string | null>(null);
  activeMeetingIdRef.current = activeDetail?.meeting.id ?? null;

  const refreshSnapshot = useCallback(async () => {
    const snap = await client.getAppSnapshot();
    setMeetings(snap.meetings);
    setActiveDetail(snap.active_meeting);
    setConnectors(snap.connectors);
    setSettings(snap.settings);
    setAudioLevels(snap.audio_levels);
    setIsRecording(snap.is_recording);
    if (snap.is_recording) {
      setActiveTab("meeting");
    }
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
        unlisteners.push(
          await client.onMeetingStateChanged((meeting) => {
            setMeetings((prev) => {
              const exists = prev.some((m) => m.id === meeting.id);
              return exists
                ? prev.map((m) => (m.id === meeting.id ? meeting : m))
                : [meeting, ...prev];
            });
            setIsRecording(meeting.status === "RECORDING");
            if (activeMeetingIdRef.current === meeting.id || !activeMeetingIdRef.current) {
              void client.getMeetingDetail(meeting.id).then((detail) => {
                setActiveDetail(detail);
              });
            }
          }),
          await client.onAudioLevels((levels) => {
            setAudioLevels(levels);
          }),
          await client.onTranscriptSegment((segment) => {
            setActiveDetail((prev) => {
              if (!prev || prev.meeting.id !== segment.meeting_id) {
                return prev;
              }
              if (prev.segments.some((s) => s.id === segment.id)) {
                return prev;
              }
              return {
                ...prev,
                segments: [...prev.segments, segment],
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
          })
        );
      } catch (err) {
        if (active) {
          setErrorBanner(err instanceof Error ? err.message : String(err));
        }
      }
    })();

    return () => {
      active = false;
      unlisteners.forEach((fn) => fn());
    };
  }, [client, refreshSnapshot]);

  const handleStartMeeting = async () => {
    setErrorBanner(null);
    setIsBusy(true);
    try {
      const detail = await client.startMeeting(null, false);
      setActiveDetail(detail);
      setIsRecording(true);
      setActiveTab("meeting");
      const list = await client.listMeetings();
      setMeetings(list);
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
    } finally {
      setIsBusy(false);
    }
  };

  const handleStopMeeting = async () => {
    setErrorBanner(null);
    setIsBusy(true);
    try {
      const detail = await client.stopMeeting(activeDetail?.meeting.id ?? null);
      setActiveDetail(detail);
      setIsRecording(false);
      setActiveTab("insights");
      const list = await client.listMeetings();
      setMeetings(list);
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
      await refreshSnapshot();
    } finally {
      setIsBusy(false);
    }
  };

  const handleRetryMeeting = async (meetingId: string) => {
    setErrorBanner(null);
    setIsBusy(true);
    try {
      const detail = await client.retryMeeting(meetingId);
      setActiveDetail(detail);
      setMeetings(await client.listMeetings());
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
    } finally {
      setIsBusy(false);
    }
  };

  const handleUpdateManualNotes = (meetingId: string, notes: string) => {
    void client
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
      });
  };

  const handleUpdateInsights = async (
    meetingId: string,
    insights: MeetingInsights,
    actionChecks: boolean[]
  ) => {
    const detail = await client.updateInsights(meetingId, insights, actionChecks);
    setActiveDetail(detail);
    setMeetings(await client.listMeetings());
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
    }
    return receipt;
  };

  const handleSelectMeeting = async (meetingId: string) => {
    const detail = await client.getMeetingDetail(meetingId);
    setActiveDetail(detail);
    setActiveTab("insights");
  };

  const currentStatus: MeetingStatus = activeDetail?.meeting.status ?? "IDLE";

  return (
    <div className="min-h-screen bg-stone-50 text-stone-900">
      <MenuHeader
        activeTab={activeTab}
        onSelectTab={setActiveTab}
        status={currentStatus}
        isRecording={isRecording}
        isBusy={isBusy}
        onStartMeeting={() => void handleStartMeeting()}
        onStopMeeting={() => void handleStopMeeting()}
      />

      <main className="mx-auto max-w-5xl px-4 py-6 sm:px-6">
        {errorBanner && (
          <div
            role="alert"
            className="mb-4 flex items-center justify-between rounded-xl border border-red-200 bg-red-50 px-4 py-3 text-xs text-red-800"
          >
            <span>{errorBanner}</span>
            <button
              type="button"
              onClick={() => setErrorBanner(null)}
              className="font-semibold underline"
            >
              Dismiss
            </button>
          </div>
        )}

        {activeTab === "meeting" && (
          <ActiveMeetingView
            meeting={activeDetail?.meeting ?? null}
            segments={activeDetail?.segments ?? []}
            audioLevels={audioLevels}
            isRecording={isRecording}
            settings={settings}
            onUpdateManualNotes={handleUpdateManualNotes}
            onStartMeeting={() => void handleStartMeeting()}
          />
        )}

        {activeTab === "insights" && (
          <PostMeetingView
            meeting={activeDetail?.meeting ?? null}
            actionChecks={activeDetail?.action_checks ?? []}
            dispatchLogs={activeDetail?.dispatch_logs ?? []}
            connectors={connectors}
            onRetryMeeting={handleRetryMeeting}
            onUpdateInsights={handleUpdateInsights}
            onDispatchMeeting={handleDispatchMeeting}
          />
        )}

        {activeTab === "history" && (
          <HistorySettingsView
            meetings={meetings}
            connectors={connectors}
            settings={settings}
            onSelectMeeting={(id) => void handleSelectMeeting(id)}
            onSearchMeetings={(q) => client.searchMeetings(q)}
            onSaveSettings={async (next) => {
              const saved = await client.saveSettings(next);
              setSettings(saved);
            }}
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
          />
        )}
      </main>
    </div>
  );
}

export default App;
