import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import App from "../App";
import { createInMemoryHelpyClient } from "../api";
import type { DetectedCallEvent } from "../types";

describe("Helpy v0.2 Modern Desktop UI & Features", () => {
  it("opens onboarding wizard on empty workspace and saves OpenRouter key strictly via saveSecret", async () => {
    const base = createInMemoryHelpyClient();
    const emptyClient = {
      ...base,
      async getAppSnapshot() {
        const snap = await base.getAppSnapshot();
        return {
          ...snap,
          meetings: [],
          active_meeting: null,
          settings: {
            ...snap.settings,
            onboarding_completed: false,
          },
        };
      },
    };

    const saveSecretSpy = vi.spyOn(emptyClient, "saveSecret");
    const saveSettingsSpy = vi.spyOn(emptyClient, "saveSettings");

    render(<App client={emptyClient} />);

    await waitFor(() => {
      expect(
        screen.getByRole("dialog", { name: /Helpy Welcome Setup/i })
      ).toBeInTheDocument();
    });

    // Step 1: Select Cloud Mode
    fireEvent.click(
      screen.getByRole("button", {
        name: /Cloud Mode/i,
      })
    );
    fireEvent.click(screen.getByRole("button", { name: /Continue/i }));

    // Step 2: Enter OpenRouter API key and complete setup
    const openRouterInput = screen.getByLabelText(/OpenRouter Access Key/i);
    const openRouterToken = "helpy-openrouter-test-token-777";
    fireEvent.change(openRouterInput, { target: { value: openRouterToken } });

    fireEvent.click(screen.getByRole("button", { name: /Finish Setup/i }));

    await waitFor(() => {
      expect(saveSecretSpy).toHaveBeenCalledWith(
        "openrouter_api_key",
        openRouterToken
      );
      expect(saveSettingsSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          execution_mode: "cloud",
          llm_backend: "openrouter",
          llm_model: "openrouter/free",
          byok_secret_key: "openrouter_api_key",
          stt_backend: "groq_whisper",
          onboarding_completed: true,
        })
      );
    });

    for (const call of saveSettingsSpy.mock.calls) {
      expect(JSON.stringify(call[0])).not.toContain(openRouterToken);
    }

    await waitFor(() => {
      expect(
        screen.queryByRole("dialog", { name: /Helpy Welcome Setup/i })
      ).not.toBeInTheDocument();
    });
  });

  it("opens Command Palette with Cmd+K, searches meetings, and navigates", async () => {
    const client = createInMemoryHelpyClient();
    const searchSpy = vi.spyOn(client, "searchMeetings");

    render(<App client={client} />);

    await waitFor(() => {
      expect(screen.getByTestId("status-pill")).toHaveTextContent("READY_FOR_REVIEW");
    });

    // Trigger Cmd+K shortcut
    fireEvent.keyDown(window, { key: "k", metaKey: true });

    const paletteDialog = await waitFor(() =>
      screen.getByRole("dialog", { name: /Quick Search & Commands/i })
    );
    expect(paletteDialog).toBeInTheDocument();

    const paletteSearch = within(paletteDialog).getByLabelText(
      /Search notes, meetings, or actions/i
    );
    fireEvent.change(paletteSearch, { target: { value: "Keychain" } });

    await waitFor(() => {
      expect(searchSpy).toHaveBeenCalledWith("Keychain");
      expect(
        within(paletteDialog).getByText("Q4 Local Privacy Architecture Sync")
      ).toBeInTheDocument();
    });

    // Click matched meeting result -> closes palette and navigates to Insights view
    fireEvent.click(
      within(paletteDialog).getByText("Q4 Local Privacy Architecture Sync")
    );

    await waitFor(() => {
      expect(
        screen.queryByRole("dialog", { name: /Quick Search & Commands/i })
      ).not.toBeInTheDocument();
      expect(screen.getByText(/Executive Summary/i)).toBeInTheDocument();
    });
  });

  it("renders Call Detected banner, Calendar Pre-Meeting Brief, and Analytics Privacy-Safe Telemetry export", async () => {
    const base = createInMemoryHelpyClient();
    const detectedZoom: DetectedCallEvent = {
      app_name: "Zoom",
      suggested_title: "Zoom Meeting",
      detected_at: Math.floor(Date.now() / 1000),
    };

    const customClient = {
      ...base,
      async checkActiveCall() {
        return detectedZoom;
      },
    };
    const dismissSpy = vi.spyOn(customClient, "dismissDetectedCall");
    const exportSpy = vi.spyOn(customClient, "exportTelemetrySummary");

    render(<App client={customClient} />);

    // Call Detected banner + Calendar Pre-Meeting Brief appear on Meeting tab
    await waitFor(() => {
      expect(screen.getByTestId("call-detected-banner")).toBeInTheDocument();
      expect(screen.getByTestId("calendar-brief-card")).toBeInTheDocument();
    });

    expect(
      screen.getByText(/Q4 Local Privacy Architecture Follow-Up/i)
    ).toBeInTheDocument();
    expect(
      screen.getByText(/Verify Markdown Obsidian vault export formatting/i)
    ).toBeInTheDocument();

    // Dismiss call detected banner -> invokes dismissDetectedCall("Zoom")
    fireEvent.click(screen.getByRole("button", { name: /^Dismiss$/i }));
    await waitFor(() => {
      expect(dismissSpy).toHaveBeenCalledWith("Zoom");
      expect(screen.queryByTestId("call-detected-banner")).not.toBeInTheDocument();
    });

    // Navigate to Analytics Panel -> Export Privacy-Safe Telemetry
    fireEvent.click(screen.getByRole("button", { name: "Analytics" }));

    await waitFor(() => {
      expect(screen.getByText(/Meetings & Notes/i)).toBeInTheDocument();
    });

    fireEvent.click(
      screen.getByRole("button", { name: /Export Summary Report/i })
    );

    await waitFor(() => {
      expect(exportSpy).toHaveBeenCalled();
      const preview = screen.getByTestId("telemetry-json-preview");
      expect(preview).toHaveTextContent("helpy.edge_telemetry.v1");
      expect(preview).not.toHaveTextContent("Q4 Local Privacy Architecture Sync");
    });
  });
});
