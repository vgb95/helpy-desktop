import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import App from "../App";
import { createInMemoryHelpyClient } from "../api";
import type { MeetingInsights } from "../types";

describe("Helpy Wave 2 Track 3B Smart Action Cards, Contact Picker & Transcription Language", () => {
  it("resolves live contact suggestions, edits email draft, and executes Apple Mail, Gmail, and Outlook actions", async () => {
    const base = createInMemoryHelpyClient({
      onboardingCompleted: true,
      tourCompleted: true,
      seedDemoData: true,
    });

    const smartInsights: MeetingInsights = {
      title: "Project Launch Check-in",
      language: "en",
      executive_summary: "Confirmed successful rollout test and scheduled follow-up.",
      key_decisions: ["Proceed with pilot deployment"],
      action_items: [],
      follow_up_suggestions: [
        {
          type: "email_draft",
          title: "Legacy duplicate email",
          suggested_content: "Should be suppressed when structured email_drafts exist.",
        },
      ],
      open_questions: [],
      email_drafts: [
        {
          recipient_name: "Noelia",
          recipient_email: null,
          subject: "Prueba exitosa",
          body: "Hola Noelia, la prueba del proyecto ha sido exitosa.",
          context_reason: "Requested during call",
        },
      ],
      calendar_events: [],
      generation_source: "local_llm:qwen2.5-7b-instruct",
    };

    const customClient = {
      ...base,
      async getAppSnapshot() {
        const snap = await base.getAppSnapshot();
        const patchedMeeting = {
          ...snap.meetings[0],
          title: smartInsights.title,
          insights_json: JSON.stringify(smartInsights),
        };
        return {
          ...snap,
          meetings: [patchedMeeting],
          active_meeting: {
            ...snap.active_meeting!,
            meeting: patchedMeeting,
            action_checks: [],
          },
        };
      },
    };

    const searchContactsSpy = vi.spyOn(customClient, "searchContacts");
    const executeEmailSpy = vi.spyOn(customClient, "executeEmailAction");

    render(<App client={customClient} />);

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Insights" })).toBeInTheDocument();
    });
    fireEvent.click(screen.getByRole("button", { name: "Insights" }));

    await waitFor(() => {
      expect(screen.getByTestId("ai-engine-pill")).toHaveTextContent(
        "Local AI · qwen2.5-7b-instruct"
      );
      expect(screen.getByTestId("smart-action-cards")).toBeInTheDocument();
      expect(searchContactsSpy).toHaveBeenCalledWith("Noelia");
    });

    // Legacy duplicate email_draft suggestion is suppressed when structured email_drafts are present
    expect(screen.queryByText("Legacy duplicate email")).not.toBeInTheDocument();

    // Select resolved contact suggestion pill for Noelia
    const suggestionPill = await waitFor(() =>
      screen.getByTestId("smart-email-suggestion-0-0")
    );
    expect(suggestionPill).toHaveTextContent("noelia@empresa.com");
    fireEvent.click(suggestionPill);

    expect(screen.getByTestId("smart-email-to-input-0")).toHaveValue(
      "noelia@empresa.com"
    );

    // Edit email body
    const bodyInput = screen.getByTestId("smart-email-body-input-0");
    const updatedBody = "Hi Noelia, the launch test passed completely.";
    fireEvent.change(bodyInput, { target: { value: updatedBody } });

    const emailCard = screen.getByTestId("smart-email-card-0");

    // 1. Apple Mail
    fireEvent.click(within(emailCard).getByRole("button", { name: "Apple Mail" }));
    await waitFor(() => {
      expect(executeEmailSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          target: "apple_mail",
          to_email: "noelia@empresa.com",
          subject: "Prueba exitosa",
          body: updatedBody,
        })
      );
      expect(screen.getByTestId("smart-email-receipt-0")).toHaveTextContent(
        /Apple Mail/i
      );
    });

    // 2. Gmail
    fireEvent.click(within(emailCard).getByRole("button", { name: "Gmail" }));
    await waitFor(() => {
      expect(executeEmailSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          target: "gmail",
          to_email: "noelia@empresa.com",
          subject: "Prueba exitosa",
          body: updatedBody,
        })
      );
    });

    // 3. Outlook
    fireEvent.click(within(emailCard).getByRole("button", { name: "Outlook" }));
    await waitFor(() => {
      expect(executeEmailSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          target: "outlook",
          to_email: "noelia@empresa.com",
          subject: "Prueba exitosa",
          body: updatedBody,
        })
      );
    });
  });

  it("renders Smart Calendar Event card (10/10 12:00), edits title, and executes Apple/Google/Outlook/.ics actions", async () => {
    const base = createInMemoryHelpyClient({
      onboardingCompleted: true,
      tourCompleted: true,
      seedDemoData: true,
    });

    const calendarInsights: MeetingInsights = {
      title: "Architecture Planning",
      language: "en",
      executive_summary: "Scheduled next alignment call for October 10 at 12:00.",
      key_decisions: [],
      action_items: [],
      follow_up_suggestions: [],
      open_questions: [],
      email_drafts: [],
      calendar_events: [
        {
          title: "Follow-up Sync",
          start_iso: "2026-10-10T12:00:00Z",
          end_iso: "2026-10-10T13:00:00Z",
          duration_minutes: 60,
          attendees: ["Carlos Ruiz"],
          attendee_emails: ["carlos@acme.com"],
          location: "Zoom",
          notes: "Review pilot milestones",
        },
      ],
      generation_source: "cloud_llm:openrouter/free",
    };

    const customClient = {
      ...base,
      async getAppSnapshot() {
        const snap = await base.getAppSnapshot();
        const patchedMeeting = {
          ...snap.meetings[0],
          title: calendarInsights.title,
          insights_json: JSON.stringify(calendarInsights),
        };
        return {
          ...snap,
          meetings: [patchedMeeting],
          active_meeting: {
            ...snap.active_meeting!,
            meeting: patchedMeeting,
            action_checks: [],
          },
        };
      },
    };

    const executeCalendarSpy = vi.spyOn(customClient, "executeCalendarAction");

    render(<App client={customClient} />);

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Insights" })).toBeInTheDocument();
    });
    fireEvent.click(screen.getByRole("button", { name: "Insights" }));

    const calTile = await waitFor(() =>
      screen.getByTestId("smart-calendar-tile-0")
    );
    expect(calTile).toHaveTextContent("OCT");
    expect(calTile).toHaveTextContent("10");
    expect(calTile).toHaveTextContent("12:00");

    expect(screen.getByTestId("ai-engine-pill")).toHaveTextContent(
      "Cloud AI · openrouter/free"
    );

    const titleInput = screen.getByTestId("smart-calendar-title-input-0");
    fireEvent.change(titleInput, { target: { value: "Pilot Kickoff Sync" } });

    const calCard = screen.getByTestId("smart-calendar-card-0");

    for (const [buttonLabel, expectedTarget] of [
      ["Apple Calendar", "apple_calendar"],
      ["Google Calendar", "google_calendar"],
      ["Outlook Calendar", "outlook_calendar"],
      ["Export .ics", "ics"],
    ] as const) {
      fireEvent.click(within(calCard).getByRole("button", { name: buttonLabel }));
      await waitFor(() => {
        expect(executeCalendarSpy).toHaveBeenCalledWith(
          expect.objectContaining({
            target: expectedTarget,
            title: "Pilot Kickoff Sync",
            start_iso: "2026-10-10T12:00:00Z",
            end_iso: "2026-10-10T13:00:00Z",
          })
        );
      });
    }

    expect(screen.getByTestId("smart-calendar-receipt-0")).toBeInTheDocument();
  });

  it("shows Quick Offline Mode upgrade CTA when on offline_structured and persists stt_language via saveSettings", async () => {
    const client = createInMemoryHelpyClient({
      onboardingCompleted: true,
      tourCompleted: true,
      seedDemoData: true,
    });
    const saveSettingsSpy = vi.spyOn(client, "saveSettings");

    render(<App client={client} />);

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Insights" })).toBeInTheDocument();
    });
    fireEvent.click(screen.getByRole("button", { name: "Insights" }));

    await waitFor(() => {
      expect(screen.getByTestId("ai-engine-pill")).toHaveTextContent(
        "Quick Offline Mode"
      );
      expect(screen.getByTestId("upgrade-local-ai-button")).toBeInTheDocument();
    });

    // Clicking Install / Upgrade Local AI opens Onboarding Studio
    fireEvent.click(screen.getByTestId("upgrade-local-ai-button"));
    const wizard = await waitFor(() =>
      screen.getByRole("dialog", { name: /Helpy Setup Wizard/i })
    );
    fireEvent.click(within(wizard).getByRole("button", { name: /Close setup wizard/i }));

    // Navigate to History & Settings and persist stt_language = "es"
    fireEvent.click(screen.getByRole("button", { name: "History & Settings" }));
    const sttLangSelect = await waitFor(() =>
      screen.getByLabelText(/Transcription Language/i)
    );
    expect(sttLangSelect).toHaveValue("auto");

    fireEvent.change(sttLangSelect, { target: { value: "es" } });
    fireEvent.click(screen.getByRole("button", { name: "Save Settings" }));

    await waitFor(() => {
      expect(saveSettingsSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          stt_language: "es",
        })
      );
    });
  });
});
