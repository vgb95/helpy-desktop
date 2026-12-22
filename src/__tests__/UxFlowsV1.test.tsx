import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import App from "../App";
import { createInMemoryHelpyClient } from "../api";

describe("UX flows v1: destructive confirms, async errors and onboarding hand-off", () => {
  it("asks for confirmation before deleting a meeting from the sidebar", async () => {
    const client = createInMemoryHelpyClient({
      onboardingCompleted: true,
      tourCompleted: true,
      seedDemoData: true,
    });
    const deleteSpy = vi.spyOn(client, "deleteMeeting");

    render(<App client={client} />);

    await waitFor(() => {
      expect(screen.getByTestId("sidebar-history-list")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByTestId("delete-meeting-mtg-demo-1"));

    expect(deleteSpy).not.toHaveBeenCalled();
    expect(screen.getByTestId("history-item-mtg-demo-1")).toBeInTheDocument();
    expect(
      screen.getByTestId("confirm-delete-meeting-mtg-demo-1")
    ).toBeInTheDocument();

    fireEvent.click(screen.getByTestId("confirm-delete-meeting-mtg-demo-1"));

    await waitFor(() => {
      expect(deleteSpy).toHaveBeenCalledWith("mtg-demo-1");
      expect(
        screen.queryByTestId("history-item-mtg-demo-1")
      ).not.toBeInTheDocument();
    });
  });

  it("surfaces an async export failure in the analytics panel", async () => {
    const client = createInMemoryHelpyClient({
      onboardingCompleted: true,
      tourCompleted: true,
      seedDemoData: false,
    });
    vi.spyOn(client, "exportTelemetrySummary").mockRejectedValueOnce(
      new Error("Export failed on this Mac")
    );

    render(<App client={client} />);

    await waitFor(() => {
      expect(
        screen.getByRole("button", { name: "Analytics" })
      ).toBeInTheDocument();
    });
    fireEvent.click(screen.getByRole("button", { name: "Analytics" }));

    const exportButton = await screen.findByRole("button", {
      name: "Export Summary Report",
    });
    fireEvent.click(exportButton);

    expect(await screen.findByText("Export failed on this Mac")).toBeInTheDocument();
  });

  it("does not open the guided tour after skipping onboarding", async () => {
    const client = createInMemoryHelpyClient({
      onboardingCompleted: false,
      tourCompleted: false,
      seedDemoData: false,
    });

    render(<App client={client} />);

    const wizard = await screen.findByRole("dialog", {
      name: /Helpy Welcome Setup/i,
    });
    fireEvent.click(
      within(wizard).getByRole("button", { name: /Skip for Now/i })
    );

    await waitFor(() => {
      expect(
        screen.queryByRole("dialog", { name: /Helpy Welcome Setup/i })
      ).not.toBeInTheDocument();
    });
    expect(
      screen.queryByRole("dialog", { name: /Helpy Quick Walkthrough/i })
    ).not.toBeInTheDocument();
  });
});
