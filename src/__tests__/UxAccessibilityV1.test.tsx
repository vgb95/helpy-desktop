import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import { CommandPalette } from "../components/CommandPalette";
import { GuidedTour } from "../components/GuidedTour";
import { HelpyCompanion } from "../components/HelpyCompanion";
import type { CompanionReply } from "../types";

function PaletteHarness({ onOpenOnboarding }: { onOpenOnboarding: () => void }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Open palette
      </button>
      <CommandPalette
        isOpen={open}
        isRecording={false}
        onClose={() => setOpen(false)}
        onSearchMeetings={async () => []}
        onSelectMeeting={() => undefined}
        onNavigateTab={() => undefined}
        onToggleRecording={() => undefined}
        onOpenOnboarding={onOpenOnboarding}
        onRunAudioTest={() => undefined}
      />
    </>
  );
}

const companionReply: CompanionReply = {
  answer: "You have one open action item.",
  mood: "happy",
  source_mode: "local",
  cited_meeting_ids: [],
  suggested_actions: [],
};

describe("UxAccessibilityV1 dialog focus, keyboard navigation and live regions", () => {
  it("moves the palette highlight with ArrowDown, runs it with Enter and restores focus to the trigger", () => {
    const onOpenOnboarding = vi.fn();
    render(<PaletteHarness onOpenOnboarding={onOpenOnboarding} />);

    const trigger = screen.getByRole("button", { name: "Open palette" });
    trigger.focus();
    fireEvent.click(trigger);

    const input = screen.getByRole("searchbox");
    expect(input).toHaveFocus();

    fireEvent.keyDown(input, { key: "ArrowDown" });
    const highlighted = screen.getByRole("option", {
      name: /Open Private AI Setup/i,
    });
    expect(highlighted).toHaveAttribute("aria-selected", "true");
    expect(input).toHaveAttribute(
      "aria-activedescendant",
      "command-option-action-open-onboarding"
    );

    fireEvent.keyDown(input, { key: "Enter" });
    expect(onOpenOnboarding).toHaveBeenCalledTimes(1);
    expect(trigger).toHaveFocus();

    // Reopen and close with Escape: focus must return to the trigger again.
    fireEvent.click(trigger);
    const reopenedInput = screen.getByRole("searchbox");
    expect(reopenedInput).toHaveFocus();
    fireEvent.keyDown(reopenedInput, { key: "Escape" });
    expect(screen.queryByRole("searchbox")).not.toBeInTheDocument();
    expect(trigger).toHaveFocus();
  });

  it("announces companion replies in a log region and closes the drawer with Escape", () => {
    const onClose = vi.fn();
    render(
      <HelpyCompanion
        isOpen
        isRecording={false}
        activeMeetingId={null}
        onToggleOpen={() => undefined}
        onClose={onClose}
        onAskCompanion={async () => companionReply}
        onSelectMeeting={() => undefined}
        onTriggerAction={() => undefined}
      />
    );

    const drawer = screen.getByTestId("companion-drawer");
    expect(within(drawer).getByRole("log")).toBeInTheDocument();
    expect(drawer).toHaveAttribute("aria-modal", "true");

    const input = screen.getByLabelText("Ask Helpy");
    expect(input).toHaveFocus();
    fireEvent.keyDown(input, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("keeps Escape closing the guided tour through the shared dialog hook", async () => {
    const onComplete = vi.fn();
    render(
      <GuidedTour
        isOpen
        onNavigateTab={() => undefined}
        onComplete={onComplete}
      />
    );

    const dialog = screen.getByRole("dialog", {
      name: /Helpy Quick Walkthrough/i,
    });
    expect(dialog).toContainElement(document.activeElement as HTMLElement);

    fireEvent.keyDown(document.activeElement as HTMLElement, { key: "Escape" });
    await waitFor(() => expect(onComplete).toHaveBeenCalledTimes(1));
  });
});
