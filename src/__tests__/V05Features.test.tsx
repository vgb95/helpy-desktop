import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import App from "../App";
import { createInMemoryHelpyClient } from "../api";

describe("Helpy v0.6 Unified Onboarding, Real Local LLM Readiness, 7-Step Screen Tour & Companion", () => {
  it("opens straight into the workspace and displays Companion in Sidebar", async () => {
    const client = createInMemoryHelpyClient({
      onboardingCompleted: true,
      tourCompleted: true,
      seedDemoData: true,
    });

    render(<App client={client} />);

    await waitFor(() => {
      expect(
        screen.getByRole("complementary", { name: /Workspace navigation/i })
      ).toBeInTheDocument();
    });

    expect(screen.getAllByTestId("helpy-mascot").length).toBeGreaterThanOrEqual(1);
    expect(
      screen.getAllByRole("button", { name: /Ask Helpy/i }).length
    ).toBeGreaterThanOrEqual(1);
  });

  it("flows from first run -> Bundled Local LLM install -> 7-step Screen-by-Screen GuidedTour", async () => {
    const client = createInMemoryHelpyClient({
      onboardingCompleted: false,
      tourCompleted: false,
      seedDemoData: false,
    });
    const saveSettingsSpy = vi.spyOn(client, "saveSettings");
    const provisionSpy = vi.spyOn(client, "provisionLocalRuntime");

    render(<App client={client} />);

    const wizard = await waitFor(() =>
      screen.getByRole("dialog", { name: /Helpy Welcome Setup/i })
    );
    expect(within(wizard).getByTestId("onboarding-stepper")).toBeInTheDocument();

    fireEvent.click(within(wizard).getByRole("button", { name: /Continue/i }));
    expect(within(wizard).getByTestId("onboarding-llm-readiness")).toBeInTheDocument();

    fireEvent.click(
      within(wizard).getByRole("button", { name: /Download & Activate AI/i })
    );
    await waitFor(() => {
      expect(provisionSpy).toHaveBeenCalled();
      expect(within(wizard).getByTestId("onboarding-bundle-ready")).toBeInTheDocument();
    });

    fireEvent.click(within(wizard).getByRole("button", { name: /Finish Setup/i }));

    const tour = await waitFor(() =>
      screen.getByRole("dialog", { name: /Helpy Quick Walkthrough/i })
    );
    expect(
      within(tour).getByText(/Everything at your fingertips/i)
    ).toBeInTheDocument();
    expect(
      within(tour).getByText(/What you can do here/i)
    ).toBeInTheDocument();

    fireEvent.click(within(tour).getByRole("button", { name: /^Next$/i }));
    expect(
      within(tour).getByText(/Focused writing & calm call capture/i)
    ).toBeInTheDocument();

    fireEvent.click(within(tour).getByRole("button", { name: /^Next$/i }));
    expect(
      within(tour).getByText(/Your notes always come first/i)
    ).toBeInTheDocument();

    fireEvent.click(within(tour).getByRole("button", { name: /^Next$/i }));
    expect(
      within(tour).getByText(/Real summaries & 1-click follow-ups/i)
    ).toBeInTheDocument();

    fireEvent.click(within(tour).getByRole("button", { name: /^Next$/i }));
    expect(
      within(tour).getByText(/Meaningful time & speaking insights/i)
    ).toBeInTheDocument();

    fireEvent.click(within(tour).getByRole("button", { name: /^Next$/i }));
    expect(
      within(tour).getByText(/Visibility without surveillance/i)
    ).toBeInTheDocument();

    fireEvent.click(within(tour).getByRole("button", { name: /^Next$/i }));
    expect(
      within(tour).getByText(/Instant search, connected apps & Q&A/i)
    ).toBeInTheDocument();

    fireEvent.click(
      within(tour).getByRole("button", { name: /Start Using Helpy/i })
    );

    await waitFor(() => {
      expect(
        screen.queryByRole("dialog", { name: /Helpy Quick Walkthrough/i })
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

  it("does not open the guided tour when onboarding is skipped", async () => {
    const client = createInMemoryHelpyClient({
      onboardingCompleted: false,
      tourCompleted: false,
      seedDemoData: false,
    });
    const saveSettingsSpy = vi.spyOn(client, "saveSettings");

    render(<App client={client} />);

    const wizard = await waitFor(() =>
      screen.getByRole("dialog", { name: /Helpy Welcome Setup/i })
    );
    fireEvent.click(within(wizard).getByRole("button", { name: /Skip for Now/i }));

    await waitFor(() => {
      expect(
        screen.queryByRole("dialog", { name: /Helpy Welcome Setup/i })
      ).not.toBeInTheDocument();
    });
    expect(
      screen.queryByRole("dialog", { name: /Helpy Quick Walkthrough/i })
    ).not.toBeInTheDocument();
    expect(saveSettingsSpy).not.toHaveBeenCalled();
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

    const input = within(drawer).getByLabelText(/Ask Helpy/i);
    fireEvent.change(input, {
      target: { value: "What action items are still open?" },
    });
    fireEvent.click(within(drawer).getByRole("button", { name: /^Send$/i }));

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
      screen.getByRole("button", { name: /Quick Walkthrough/i })
    );
    fireEvent.click(replayBtn);

    const tour = await waitFor(() =>
      screen.getByRole("dialog", { name: /Helpy Quick Walkthrough/i })
    );
    fireEvent.click(within(tour).getByRole("button", { name: /Skip/i }));

    await waitFor(() => {
      expect(
        screen.queryByRole("dialog", { name: /Helpy Quick Walkthrough/i })
      ).not.toBeInTheDocument();
    });
  });
});
