import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import App from "../App";
import { createInMemoryHelpyClient } from "../api";

describe("Helpy v0.7 Solo Notes AI, Whisper Readiness & Factory Reset", () => {
  it("creates a solo note, structures insights with AI, and supports clean factory reset", async () => {
    const client = createInMemoryHelpyClient({
      onboardingCompleted: true,
      tourCompleted: true,
      seedDemoData: false,
    });
    const createNoteSpy = vi.spyOn(client, "createSoloNote");
    const generateInsightsSpy = vi.spyOn(client, "generateNoteInsights");
    const resetSpy = vi.spyOn(client, "factoryResetWorkspace");

    render(<App client={client} />);

    const newNoteButtons = await waitFor(() =>
      screen.getAllByRole("button", { name: /New Solo Note/i })
    );
    fireEvent.click(newNoteButtons[0]);

    await waitFor(() => {
      expect(createNoteSpy).toHaveBeenCalled();
      expect(screen.getByLabelText(/Manual Notes/i)).toBeInTheDocument();
    });

    const notesEditor = screen.getByLabelText(/Manual Notes/i);
    fireEvent.change(notesEditor, {
      target: {
        value:
          "- Decision: Launch Helpy v0.7 private desktop build\n- TODO: Send test installer to pilot customers",
      },
    });

    const enhanceBtn = screen.getByRole("button", { name: /Enhance with AI/i });
    expect(enhanceBtn).not.toBeDisabled();
    fireEvent.click(enhanceBtn);

    await waitFor(() => {
      expect(generateInsightsSpy).toHaveBeenCalled();
      expect(screen.getByText(/Executive Summary/i)).toBeInTheDocument();
      expect(
        screen.getAllByText(/Launch Helpy v0.7 private desktop build/i).length
      ).toBeGreaterThanOrEqual(1);
    });

    // Verify Factory Reset button exists inside Settings and resets back to AuthGate
    fireEvent.click(screen.getByRole("button", { name: "History & Settings" }));
    const resetBtn = await waitFor(() =>
      screen.getByRole("button", { name: /Reset App to Fresh State/i })
    );
    fireEvent.click(resetBtn);
    fireEvent.click(
      screen.getByRole("button", { name: /Confirm Wipe All Local Data/i })
    );

    await waitFor(() => {
      expect(resetSpy).toHaveBeenCalled();
      expect(
        screen.getByRole("dialog", { name: /Helpy Welcome Setup/i })
      ).toBeInTheDocument();
    });
  });
});
