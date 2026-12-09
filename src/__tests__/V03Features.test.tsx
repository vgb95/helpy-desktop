import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import App from "../App";
import { createInMemoryHelpyClient } from "../api";

describe("Helpy Commercial UX, AuthGate, Sidebar History & Team Admin Console", () => {
  it("shows AuthGate when unauthenticated, launches Onboarding Studio after sign-in, and enters Sidebar workspace", async () => {
    const client = createInMemoryHelpyClient({
      initialAuthSession: null,
      onboardingCompleted: false,
      seedDemoData: true,
    });
    const signInSpy = vi.spyOn(client, "signIn");
    const saveSettingsSpy = vi.spyOn(client, "saveSettings");

    render(<App client={client} />);

    // 1. AuthGate renders first when unauthenticated
    await waitFor(() => {
      expect(
        screen.getByRole("heading", { name: /Sign in to Helpy/i })
      ).toBeInTheDocument();
    });

    // 2. Sign in with admin username + password
    fireEvent.change(screen.getByLabelText(/Email or Username/i), {
      target: { value: "admin" },
    });
    fireEvent.change(screen.getByLabelText(/Password/i), {
      target: { value: "secret-pass" },
    });
    fireEvent.click(screen.getByRole("button", { name: /^Sign In$/i }));

    await waitFor(() => {
      expect(signInSpy).toHaveBeenCalledWith({
        mode: "email",
        email: "admin",
        password: "secret-pass",
      });
      expect(
        screen.getByRole("dialog", { name: /Helpy Setup Wizard/i })
      ).toBeInTheDocument();
    });

    // 3. Complete Bundled Local path from Step 1 -> Step 2
    fireEvent.click(
      screen.getByRole("button", {
        name: /Bundled Private Local Engine \(EU \/ ZDR\)/i,
      })
    );
    fireEvent.click(screen.getByRole("button", { name: /Continue/i }));
    fireEvent.click(screen.getByRole("button", { name: /Complete Setup/i }));

    await waitFor(() => {
      expect(saveSettingsSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          onboarding_completed: true,
        })
      );
      expect(
        screen.queryByRole("dialog", { name: /Helpy Setup Wizard/i })
      ).not.toBeInTheDocument();
    });

    // 4. Main workspace with Sidebar & authenticated Admin badge is visible
    expect(
      screen.getByRole("complementary", { name: /Workspace navigation/i })
    ).toBeInTheDocument();
    expect(screen.getByText("Admin")).toBeInTheDocument();
    expect(screen.getByText("Helpy Workspace")).toBeInTheDocument();
  });

  it("supports explicit Save (title + notes), Sidebar History filtering, selection, and delete", async () => {
    const client = createInMemoryHelpyClient({
      onboardingCompleted: true,
      seedDemoData: true,
    });
    const createNoteSpy = vi.spyOn(client, "createSoloNote");
    const updateTitleSpy = vi.spyOn(client, "updateMeetingTitle");
    const updateNotesSpy = vi.spyOn(client, "updateManualNotes");
    const deleteSpy = vi.spyOn(client, "deleteMeeting");

    render(<App client={client} />);

    await waitFor(() => {
      expect(screen.getByTestId("sidebar-history-list")).toBeInTheDocument();
    });

    // Create a new Solo Note and wait for it to become active
    fireEvent.click(screen.getByTestId("sidebar-new-note"));

    const titleInput = await waitFor(() => {
      expect(createNoteSpy).toHaveBeenCalledTimes(1);
      const el = screen.getByTestId("note-title-input") as HTMLInputElement;
      expect(el.value).toBe("Solo Note");
      return el;
    });
    fireEvent.change(titleInput, { target: { value: "Q1 Product Planning Note" } });

    const notesEditor = screen.getByLabelText("Manual Notes");
    fireEvent.change(notesEditor, {
      target: { value: "Action: Finalize Wave 2 Notion polish" },
    });

    // Explicit Save button persists title & notes and shows Saved status
    fireEvent.click(screen.getByTestId("save-note-button"));

    await waitFor(() => {
      expect(updateTitleSpy).toHaveBeenCalledWith(
        expect.stringMatching(/^note-/),
        "Q1 Product Planning Note"
      );
      expect(updateNotesSpy).toHaveBeenCalledWith(
        expect.stringMatching(/^note-/),
        "Action: Finalize Wave 2 Notion polish"
      );
      expect(screen.getByTestId("save-status-label")).toHaveTextContent("Saved");
    });

    // Select seeded meeting from Sidebar History
    const historyItem = screen.getByTestId("history-item-mtg-demo-1");
    fireEvent.click(historyItem);

    await waitFor(() => {
      expect(
        screen.getByRole("heading", { name: "Q4 Local Privacy Architecture Sync" })
      ).toBeInTheDocument();
    });

    // Delete the meeting from Sidebar History
    fireEvent.click(screen.getByTestId("delete-meeting-mtg-demo-1"));

    await waitFor(() => {
      expect(deleteSpy).toHaveBeenCalledWith("mtg-demo-1");
      expect(
        screen.queryByTestId("history-item-mtg-demo-1")
      ).not.toBeInTheDocument();
    });
  });

  it("navigates to Team Admin Console, renders KPIs and Tier 1 badge, and signs out back to AuthGate", async () => {
    const client = createInMemoryHelpyClient({
      onboardingCompleted: true,
      seedDemoData: true,
    });
    const overviewSpy = vi.spyOn(client, "getTeamAdminOverview");
    const signOutSpy = vi.spyOn(client, "signOut");

    render(<App client={client} />);

    await waitFor(() => {
      expect(screen.getByTestId("status-pill")).toHaveTextContent(
        "READY_FOR_REVIEW"
      );
    });

    // Navigate to Admin Console via Sidebar
    fireEvent.click(screen.getByRole("button", { name: "Admin Console" }));

    await waitFor(() => {
      expect(overviewSpy).toHaveBeenCalled();
      expect(
        screen.getByRole("heading", {
          name: /Helpy Pro Workspace · Team Admin Console/i,
        })
      ).toBeInTheDocument();
      expect(
        screen.getByText(/Tier 1 · Edge Metrics Only/i)
      ).toBeInTheDocument();
      expect(screen.getByText("Team Total Calls")).toBeInTheDocument();
      expect(
        screen.getByText("Per-Rep Conversation Dynamics & Execution Leaderboard")
      ).toBeInTheDocument();
      expect(screen.getByText("You (Live Local)")).toBeInTheDocument();
    });

    // Sign Out returns cleanly to AuthGate
    fireEvent.click(screen.getByRole("button", { name: /Sign Out/i }));

    await waitFor(() => {
      expect(signOutSpy).toHaveBeenCalled();
      expect(
        screen.getByRole("heading", { name: /Sign in to Helpy/i })
      ).toBeInTheDocument();
    });
  });
});
