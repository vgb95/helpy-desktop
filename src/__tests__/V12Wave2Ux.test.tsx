import { useState } from "react";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import App from "../App";
import { createInMemoryHelpyClient } from "../api";
import { ErrorBoundary } from "../components/ErrorBoundary";
import type { MemoryMatch } from "../types";

describe("Helpy Wave 2 Flagship Notion/Apple UX Overhaul", () => {
  it("catches render crashes in ErrorBoundary and recovers cleanly via Recover Workspace", () => {
    let shouldCrash = true;
    function CrashableChild() {
      const [, setTick] = useState(0);
      if (shouldCrash) {
        throw new Error("Simulated unexpected WebView render error");
      }
      return (
        <button type="button" onClick={() => setTick((t) => t + 1)}>
          Workspace Healthy
        </button>
      );
    }

    render(
      <ErrorBoundary>
        <CrashableChild />
      </ErrorBoundary>
    );

    expect(screen.getByTestId("error-boundary-screen")).toBeInTheDocument();
    expect(screen.getByTestId("helpy-mascot")).toBeInTheDocument();
    expect(
      screen.getByText(/Something interrupted your workspace/i)
    ).toBeInTheDocument();

    shouldCrash = false;
    fireEvent.click(screen.getByTestId("recover-workspace-button"));

    expect(
      screen.queryByTestId("error-boundary-screen")
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Workspace Healthy" })
    ).toBeInTheDocument();
  });

  it("supports License Key sign-in on centered AuthGate and removes all 2-Min Demo buttons", async () => {
    const client = createInMemoryHelpyClient({
      initialAuthSession: null,
      onboardingCompleted: true,
      tourCompleted: true,
      seedDemoData: false,
    });
    const signInSpy = vi.spyOn(client, "signIn");

    render(<App client={client} />);

    await waitFor(() => {
      expect(
        screen.getByRole("tab", { name: /License Key/i })
      ).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("tab", { name: /License Key/i }));
    fireEvent.change(screen.getByLabelText(/License Key/i), {
      target: { value: "HLP-ENT-9988" },
    });
    fireEvent.click(screen.getByRole("button", { name: /^Sign In$/i }));

    await waitFor(() => {
      expect(signInSpy).toHaveBeenCalledWith({
        mode: "license",
        license_key: "HLP-ENT-9988",
        email: null,
      });
      expect(screen.getByTestId("welcome-greeting-card")).toBeInTheDocument();
    });

    // Empty home view has 2 cards (Start Live Meeting & New Dictated Note) and zero 2-Min Demo controls
    expect(screen.getByText("Start Live Meeting")).toBeInTheDocument();
    expect(screen.getByText("New Dictated Note")).toBeInTheDocument();
    expect(screen.queryByText(/2-Min Demo/i)).not.toBeInTheDocument();
    expect(screen.queryByText(/Simulate 2-Min Call/i)).not.toBeInTheDocument();
    expect(
      screen.queryByText(/2-Minute Interactive Preview/i)
    ).not.toBeInTheDocument();
  });

  it("blocks unpaid/canceled accounts behind Subscription Activation Required and refreshes via refreshAuthSession", async () => {
    const base = createInMemoryHelpyClient({
      initialAuthSession: {
        user_id: "usr-unpaid",
        email: "founder@acme.io",
        display_name: "Sam Founder",
        organization: "Acme",
        plan: "pro",
        role: "member",
        auth_method: "email",
        signed_in_at: Math.floor(Date.now() / 1000),
        session_secret_key: "helpy_auth_session_token",
        subscription_status: "unpaid",
        trial_days_remaining: null,
        seats_licensed: 1,
      },
      onboardingCompleted: true,
      tourCompleted: true,
      seedDemoData: false,
    });

    let paid = false;
    const client = {
      ...base,
      async refreshAuthSession() {
        const current = await base.getAuthSession();
        if (!current) {
          return null;
        }
        return {
          ...current,
          subscription_status: paid ? ("active" as const) : ("unpaid" as const),
        };
      },
    };
    const refreshSpy = vi.spyOn(client, "refreshAuthSession");

    render(<App client={client} />);

    const gate = await waitFor(() => screen.getByTestId("subscription-gate"));
    expect(gate).toBeInTheDocument();
    expect(
      screen.getByText(/Subscription Activation Required/i)
    ).toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: /Complete Checkout on Web Portal/i })
    ).toHaveAttribute("href", "http://127.0.0.1:8787/app/billing");

    // Refresh while still unpaid -> stays blocked with informative message
    fireEvent.click(screen.getByTestId("refresh-subscription-button"));
    await waitFor(() => {
      expect(refreshSpy).toHaveBeenCalledTimes(1);
      expect(
        screen.getByText(/Subscription is still pending activation/i)
      ).toBeInTheDocument();
    });

    // Mark paid and refresh -> unlocks full workspace
    paid = true;
    fireEvent.click(screen.getByTestId("refresh-subscription-button"));
    await waitFor(() => {
      expect(refreshSpy).toHaveBeenCalledTimes(2);
      expect(screen.queryByTestId("subscription-gate")).not.toBeInTheDocument();
      expect(
        screen.getByRole("complementary", { name: /Workspace navigation/i })
      ).toBeInTheDocument();
    });
  });

  it("defensively renders Rust-shape MemoryMatch (past_decisions/relevance_score) without crashing on 2nd note creation and supports Cmd+S save + Notes/Summary switcher", async () => {
    const base = createInMemoryHelpyClient({
      onboardingCompleted: true,
      tourCompleted: true,
      seedDemoData: true,
    });

    const partialRustShapeClient = {
      ...base,
      async getMeetingMemory() {
        const rustMatch = {
          meeting_id: "mtg-demo-1",
          title: "Q4 Local Privacy Architecture Sync",
          project_name: "Privacy Core",
          started_at: Math.floor(Date.now() / 1000) - 1800,
          relevance_score: 0.88,
          matched_concepts: ["keychain", "local"],
          past_decisions: ["Keep LLM unloaded during calls"],
          excerpt: "Aligned on local-first capture and Keychain isolation.",
        } as unknown as MemoryMatch;

        return {
          query_used: "privacy keychain",
          total_scanned: 1,
          matches: [rustMatch],
          open_commitments: ["Verify Obsidian vault export"],
        };
      },
    };
    const createNoteSpy = vi.spyOn(partialRustShapeClient, "createSoloNote");
    const updateTitleSpy = vi.spyOn(partialRustShapeClient, "updateMeetingTitle");

    render(<App client={partialRustShapeClient} />);

    // Create 1st note, then 2nd note — must never crash on partial MemoryMatch fields
    await waitFor(() => {
      expect(screen.getByTestId("sidebar-new-note")).toBeInTheDocument();
    });
    fireEvent.click(screen.getByTestId("sidebar-new-note"));
    await waitFor(() => {
      expect(createNoteSpy).toHaveBeenCalledTimes(1);
      expect(screen.getByTestId("note-title-input")).toHaveValue("Solo Note");
      expect(screen.getByTestId("active-memory-card")).toBeInTheDocument();
    });

    // Edit Note 1 title so we can deterministically observe Note 2 becoming active
    fireEvent.change(screen.getByTestId("note-title-input"), {
      target: { value: "First Solo Note" },
    });

    fireEvent.click(screen.getByTestId("sidebar-new-note"));
    await waitFor(() => {
      expect(createNoteSpy).toHaveBeenCalledTimes(2);
      expect(screen.getAllByTestId(/history-item-note-/).length).toBe(2);
      expect(screen.getByTestId("note-title-input")).toHaveValue("Solo Note");
      expect(screen.getByTestId("active-memory-card")).toHaveTextContent(
        "Keep LLM unloaded during calls"
      );
    });

    // Cmd+S saves title + notes
    fireEvent.change(screen.getByTestId("note-title-input"), {
      target: { value: "Second Solo Note" },
    });
    fireEvent.keyDown(window, { key: "s", metaKey: true });

    await waitFor(() => {
      expect(updateTitleSpy).toHaveBeenCalledWith(
        expect.stringMatching(/^note-/),
        "Second Solo Note"
      );
      expect(screen.getByTestId("save-status-label")).toHaveTextContent("Saved");
    });

    // Filter sidebar history & switch back to seeded meeting with Notes <-> Summary switcher
    fireEvent.change(screen.getByTestId("sidebar-history-search"), {
      target: { value: "Privacy" },
    });
    fireEvent.click(screen.getByTestId("history-item-mtg-demo-1"));

    await waitFor(() => {
      expect(screen.getByTestId("post-meeting-memory-card")).toHaveTextContent(
        "88% match"
      );
      expect(screen.getByTestId("session-view-switcher")).toBeInTheDocument();
    });

    // Toggle seamlessly from Summary -> Notes -> Summary
    fireEvent.click(screen.getByRole("button", { name: /^Notes$/i }));
    await waitFor(() => {
      expect(screen.getByLabelText("Manual Notes")).toBeInTheDocument();
      expect(screen.getByTestId("session-view-switcher")).toBeInTheDocument();
    });
  });
});
