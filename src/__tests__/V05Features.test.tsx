import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import App from "../App";
import { createInMemoryHelpyClient } from "../api";

describe("Helpy v0.6 Unified Onboarding, Real Local LLM Readiness, 7-Step Screen Tour & Companion", () => {
  it("renders Helpy Companion mascot on AuthGate, signs in cleanly, and displays Companion in Sidebar", async () => {
    const client = createInMemoryHelpyClient({
      initialAuthSession: null,
      onboardingCompleted: true,
      tourCompleted: true,
      seedDemoData: true,
    });

    render(<App client={client} />);

    await waitFor(() => {
      expect(
        screen.getByRole("heading", { name: /Sign in to Helpy/i })
      ).toBeInTheDocument();
    });

    const authMascots = screen.getAllByTestId("helpy-mascot");
    expect(authMascots.length).toBeGreaterThanOrEqual(1);
    expect(authMascots[0]).toHaveAttribute("alt", "Helpy Companion");

    fireEvent.change(screen.getByLabelText(/Email or Username/i), {
      target: { value: "pro@helpy.ai" },
    });
    fireEvent.change(screen.getByLabelText(/Password/i), {
      target: { value: "pass123" },
    });
    fireEvent.click(screen.getByRole("button", { name: /^Sign In$/i }));

    await waitFor(() => {
      expect(
        screen.getByRole("complementary", { name: /Workspace navigation/i })
      ).toBeInTheDocument();
    });

    expect(screen.getAllByTestId("helpy-mascot").length).toBeGreaterThanOrEqual(2);
    expect(
      screen.getByRole("button", { name: /Ask Helpy Companion/i })
    ).toBeInTheDocument();
  });

  it("flows seamlessly from Login -> Bundled Local LLM install -> 7-step Screen-by-Screen GuidedTour", async () => {
    const client = createInMemoryHelpyClient({
      initialAuthSession: null,
      onboardingCompleted: false,
      tourCompleted: false,
      seedDemoData: false,
    });
    const saveSettingsSpy = vi.spyOn(client, "saveSettings");
    const provisionSpy = vi.spyOn(client, "provisionLocalRuntime");

    render(<App client={client} />);

    await waitFor(() => {
      expect(
        screen.getByRole("heading", { name: /Sign in to Helpy/i })
      ).toBeInTheDocument();
    });
    fireEvent.change(screen.getByLabelText(/Email or Username/i), {
      target: { value: "pro@helpy.ai" },
    });
    fireEvent.change(screen.getByLabelText(/Password/i), {
      target: { value: "pass123" },
    });
    fireEvent.click(screen.getByRole("button", { name: /^Sign In$/i }));

    const wizard = await waitFor(() =>
      screen.getByRole("dialog", { name: /Helpy Setup Wizard/i })
    );
    expect(within(wizard).getByTestId("onboarding-stepper")).toBeInTheDocument();

    fireEvent.click(within(wizard).getByRole("button", { name: /Continue/i }));
    expect(within(wizard).getByTestId("onboarding-llm-readiness")).toBeInTheDocument();

    fireEvent.click(
      within(wizard).getByRole("button", { name: /Prepare Local Bundle/i })
    );
    await waitFor(() => {
      expect(provisionSpy).toHaveBeenCalled();
      expect(within(wizard).getByTestId("onboarding-bundle-ready")).toBeInTheDocument();
    });

    fireEvent.click(within(wizard).getByRole("button", { name: /Complete Setup/i }));

    const tour = await waitFor(() =>
      screen.getByRole("dialog", { name: /Helpy Interactive Tour/i })
    );
    expect(
      within(tour).getByText(/Command Center & History/i)
    ).toBeInTheDocument();
    expect(
      within(tour).getByText(/Buttons & Controls on This Screen/i)
    ).toBeInTheDocument();

    fireEvent.click(within(tour).getByRole("button", { name: /^Next$/i }));
    expect(
      within(tour).getByText(/Live Recording, Calendar Brief & Dictation/i)
    ).toBeInTheDocument();

    fireEvent.click(within(tour).getByRole("button", { name: /^Next$/i }));
    expect(
      within(tour).getByText(/Priority Markdown Notes & Live Transcript/i)
    ).toBeInTheDocument();

    fireEvent.click(within(tour).getByRole("button", { name: /^Next$/i }));
    expect(
      within(tour).getByText(/Executive Summary, Tasks & Connectors/i)
    ).toBeInTheDocument();

    fireEvent.click(within(tour).getByRole("button", { name: /^Next$/i }));
    expect(
      within(tour).getByText(/Conversation & Coaching Analytics/i)
    ).toBeInTheDocument();

    fireEvent.click(within(tour).getByRole("button", { name: /^Next$/i }));
    expect(
      within(tour).getByText(/Team & Enterprise Governance/i)
    ).toBeInTheDocument();

    fireEvent.click(within(tour).getByRole("button", { name: /^Next$/i }));
    expect(
      within(tour).getByText(/FTS5 Search, Local LLM Runtime & Companion/i)
    ).toBeInTheDocument();

    fireEvent.click(
      within(tour).getByRole("button", { name: /Start Using Helpy/i })
    );

    await waitFor(() => {
      expect(
        screen.queryByRole("dialog", { name: /Helpy Interactive Tour/i })
      ).not.toBeInTheDocument();
      expect(saveSettingsSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          onboarding_completed: true,
          tour_completed: true,
          llm_backend: "llama_server",
        })
      );
    });
  });

  it("opens interactive Helpy Companion drawer, answers grounded questions, and triggers suggested actions", async () => {
    const client = createInMemoryHelpyClient({
      onboardingCompleted: true,
      tourCompleted: true,
      seedDemoData: true,
    });
    const companionSpy = vi.spyOn(client, "askHelpyCompanion");

    render(<App client={client} />);

    await waitFor(() => {
      expect(screen.getByTestId("companion-launcher")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByTestId("companion-launcher"));

    const drawer = await waitFor(() => screen.getByTestId("companion-drawer"));
    expect(
      within(drawer).getByText(/How can I help with your meetings\?/i)
    ).toBeInTheDocument();

    const input = within(drawer).getByLabelText(/Ask Helpy Companion/i);
    fireEvent.change(input, {
      target: { value: "What action items are still open?" },
    });
    fireEvent.click(within(drawer).getByRole("button", { name: /Send question/i }));

    await waitFor(() => {
      expect(companionSpy).toHaveBeenCalledWith(
        "What action items are still open?",
        "mtg-demo-1"
      );
      expect(within(drawer).getByText(/open action item/i)).toBeInTheDocument();
    });

    fireEvent.click(
      within(drawer).getByRole("button", { name: /Open Post-Meeting Insights/i })
    );

    await waitFor(() => {
      expect(screen.queryByTestId("companion-drawer")).not.toBeInTheDocument();
      expect(screen.getByText(/Executive Summary/i)).toBeInTheDocument();
    });
  });

  it("allows replaying the Interactive Tour on demand from History & Settings", async () => {
    const client = createInMemoryHelpyClient({
      onboardingCompleted: true,
      tourCompleted: true,
      seedDemoData: true,
    });

    render(<App client={client} />);

    await waitFor(() => {
      expect(
        screen.getByRole("button", { name: "History & Settings" })
      ).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "History & Settings" }));

    const replayBtn = await waitFor(() =>
      screen.getByRole("button", { name: /Replay Interactive Tour/i })
    );
    fireEvent.click(replayBtn);

    const tour = await waitFor(() =>
      screen.getByRole("dialog", { name: /Helpy Interactive Tour/i })
    );
    fireEvent.click(within(tour).getByRole("button", { name: /Skip Tour/i }));

    await waitFor(() => {
      expect(
        screen.queryByRole("dialog", { name: /Helpy Interactive Tour/i })
      ).not.toBeInTheDocument();
    });
  });
});
