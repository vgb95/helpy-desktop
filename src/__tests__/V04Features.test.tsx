import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import App from "../App";
import { createInMemoryHelpyClient } from "../api";

describe("Helpy v0.4 Commercial Platform, Bilingual i18n, Bundled Local & Web Sync", () => {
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
      screen.getByRole("dialog", { name: /Helpy Setup Wizard/i })
    );

    expect(
      within(dialog).getByText(/Bundled Private Local Engine \(EU \/ ZDR\)/i)
    ).toBeInTheDocument();
    expect(within(dialog).getByText(/8 CPU cores/i)).toBeInTheDocument();
    expect(within(dialog).getByText(/16 GB RAM/i)).toBeInTheDocument();
    expect(within(dialog).getByText(/4 thread cap/i)).toBeInTheDocument();
    expect(
      within(dialog).getByText(/0 MB idle LLM RAM during calls/i)
    ).toBeInTheDocument();

    fireEvent.click(
      within(dialog).getByRole("button", {
        name: /Bundled Private Local Engine \(EU \/ ZDR\)/i,
      })
    );
    fireEvent.click(within(dialog).getByRole("button", { name: /Continue/i }));

    fireEvent.click(
      within(dialog).getByRole("button", { name: /Prepare Local Bundle/i })
    );

    await waitFor(() => {
      expect(provisionSpy).toHaveBeenCalledWith("auto");
      expect(within(dialog).getByTestId("onboarding-bundle-ready")).toBeInTheDocument();
    });

    fireEvent.click(within(dialog).getByRole("button", { name: /Complete Setup/i }));

    await waitFor(() => {
      expect(saveSettingsSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          execution_mode: "local",
          onboarding_completed: true,
        })
      );
      expect(
        screen.queryByRole("dialog", { name: /Helpy Setup Wizard/i })
      ).not.toBeInTheDocument();
    });
  });

  it("renders centered Notion-style AuthGate without demo/guest bypasses and signs in via email or license", async () => {
    const client = createInMemoryHelpyClient({
      initialAuthSession: null,
      onboardingCompleted: true,
      seedDemoData: true,
    });
    const signInSpy = vi.spyOn(client, "signIn");

    render(<App client={client} />);

    await waitFor(() => {
      expect(
        screen.getByRole("heading", { name: /Sign in to Helpy/i })
      ).toBeInTheDocument();
    });

    // Zero unpaid free/guest/demo bypass buttons
    expect(screen.queryByRole("button", { name: /Continue Free/i })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Try Pro/i })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /14-Day Pro Trial/i })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Enterprise Demo/i })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Local Guest/i })).not.toBeInTheDocument();

    expect(
      screen.getByRole("link", { name: /Get started on Web Portal/i })
    ).toHaveAttribute("href", "http://127.0.0.1:8787/signup");

    fireEvent.change(screen.getByLabelText(/Email or Username/i), {
      target: { value: "alex@company.com" },
    });
    fireEvent.change(screen.getByLabelText(/Password/i), {
      target: { value: "workspace-pass-1" },
    });
    fireEvent.click(screen.getByRole("button", { name: /^Sign In$/i }));

    await waitFor(() => {
      expect(signInSpy).toHaveBeenCalledWith({
        mode: "email",
        email: "alex@company.com",
        password: "workspace-pass-1",
      });
      expect(
        screen.getByRole("complementary", { name: /Workspace navigation/i })
      ).toBeInTheDocument();
      expect(screen.getByTestId("trial-days-badge")).toHaveTextContent("14d Trial");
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

    // 2. PostMeetingView Create Share Link
    fireEvent.click(screen.getByRole("button", { name: "Insights" }));

    const shareButton = await waitFor(() =>
      screen.getByRole("button", { name: /Create Share Link/i })
    );
    fireEvent.click(shareButton);

    await waitFor(() => {
      expect(shareSpy).toHaveBeenCalledWith("mtg-demo-1");
      expect(screen.getByTestId("share-link-banner")).toBeInTheDocument();
      expect(screen.getByTestId("share-link-banner")).toHaveTextContent(/\/s\/shr-/i);
    });
  });
});
