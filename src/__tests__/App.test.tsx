import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import App from "../App";
import { createInMemoryHelpyClient } from "../api";
import type { TranscriptSegment } from "../types";

describe("Helpy 4-View Desktop UI", () => {
  it("renders MenuHeader, ActiveMeetingView, live meters, manual notes editing, and live transcript", async () => {
    const client = createInMemoryHelpyClient();
    const updateNotesSpy = vi.spyOn(client, "updateManualNotes");

    render(<App client={client} />);

    await waitFor(() => {
      expect(screen.getByTestId("status-pill")).toHaveTextContent("READY_FOR_REVIEW");
    });

    // View 1: Menu Bar / Quick Status Header
    expect(screen.getByRole("button", { name: "Meeting" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Insights" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "History & Settings" })).toBeInTheDocument();

    // Start a meeting -> transitions to RECORDING
    fireEvent.click(screen.getByRole("button", { name: /New Meeting/i }));

    await waitFor(() => {
      expect(screen.getByTestId("status-pill")).toHaveTextContent("RECORDING");
    });

    // View 2: Active Meeting View (timer, dual meters, notes, transcript)
    expect(screen.getByTestId("meeting-timer")).toBeInTheDocument();
    expect(screen.getByTestId("meter-mic")).toBeInTheDocument();
    expect(screen.getByTestId("meter-system")).toBeInTheDocument();

    const notesInput = screen.getByLabelText("Manual Notes");
    fireEvent.change(notesInput, {
      target: { value: "Decided: ship Helpy MVP v0.1 with local Ollama" },
    });

    await waitFor(() => {
      expect(updateNotesSpy).toHaveBeenCalledWith(
        expect.stringMatching(/^mtg-/),
        "Decided: ship Helpy MVP v0.1 with local Ollama"
      );
    });

    // Stop meeting -> transitions to READY_FOR_REVIEW and switches to Insights view
    fireEvent.click(screen.getByRole("button", { name: /Stop Meeting/i }));

    await waitFor(() => {
      expect(screen.getByTestId("status-pill")).toHaveTextContent("READY_FOR_REVIEW");
    });
    expect(
      screen.getByText(/Decided: ship Helpy MVP v0\.1 with local Ollama/i)
    ).toBeInTheDocument();
    expect(
      screen.queryByText(/Summary prioritized from manual notes/i)
    ).not.toBeInTheDocument();
  });

  it("supports action item checkboxes, follow-up draft dispatch, and editable preview modal", async () => {
    const client = createInMemoryHelpyClient();
    const updateInsightsSpy = vi.spyOn(client, "updateInsights");
    const dispatchSpy = vi.spyOn(client, "dispatchMeeting");

    render(<App client={client} />);

    await waitFor(() => {
      expect(screen.getByTestId("status-pill")).toHaveTextContent("READY_FOR_REVIEW");
    });

    // Switch to View 3: Post-Meeting Insights & Dispatch
    fireEvent.click(screen.getByRole("button", { name: "Insights" }));

    expect(
      screen.getByRole("heading", { name: "Q4 Local Privacy Architecture Sync" })
    ).toBeInTheDocument();
    expect(screen.getByText("Send architecture recap to engineering")).toBeInTheDocument();

    // Toggle first action item checkbox
    const checkboxes = screen.getAllByRole("checkbox");
    expect(checkboxes[0]).not.toBeChecked();
    fireEvent.click(checkboxes[0]);

    await waitFor(() => {
      expect(updateInsightsSpy).toHaveBeenCalledWith(
        "mtg-demo-1",
        expect.objectContaining({ title: "Q4 Local Privacy Architecture Sync" }),
        [true, false]
      );
    });

    // Open editable dispatch preview modal via connector button
    fireEvent.click(
      screen.getByRole("button", { name: /Send to Obsidian Meeting Vault/i })
    );

    await waitFor(() => {
      expect(screen.getByRole("dialog")).toBeInTheDocument();
    });

    const previewTextarea = screen.getByLabelText("Message to Send");
    fireEvent.change(previewTextarea, {
      target: { value: "# Custom Edited Export\n\n- [x] Verified" },
    });

    fireEvent.click(screen.getByRole("button", { name: "Test Preview" }));
    await waitFor(() => {
      expect(dispatchSpy).toHaveBeenCalledWith({
        meetingId: "mtg-demo-1",
        connectorId: "conn-markdown-vault",
        renderedOverride: "# Custom Edited Export\n\n- [x] Verified",
        dryRun: true,
        force: false,
      });
    });

    fireEvent.click(screen.getByLabelText("Send again even if already sent"));
    fireEvent.click(screen.getByRole("button", { name: "Send Now" }));

    await waitFor(() => {
      expect(dispatchSpy).toHaveBeenCalledWith({
        meetingId: "mtg-demo-1",
        connectorId: "conn-markdown-vault",
        renderedOverride: "# Custom Edited Export\n\n- [x] Verified",
        dryRun: false,
        force: true,
      });
    });

    await waitFor(() => {
      expect(screen.getByTestId("status-pill")).toHaveTextContent("COMPLETED");
    });
  });

  it("keeps the visible meeting and its live segments when selecting another meeting fails", async () => {
    const base = createInMemoryHelpyClient();
    const snap = await base.getAppSnapshot();
    const first = snap.meetings[0];
    const second = { ...first, id: "mtg-second", title: "Second meeting" };
    let segmentCb: ((segment: TranscriptSegment) => void) | null = null;

    const client = {
      ...base,
      async getAppSnapshot() {
        const current = await base.getAppSnapshot();
        return {
          ...current,
          meetings: [first, second],
          active_meeting: current.active_meeting
            ? { ...current.active_meeting, meeting: first }
            : null,
        };
      },
      async getMeetingDetail() {
        throw new Error("Meeting could not be loaded");
      },
      async onTranscriptSegment(cb: (segment: TranscriptSegment) => void) {
        segmentCb = cb;
        return base.onTranscriptSegment(cb);
      },
    };

    render(<App client={client} />);

    await waitFor(() => {
      expect(screen.getByTestId("status-pill")).toHaveTextContent("READY_FOR_REVIEW");
    });

    fireEvent.click(screen.getByTestId("history-item-mtg-second"));

    await waitFor(() => {
      expect(screen.getByText("Meeting could not be loaded")).toBeInTheDocument();
    });

    act(() => {
      segmentCb?.({
        id: 990001,
        meeting_id: "mtg-demo-1",
        speaker: "me",
        start_ms: 0,
        end_ms: 1000,
        text: "Live segment after failed switch",
      });
    });

    expect(
      await screen.findByText("Live segment after failed switch")
    ).toBeInTheDocument();
  });

  it("displays FAILED recovery banner with Retry button", async () => {
    const base = createInMemoryHelpyClient();
    const originalSnap = await base.getAppSnapshot();
    const failedMeeting = {
      ...originalSnap.meetings[0],
      status: "FAILED" as const,
      last_valid_status: "GENERATING_INSIGHTS" as const,
      last_error: "Ollama connection refused",
    };

    const customClient = {
      ...base,
      async getAppSnapshot() {
        const snap = await base.getAppSnapshot();
        return {
          ...snap,
          meetings: [failedMeeting],
          active_meeting: {
            ...snap.active_meeting!,
            meeting: failedMeeting,
          },
        };
      },
    };
    const retrySpy = vi.spyOn(customClient, "retryMeeting");

    render(<App client={customClient} />);
    await waitFor(() => {
      expect(screen.getByTestId("status-pill")).toHaveTextContent("FAILED");
    });

    fireEvent.click(screen.getByRole("button", { name: "Insights" }));
    expect(screen.getByText(/Ollama connection refused/i)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /Retry/i }));
    await waitFor(() => {
      expect(retrySpy).toHaveBeenCalledWith("mtg-demo-1");
    });
  });

  it("supports FTS5 search, settings persistence, Keychain saveSecret isolation, Test Connection, and Test Audio", async () => {
    const client = createInMemoryHelpyClient();
    const searchSpy = vi.spyOn(client, "searchMeetings");
    const saveSettingsSpy = vi.spyOn(client, "saveSettings");
    const saveSecretSpy = vi.spyOn(client, "saveSecret");
    const testConnectorSpy = vi.spyOn(client, "testConnector");
    const testAudioSpy = vi.spyOn(client, "testAudioCapture");

    render(<App client={client} />);

    await waitFor(() => {
      expect(screen.getByTestId("status-pill")).toHaveTextContent("READY_FOR_REVIEW");
    });

    // Switch to View 4: History & Settings
    fireEvent.click(screen.getByRole("button", { name: "History & Settings" }));

    // FTS5 search
    const searchInput = screen.getByLabelText("Search meetings");
    fireEvent.change(searchInput, { target: { value: "Keychain" } });
    await waitFor(() => {
      expect(searchSpy).toHaveBeenCalledWith("Keychain");
    });

    // Test Audio button
    fireEvent.click(screen.getByRole("button", { name: /Test Audio/i }));
    await waitFor(() => {
      expect(testAudioSpy).toHaveBeenCalled();
      expect(screen.getByTestId("audio-diagnostic-report")).toBeInTheDocument();
    });

    // Test Connection button
    const testConnButtons = screen.getAllByRole("button", { name: /Test Connection/i });
    fireEvent.click(testConnButtons[0]);
    await waitFor(() => {
      expect(testConnectorSpy).toHaveBeenCalledWith("conn-markdown-vault", "mtg-demo-1");
    });

    // Save Custom AI secret -> goes strictly to saveSecret, never into saveSettings
    const byokInput = screen.getByLabelText(/Custom AI Access Key/i);
    fireEvent.change(byokInput, { target: { value: "helpy-test-byok-token-123" } });
    fireEvent.click(screen.getByRole("button", { name: "Save Settings" }));

    await waitFor(() => {
      expect(saveSecretSpy).toHaveBeenCalledWith(
        "byok_api_key",
        "helpy-test-byok-token-123"
      );
      expect(saveSettingsSpy).toHaveBeenCalled();
    });

    for (const call of saveSettingsSpy.mock.calls) {
      expect(JSON.stringify(call[0])).not.toContain("helpy-test-byok-token-123");
    }
  });
});
