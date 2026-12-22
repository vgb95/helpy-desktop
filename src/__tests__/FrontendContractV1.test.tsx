import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createInMemoryHelpyClient } from "../api";
import { ActiveMeetingView } from "../components/ActiveMeetingView";
import type { AudioLevels, Meeting, TranscriptSegment } from "../types";

const NOW = Math.floor(Date.now() / 1000);

const RECORDING_MEETING: Meeting = {
  id: "mtg-contract-1",
  title: "Contract sync",
  status: "RECORDING",
  last_valid_status: null,
  last_error: null,
  started_at: NOW,
  ended_at: null,
  manual_notes: "",
  insights_json: null,
  created_at: NOW,
};

async function activeMeetingProps() {
  const client = createInMemoryHelpyClient({
    seedDemoData: false,
  });
  const settings = await client.getSettings();
  return {
    client,
    meeting: RECORDING_MEETING,
    segments: [] as TranscriptSegment[],
    initialAudioLevels: {
      mic_rms: 0.2,
      system_rms: 0,
      system_audio_active: false,
    } as AudioLevels,
    isRecording: true,
    settings,
    upcomingEvent: null,
    preMeetingBrief: null,
    onUpdateManualNotes: vi.fn(),
    onStartMeeting: vi.fn(),
  };
}

describe("Frontend shared contract v1", () => {
  afterEach(() => {
    vi.unstubAllEnvs();
  });

  it("warns during recording when call audio is not being captured", async () => {
    const props = await activeMeetingProps();
    const { rerender } = render(<ActiveMeetingView {...props} />);

    expect(screen.getByTestId("system-audio-warning")).toHaveTextContent(
      /Call audio is not being captured/i
    );

    rerender(
      <ActiveMeetingView
        {...props}
        initialAudioLevels={{
          ...props.initialAudioLevels,
          system_audio_active: true,
        }}
      />
    );
    expect(screen.queryByTestId("system-audio-warning")).not.toBeInTheDocument();

    rerender(<ActiveMeetingView {...props} isRecording={false} />);
    expect(screen.queryByTestId("system-audio-warning")).not.toBeInTheDocument();
  });

  it("flushes a pending notes debounce before switching meetings", async () => {
    const props = await activeMeetingProps();
    const onUpdateManualNotes = vi.fn();
    const { rerender } = render(
      <ActiveMeetingView {...props} onUpdateManualNotes={onUpdateManualNotes} />
    );

    fireEvent.change(screen.getByLabelText("Manual Notes"), {
      target: { value: "Pending note before switch" },
    });

    rerender(
      <ActiveMeetingView
        {...props}
        meeting={{ ...RECORDING_MEETING, id: "mtg-contract-2", title: "Other" }}
        onUpdateManualNotes={onUpdateManualNotes}
      />
    );

    expect(onUpdateManualNotes).toHaveBeenCalledWith(
      "mtg-contract-1",
      "Pending note before switch"
    );
  });

  it("saves a pending title on blur without waiting for the debounce", async () => {
    const props = await activeMeetingProps();
    const onSaveNoteSession = vi.fn().mockResolvedValue(undefined);
    render(
      <ActiveMeetingView {...props} onSaveNoteSession={onSaveNoteSession} />
    );

    fireEvent.change(screen.getByTestId("note-title-input"), {
      target: { value: "Renamed session" },
    });
    fireEvent.blur(screen.getByTestId("note-title-input"));

    await waitFor(() => {
      expect(onSaveNoteSession).toHaveBeenCalledWith(
        "mtg-contract-1",
        "Renamed session",
        ""
      );
    });
  });

  it("refuses to fall back to the demo client outside Tauri in production", async () => {
    vi.stubEnv("DEV", false);
    vi.stubEnv("PROD", true);
    vi.resetModules();

    const { getHelpyClient } = await import("../api");
    expect(() => getHelpyClient()).toThrow(/desktop/i);
  });
});
