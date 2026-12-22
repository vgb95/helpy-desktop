import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import App from "../App";
import { createInMemoryHelpyClient } from "../api";

describe("Helpy v0.4 Commercial Platform, Bilingual i18n, Bundled Local & Web Sync", () => {
  afterEach(() => {
    vi.unstubAllEnvs();
  });
  it("switches UI live from EN to ES and persists ui_language via saveSettings", async () => {
    const client = createInMemoryHelpyClient({
      onboardingCompleted: true,
      seedDemoData: true,
    });
    const saveSettingsSpy = vi.spyOn(client, "saveSettings");

    render(<App client={client} />);

    await waitFor(() => {
      expect(screen.getByTestId("header-language-switcher")).toBeInTheDocument();
    });

    expect(screen.getByRole("button", { name: "Admin Console" })).toBeInTheDocument();

    const switcher = screen.getByTestId("header-language-switcher");
    fireEvent.click(within(switcher).getByRole("button", { name: "ES" }));

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Consola Admin" })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: /Asistente/i })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: /Claro/i })).toBeInTheDocument();
      expect(saveSettingsSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          ui_language: "es",
        })
      );
    });
  });

  it("displays Bundled Private Local Engine (EU/ZDR) hardware profile and provisions in 1 click without Ollama", async () => {
    const client = createInMemoryHelpyClient({
      onboardingCompleted: false,
      seedDemoData: false,
    });
    const provisionSpy = vi.spyOn(client, "provisionLocalRuntime");
    const saveSettingsSpy = vi.spyOn(client, "saveSettings");

    render(<App client={client} />);

    const dialog = await waitFor(() =>
      screen.getByRole("dialog", { name: /Helpy Welcome Setup/i })
    );

    expect(
      within(dialog).getByText(/Private on this Mac/i)
    ).toBeInTheDocument();
    expect(within(dialog).getByText(/16 GB/i)).toBeInTheDocument();

    fireEvent.click(
      within(dialog).getByRole("button", {
        name: /Private on this Mac/i,
      })
    );
    fireEvent.click(within(dialog).getByRole("button", { name: /Continue/i }));

    fireEvent.click(
      within(dialog).getByRole("button", { name: /Download & Activate AI/i })
    );

    await waitFor(() => {
      expect(provisionSpy).toHaveBeenCalledWith("auto");
      expect(within(dialog).getByTestId("onboarding-bundle-ready")).toBeInTheDocument();
    });

    fireEvent.click(within(dialog).getByRole("button", { name: /Finish Setup/i }));

    await waitFor(() => {
      expect(saveSettingsSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          execution_mode: "local",
          onboarding_completed: true,
        })
      );
      expect(
        screen.queryByRole("dialog", { name: /Helpy Welcome Setup/i })
      ).not.toBeInTheDocument();
    });
  });

  it("syncs telemetry from AdminConsoleView and creates shareable summary link in PostMeetingView", async () => {
    const client = createInMemoryHelpyClient({
      onboardingCompleted: true,
      seedDemoData: true,
    });
    const syncSpy = vi.spyOn(client, "syncTelemetryToWebapp");
    const shareSpy = vi.spyOn(client, "publishShareableSummary");

    render(<App client={client} />);

    await waitFor(() => {
      expect(screen.getByTestId("status-pill")).toHaveTextContent("READY_FOR_REVIEW");
    });

    // 1. AdminConsoleView Sync to Web Portal
    fireEvent.click(screen.getByRole("button", { name: "Admin Console" }));

    const syncButton = await waitFor(() =>
      screen.getByRole("button", { name: /Sync to Web Portal/i })
    );
    fireEvent.click(syncButton);

    await waitFor(() => {
      expect(syncSpy).toHaveBeenCalled();
      expect(screen.getByTestId("sync-receipt-banner")).toBeInTheDocument();
      expect(screen.getByTestId("sync-receipt-banner")).toHaveTextContent(
        /Tier 1 privacy-safe telemetry synced/i
      );
    });

    // 2. PostMeetingView Share Recap Link
    fireEvent.click(screen.getByRole("button", { name: "Insights" }));

    const shareButton = await waitFor(() =>
      screen.getByRole("button", { name: /Share Recap Link/i })
    );
    fireEvent.click(shareButton);

    await waitFor(() => {
      expect(shareSpy).toHaveBeenCalledWith("mtg-demo-1");
      expect(screen.getByTestId("share-link-banner")).toBeInTheDocument();
      expect(screen.getByTestId("share-link-banner")).toHaveTextContent(/\/s\/shr-/i);
    });
  });
});
