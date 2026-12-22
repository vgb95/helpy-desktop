import { useState } from "react";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import App from "../App";
import { createInMemoryHelpyClient } from "../api";
import { ErrorBoundary } from "../components/ErrorBoundary";
import type { MemoryMatch } from "../types";

describe("Helpy Wave 2 Flagship Notion/Apple UX Overhaul", () => {
  afterEach(() => {
    vi.unstubAllEnvs();
  });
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
