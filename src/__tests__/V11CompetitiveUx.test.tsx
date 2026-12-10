import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import App from "../App";
import { createInMemoryHelpyClient } from "../api";

describe("Helpy v1.1 Competitive UX, Live Voice Dictation & Visual Connector Hub", () => {
  it("dictates speech directly into a Solo Note via startNoteDictation -> stopNoteDictation without switching tabs", async () => {
    const client = createInMemoryHelpyClient({
      onboardingCompleted: true,
      tourCompleted: true,
      seedDemoData: false,
    });
    const startDictationSpy = vi.spyOn(client, "startNoteDictation");
    const stopDictationSpy = vi.spyOn(client, "stopNoteDictation");

    render(<App client={client} />);

    // Welcome greeting card with waving mascot renders in idle state
    await waitFor(() => {
      expect(screen.getByTestId("welcome-greeting-card")).toBeInTheDocument();
    });

    // Create a Solo Note first and type a heading
    const newNoteBtns = screen.getAllByRole("button", { name: /New Solo Note/i });
    fireEvent.click(newNoteBtns[0]);

    const notesEditor = await waitFor(() => screen.getByLabelText(/Manual Notes/i));
    fireEvent.change(notesEditor, {
      target: { value: "Weekly rollout memo" },
    });

    // Click Dictate inside the note toolbar
    const dictateBtn = screen.getByTestId("note-dictate-button");
    expect(dictateBtn).toHaveTextContent(/Dictate/i);
    fireEvent.click(dictateBtn);

    await waitFor(() => {
      expect(startDictationSpy).toHaveBeenCalledWith(expect.any(String), false);
      expect(screen.getByTestId("dictation-live-badge")).toBeInTheDocument();
      expect(screen.getByTestId("note-dictate-button")).toHaveTextContent(/Stop Dictating/i);
    });

    // Stop Dictating appends spoken text into manual_notes and keeps user on the Meeting/Note view
    fireEvent.click(screen.getByTestId("note-dictate-button"));

    await waitFor(() => {
      expect(stopDictationSpy).toHaveBeenCalled();
      expect(screen.queryByTestId("dictation-live-badge")).not.toBeInTheDocument();
      const updatedEditor = screen.getByLabelText(/Manual Notes/i) as HTMLTextAreaElement;
      expect(updatedEditor.value).toContain("Weekly rollout memo");
      expect(updatedEditor.value).toContain(
        "Dictated memo: send Slack and Teams rollout summary after reviewing Gmail draft."
      );
    });

    // Confirm user remained in the note editor without a forced tab switch
    expect(screen.getByLabelText(/Manual Notes/i)).toBeInTheDocument();
  });

  it("connects Slack, Teams, Gmail & Outlook in 1 click via Visual Connector Hub using saveSecret + saveConnector", async () => {
    const client = createInMemoryHelpyClient({
      onboardingCompleted: true,
      tourCompleted: true,
      seedDemoData: true,
    });
    const saveSecretSpy = vi.spyOn(client, "saveSecret");
    const saveConnectorSpy = vi.spyOn(client, "saveConnector");

    render(<App client={client} />);

    await waitFor(() => {
      expect(
        screen.getByRole("button", { name: "History & Settings" })
      ).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "History & Settings" }));

    const hub = await waitFor(() => screen.getByTestId("visual-connector-hub"));
    expect(hub).toBeInTheDocument();

    // 1. Connect Slack
    fireEvent.change(
      within(hub).getAllByLabelText(/Channel Link \(Webhook URL\)/i)[0],
      {
        target: { value: "https://hooks.slack.com/services/T000/B000/DEMO" },
      }
    );
    fireEvent.click(screen.getByTestId("visual-connect-slack"));

    await waitFor(() => {
      expect(saveSecretSpy).toHaveBeenCalledWith(
        "slack_webhook_url",
        "https://hooks.slack.com/services/T000/B000/DEMO"
      );
      expect(saveConnectorSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          id: "conn-slack-team",
          connector_type: "slack_webhook",
          name: "Slack",
          enabled: true,
        })
      );
    });

    // 2. Connect Microsoft Teams
    fireEvent.change(
      within(hub).getAllByLabelText(/Channel Link \(Webhook URL\)/i)[1],
      {
        target: { value: "https://outlook.office.com/webhook/demo-teams" },
      }
    );
    fireEvent.click(screen.getByTestId("visual-connect-teams"));

    await waitFor(() => {
      expect(saveSecretSpy).toHaveBeenCalledWith(
        "teams_webhook_url",
        "https://outlook.office.com/webhook/demo-teams"
      );
      expect(saveConnectorSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          id: "conn-teams-channel",
          connector_type: "teams_webhook",
          name: "Microsoft Teams",
          enabled: true,
        })
      );
    });

    // 3. Connect Gmail
    fireEvent.change(within(hub).getByLabelText(/Gmail Email address/i), {
      target: { value: "alex@gmail.com" },
    });
    fireEvent.change(within(hub).getByLabelText(/Gmail App Password/i), {
      target: { value: "abcd efgh ijkl mnop" },
    });
    fireEvent.click(screen.getByTestId("visual-connect-gmail"));

    await waitFor(() => {
      expect(saveSecretSpy).toHaveBeenCalledWith(
        "gmail_app_password",
        "abcd efgh ijkl mnop"
      );
      expect(saveConnectorSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          id: "conn-gmail-smtp",
          connector_type: "smtp",
          name: "Gmail",
          enabled: true,
        })
      );
    });

    // 4. Connect Outlook
    fireEvent.change(within(hub).getByLabelText(/Outlook Email address/i), {
      target: { value: "alex@company.com" },
    });
    fireEvent.change(within(hub).getByLabelText(/Outlook App Password/i), {
      target: { value: "outlook-app-pass-99" },
    });
    fireEvent.click(screen.getByTestId("visual-connect-outlook"));

    await waitFor(() => {
      expect(saveSecretSpy).toHaveBeenCalledWith(
        "outlook_app_password",
        "outlook-app-pass-99"
      );
      expect(saveConnectorSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          id: "conn-outlook-smtp",
          connector_type: "smtp",
          name: "Outlook",
          enabled: true,
        })
      );
      expect(screen.getByTestId("connector-feedback")).toBeInTheDocument();
    });
  });

  it("executes 1-click Slack and Teams action buttons from PostMeetingView", async () => {
    const client = createInMemoryHelpyClient({
      onboardingCompleted: true,
      tourCompleted: true,
      seedDemoData: true,
    });
    const actionSpy = vi.spyOn(client, "executeActionCard");

    render(<App client={client} />);

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Insights" })).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Insights" }));

    const slackBtns = await waitFor(() =>
      screen.getAllByRole("button", { name: "Slack" })
    );
    expect(slackBtns.length).toBeGreaterThanOrEqual(2);
    fireEvent.click(slackBtns[0]);

    await waitFor(() => {
      expect(actionSpy).toHaveBeenCalledWith(
        expect.objectContaining({ target: "slack" })
      );
      expect(screen.getByTestId("action-card-receipt")).toHaveTextContent(/slack/i);
    });

    const teamsBtns = screen.getAllByRole("button", { name: "Teams" });
    expect(teamsBtns.length).toBeGreaterThanOrEqual(2);
    fireEvent.click(teamsBtns[teamsBtns.length - 1]);

    await waitFor(() => {
      expect(actionSpy).toHaveBeenCalledWith(
        expect.objectContaining({ target: "teams" })
      );
      expect(screen.getByTestId("action-card-receipt")).toHaveTextContent(/teams/i);
    });
  });
});
