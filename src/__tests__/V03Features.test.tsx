import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import App from "../App";
import { createInMemoryHelpyClient } from "../api";

describe("Helpy v0.3 Commercial UX, AuthGate, Simulator & Team Admin Console", () => {
  it("shows AuthGate when unauthenticated, launches Onboarding Studio after sign-in even with existing meetings, and enters Sidebar workspace", async () => {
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

    // 2. 1-click sign-in as Team Admin
    fireEvent.click(screen.getByRole("button", { name: /Try as Team Admin/i }));

    await waitFor(() => {
      expect(signInSpy).toHaveBeenCalledWith({ mode: "demo_admin" });
      expect(
        screen.getByRole("dialog", { name: /Helpy Setup Wizard/i })
      ).toBeInTheDocument();
    });

    // 3. Complete Interactive Demo Sandbox path from Step 1 -> Step 2
    fireEvent.click(
      screen.getByRole("button", {
        name: /Interactive Demo Sandbox \(No Keys Needed\)/i,
      })
    );
    fireEvent.click(screen.getByRole("button", { name: /Continue/i }));

    fireEvent.click(
      screen.getByRole("button", { name: /Complete & Run 2-Min Demo Call/i })
    );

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

    // 4. Main workspace with Sidebar & authenticated Enterprise Admin badge is visible
    expect(
      screen.getByRole("complementary", { name: /Workspace navigation/i })
    ).toBeInTheDocument();
    expect(screen.getByText("Morgan Vance")).toBeInTheDocument();
    expect(screen.getByText("Acme Corp")).toBeInTheDocument();
  });

  it("runs 2-Minute Zero-Key Simulator from Sidebar and auto-seeds Local Demo Markdown Vault", async () => {
    const client = createInMemoryHelpyClient({
      onboardingCompleted: true,
      seedDemoData: false,
    });
    const simSpy = vi.spyOn(client, "runSimulatedMeeting");

    render(<App client={client} />);

    await waitFor(() => {
      expect(screen.getByTestId("status-pill")).toHaveTextContent("IDLE");
    });

    // Click Simulate 2-Min Call in Sidebar
    fireEvent.click(screen.getByRole("button", { name: /Simulate 2-Min Call/i }));

    await waitFor(
      () => {
        expect(simSpy).toHaveBeenCalledWith("enterprise_sales", false);
        expect(screen.getByTestId("status-pill")).toHaveTextContent(
          "READY_FOR_REVIEW"
        );
        expect(
          screen.getByText("Acme Corp Enterprise Pilot & Security Review")
        ).toBeInTheDocument();
      },
      { timeout: 2500 }
    );

    // Duration >= 2m, validated insights, and auto-seeded Local Demo Markdown Vault
    expect(screen.getByText(/2m 4s/i)).toBeInTheDocument();
    expect(screen.getByText(/Executive Summary/i)).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /Dispatch to Local Demo Markdown Vault/i })
    ).toBeInTheDocument();

    // Verify dual-speaker transcript segments (Me & Others) on Meeting tab
    fireEvent.click(screen.getByRole("button", { name: "Meeting" }));
    await waitFor(() => {
      expect(screen.getAllByText("Me").length).toBeGreaterThanOrEqual(4);
      expect(screen.getAllByText("Others").length).toBeGreaterThanOrEqual(4);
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

    // Switch to Team Admin persona from Pro preview banner
    fireEvent.click(screen.getByRole("button", { name: /Switch to Team Admin/i }));
    await waitFor(() => {
      expect(
        screen.getByRole("heading", { name: /Acme Corp · Team Admin Console/i })
      ).toBeInTheDocument();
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
