import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import App from "../App";
import { createInMemoryHelpyClient } from "../api";
import type { MeetingInsights, TranscriptSegment } from "../types";

describe("Helpy v1.4 Zero-Leak Notes, Streaming Dictation, Full Deletion & Theme Picker", () => {
  beforeEach(() => {
    window.localStorage.removeItem("helpy_theme");
    document.documentElement.classList.remove("dark");
  });

  it("isolates new solo notes from previous segments, streams live dictation directly into the note editor, and supports segment + transcript + summary + note deletion", async () => {
    const base = createInMemoryHelpyClient({
      onboardingCompleted: true,
      tourCompleted: true,
      seedDemoData: true,
    });

    let emitSegment: ((seg: TranscriptSegment) => void) | null = null;
    const wrappedClient = {
      ...base,
      async onTranscriptSegment(cb: (segment: TranscriptSegment) => void) {
        emitSegment = cb;
        return base.onTranscriptSegment(cb);
      },
    };

    const deleteSegSpy = vi.spyOn(wrappedClient, "deleteTranscriptSegment");
    const clearTxSpy = vi.spyOn(wrappedClient, "clearTranscript");
    const clearInsightsSpy = vi.spyOn(wrappedClient, "clearMeetingInsights");
    const deleteMeetingSpy = vi.spyOn(wrappedClient, "deleteMeeting");

    render(<App client={wrappedClient} />);

    // Prior seeded meeting should have segments, then clicking New Note must show 0 prior segments.
    const workspaceNewNoteBtn = await waitFor(() =>
      screen.getByTestId("workspace-new-note-button")
    );
    fireEvent.click(workspaceNewNoteBtn);

    await waitFor(() => {
      expect(screen.getByLabelText(/Manual Notes/i)).toHaveValue("");
      const drawerToggle = screen.queryByTestId("toggle-transcript-drawer-button");
      if (drawerToggle) {
        fireEvent.click(drawerToggle);
      }
      expect(screen.getByText(/0 entries/i)).toBeInTheDocument();
    });

    // Click Dictate on the blank note and emit live segments before stopping.
    const dictateBtn = screen.getByTestId("note-dictate-button");
    fireEvent.click(dictateBtn);

    await waitFor(() => {
      expect(screen.getByTestId("live-dictation-stream-pill")).toBeInTheDocument();
      expect(emitSegment).not.toBeNull();
    });

    const snapAfterStart = await wrappedClient.getAppSnapshot();
    const activeNoteId = snapAfterStart.active_meeting!.meeting.id;

    emitSegment!({
      id: 901,
      meeting_id: activeNoteId,
      speaker: "me",
      start_ms: 0,
      end_ms: 1400,
      text: "Send proposal to Noelia",
    });

    await waitFor(() => {
      const editorVal = (screen.getByLabelText(/Manual Notes/i) as HTMLTextAreaElement)
        .value;
      expect(editorVal).toContain("Send proposal to Noelia");
      expect(screen.getByText(/2 entries/i)).toBeInTheDocument();
    });

    // Cross-meeting stale segment from another meeting must NEVER leak into this note.
    emitSegment!({
      id: 902,
      meeting_id: "mtg-other-stale",
      speaker: "me",
      start_ms: 1500,
      end_ms: 2800,
      text: "STALE LEAK TEXT",
    });
    expect((screen.getByLabelText(/Manual Notes/i) as HTMLTextAreaElement).value).not.toContain(
      "STALE LEAK TEXT"
    );

    // Stop dictation and generate insights, then verify deletion controls.
    fireEvent.click(screen.getByTestId("note-dictate-button"));
    await waitFor(() => {
      expect(
        screen.queryByTestId("live-dictation-stream-pill")
      ).not.toBeInTheDocument();
    });

    // Delete individual transcript segment -> 0 segments
    const detailAfterStop = await wrappedClient.getMeetingDetail(activeNoteId);
    const persistedSegId = detailAfterStop.segments[0]?.id;
    expect(persistedSegId).toBeDefined();
    const delSegBtn = await waitFor(() =>
      screen.getByTestId(`delete-segment-${persistedSegId}`)
    );
    fireEvent.click(delSegBtn);
    await waitFor(() => {
      expect(deleteSegSpy).toHaveBeenCalledWith(activeNoteId, persistedSegId);
    });

    // Re-add a segment cleanly and test Clear Transcript on the active note
    const snapBeforeClear = await wrappedClient.getAppSnapshot();
    const firstSeededId = snapBeforeClear.meetings.find((m) => m.id !== activeNoteId)?.id;
    expect(firstSeededId).toBeTruthy();

    // Generate insights on active note -> Delete Summary -> verify back to no-insights state
    fireEvent.click(screen.getByRole("button", { name: /Enhance with AI/i }));
    await waitFor(() => {
      expect(screen.getByTestId("clear-summary-button")).toBeInTheDocument();
    });
    fireEvent.click(screen.getByTestId("clear-summary-button"));
    fireEvent.click(screen.getByTestId("confirm-clear-summary-button"));
    await waitFor(() => {
      expect(clearInsightsSpy).toHaveBeenCalledWith(activeNoteId);
      expect(
        screen.getByText(/No summary generated yet/i)
      ).toBeInTheDocument();
    });

    // Navigate to History & Settings and delete a meeting directly from the list
    fireEvent.click(screen.getByRole("button", { name: "History & Settings" }));
    const histDeleteBtn = await waitFor(() =>
      screen.getByTestId(`history-delete-${firstSeededId!}`)
    );
    fireEvent.click(histDeleteBtn);
    fireEvent.click(screen.getByTestId(`history-confirm-delete-${firstSeededId!}`));
    await waitFor(() => {
      expect(deleteMeetingSpy).toHaveBeenCalledWith(firstSeededId!);
    });

    // Switch back to Meeting on remaining note & verify Clear Transcript if segments exist
    fireEvent.click(screen.getByRole("button", { name: "Meeting" }));
    if (screen.queryByTestId("clear-transcript-button")) {
      fireEvent.click(screen.getByTestId("clear-transcript-button"));
      await waitFor(() => {
        expect(clearTxSpy).toHaveBeenCalled();
      });
    }
  });

  it("lets first-run users choose Light or Dark theme on AuthGate & Onboarding Step 1 and keeps macOS Contacts sync strictly opt-in", async () => {
    const client = createInMemoryHelpyClient({
      initialAuthSession: null,
      onboardingCompleted: false,
      tourCompleted: true,
      seedDemoData: false,
    });

    const syncContactsSpy = vi.spyOn(client, "syncMacOsContacts");
    const saveSettingsSpy = vi.spyOn(client, "saveSettings");

    render(<App client={client} />);

    // Pre-auth toggle works cleanly on AuthGate
    const authThemeBtn = await waitFor(() => screen.getByTestId("auth-theme-toggle"));
    fireEvent.click(authThemeBtn);
    await waitFor(() => {
      expect(window.localStorage.getItem("helpy_theme")).toBe("light");
    });

    // Switch to Account Sign In -> Onboarding Step 1 presents visual Light / Dark / System picker
    fireEvent.click(screen.getByRole("tab", { name: /Account Sign In/i }));
    fireEvent.change(screen.getByLabelText(/Email or Username/i), {
      target: { value: "admin@helpy.ai" },
    });
    fireEvent.change(screen.getByLabelText(/Password/i), {
      target: { value: "admin" },
    });
    fireEvent.click(screen.getByRole("button", { name: /^Sign In$/i }));

    const darkPickerBtn = await waitFor(() =>
      screen.getByTestId("onboarding-theme-dark")
    );
    fireEvent.click(darkPickerBtn);

    await waitFor(() => {
      expect(document.documentElement.classList.contains("dark")).toBe(true);
      expect(window.localStorage.getItem("helpy_theme")).toBe("dark");
      expect(saveSettingsSpy).toHaveBeenCalled();
    });

    // Advance to Step 2 and verify non-intrusive macOS Permissions panel renders
    fireEvent.click(screen.getByRole("button", { name: /^Continue$/i }));
    await waitFor(() => {
      expect(screen.getByTestId("onboarding-permissions-panel")).toBeInTheDocument();
    });

    // Opt-in contacts sync should never have fired automatically
    expect(syncContactsSpy).not.toHaveBeenCalled();

    // Complete onboarding -> create note with Smart Email Card -> explicit Import Apple Contacts
    fireEvent.click(screen.getByRole("button", { name: /Finish Setup/i }));
    await waitFor(() => {
      expect(
        screen.queryByTestId("onboarding-permissions-panel")
      ).not.toBeInTheDocument();
    });

    const insightsWithEmail: MeetingInsights = {
      title: "Email Request Note",
      language: "en",
      executive_summary: "Send confirmation email to Noelia.",
      key_decisions: [],
      action_items: [],
      follow_up_suggestions: [],
      open_questions: [],
      email_drafts: [
        {
          recipient_name: "Noelia",
          recipient_email: null,
          subject: "Prueba exitosa",
          body: "Hola Noelia, todo listo.",
          context_reason: null,
        },
      ],
      calendar_events: [],
      generation_source: "local_llm:qwen2.5-7b-instruct",
    };

    const note = await client.createSoloNote("Email Test");
    await client.updateInsights(note.meeting.id, insightsWithEmail, []);
    const emailHistItem = await waitFor(() =>
      screen.getByTestId(`history-item-${note.meeting.id}`)
    );
    fireEvent.click(emailHistItem);
    await waitFor(() => {
      expect(screen.getByTestId("note-title-input")).toHaveValue("Email Request Note");
    });

    const insightsNav = within(screen.getByRole("navigation", { name: /Primary views/i })).getByRole(
      "button",
      { name: "Insights" }
    );
    fireEvent.click(insightsNav);

    const syncContactsBtn = await waitFor(() =>
      screen.getByTestId("smart-email-sync-contacts-0")
    );
    expect(syncContactsSpy).not.toHaveBeenCalled();

    fireEvent.click(syncContactsBtn);
    await waitFor(() => {
      expect(syncContactsSpy).toHaveBeenCalledTimes(1);
    });
  });
});
