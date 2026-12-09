import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import App from "../App";
import { createInMemoryHelpyClient } from "../api";

describe("Helpy v1.0 Commercial Layers (Memory, Action Cards, Projects & Presets)", () => {
  it("surfaces hybrid cross-meeting memory, executes 1-click action cards, and tracks project analytics", async () => {
    const client = createInMemoryHelpyClient({
      onboardingCompleted: true,
      tourCompleted: true,
      seedDemoData: true,
    });
    const createNoteSpy = vi.spyOn(client, "createSoloNote");
    const memorySpy = vi.spyOn(client, "getMeetingMemory");
    const actionSpy = vi.spyOn(client, "executeActionCard");
    const projectSpy = vi.spyOn(client, "setMeetingProject");

    render(<App client={client} />);

    // Create a follow-up meeting covering the same local-first capture & Keychain topic
    const newNoteBtns = await waitFor(() =>
      screen.getAllByRole("button", { name: /New Note|New Solo Note/i })
    );
    fireEvent.click(newNoteBtns[0]);

    const notesEditor = await waitFor(() => {
      expect(createNoteSpy).toHaveBeenCalled();
      const el = screen.getByLabelText(/Manual Notes/i);
      expect(el).toHaveValue("");
      return el;
    });
    fireEvent.change(notesEditor, {
      target: {
        value:
          "- Decision: Keep Keychain secrets isolated from Q4 local capture rollout\n- TODO: Prepare commercial pilot onboarding",
      },
    });

    fireEvent.click(screen.getByRole("button", { name: /Enhance with AI/i }));

    // Capa 2: Cross-meeting hybrid memory recalls past seeded Q4 Architecture meeting
    await waitFor(() => {
      expect(memorySpy).toHaveBeenCalled();
      const memCard = screen.getByTestId("post-meeting-memory-card");
      expect(memCard).toBeInTheDocument();
      expect(
        within(memCard).getByText(/Q4 Local Privacy Architecture Sync/i)
      ).toBeInTheDocument();
    });

    // Capa 2: 1-Click Action Card execution for Gmail + Linear
    const gmailBtns = screen.getAllByRole("button", { name: "Gmail" });
    fireEvent.click(gmailBtns[0]);

    await waitFor(() => {
      expect(actionSpy).toHaveBeenCalledWith(
        expect.objectContaining({ target: "gmail" })
      );
      expect(screen.getByTestId("action-card-receipt")).toHaveTextContent(
        /Gmail/i
      );
    });

    const linearBtns = screen.getAllByRole("button", { name: "Linear" });
    fireEvent.click(linearBtns[0]);

    await waitFor(() => {
      expect(actionSpy).toHaveBeenCalledWith(
        expect.objectContaining({ target: "linear" })
      );
      expect(screen.getByTestId("action-card-receipt")).toHaveTextContent(
        /Linear/i
      );
    });

    // Capa 3: Assign a project tag and inspect Project Rollups in Analytics
    const projectInput = screen.getByLabelText(/Project Tag/i);
    fireEvent.change(projectInput, { target: { value: "Acme Cloudless Pilot" } });
    fireEvent.click(screen.getByRole("button", { name: /Tag Project/i }));

    await waitFor(() => {
      expect(projectSpy).toHaveBeenCalledWith(
        expect.any(String),
        "Acme Cloudless Pilot"
      );
    });

    fireEvent.click(screen.getByRole("button", { name: "Analytics" }));
    await waitFor(() => {
      expect(screen.getByTestId("analytics-project-rollups")).toHaveTextContent(
        "Acme Cloudless Pilot"
      );
    });

    // Capa 1 + 2: Verify 1-click Linear & Jira presets inside History & Settings -> Connectors
    fireEvent.click(screen.getByRole("button", { name: "History & Settings" }));
    const linearPreset = await waitFor(() =>
      screen.getByRole("button", { name: "Linear Issue" })
    );
    fireEvent.click(linearPreset);
    expect(screen.getByLabelText(/Type/i)).toHaveValue("linear");

    fireEvent.click(screen.getByRole("button", { name: "Jira Ticket" }));
    expect(screen.getByLabelText(/Type/i)).toHaveValue("jira");
  });
});
