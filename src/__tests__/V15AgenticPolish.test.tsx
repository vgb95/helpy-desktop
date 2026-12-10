import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import App from "../App";
import { createInMemoryHelpyClient } from "../api";

describe("Helpy v1.5 Agentic Actions, Local Runtime Uninstall & Zero-Mockup Admin", () => {
  it("renders offline AI upgrade banner and all 5 smart action categories in Insights", async () => {
    const client = createInMemoryHelpyClient({
      onboardingCompleted: true,
      seedDemoData: true,
    });

    await client.updateInsights("mtg-demo-1", {
      title: "Acuerdo comercial Empresa A",
      language: "es",
      executive_summary:
        "En esta llamada se reviso el alcance comercial con Empresa A y se acordo enviar el presupuesto actualizado antes de la proxima reunion.",
      key_decisions: [
        "Preparar presupuesto detallado para Empresa A",
        "Agendar llamada de seguimiento el dia 12",
      ],
      action_items: [
        {
          task: "Revisar presupuesto Empresa A y enviarlo a Marta",
          owner: "me",
          due_hint: "dia 12",
          priority: "high",
        },
      ],
      follow_up_suggestions: [],
      open_questions: [],
      email_drafts: [
        {
          recipient_name: "Marta",
          recipient_email: "marta@empresa-a.example",
          subject: "Propuesta comercial Empresa A",
          body: "Hola Marta,\n\nTal como acordamos hoy, te comparto los siguientes pasos para cerrar el alcance esta semana.\n\nUn abrazo",
          context_reason: "Seguimiento comercial",
        },
      ],
      calendar_events: [
        {
          title: "Seguimiento Empresa A",
          start_iso: "2026-12-12T10:00:00",
          end_iso: "2026-12-12T10:30:00",
          duration_minutes: 30,
          attendees: ["Marta"],
          attendee_emails: ["marta@empresa-a.example"],
          location: "Videollamada",
          notes: "Revision final de propuesta",
        },
      ],
      message_drafts: [
        {
          channel: "whatsapp",
          recipient: "Marta",
          message: "Marta, te acabo de dejar preparado el presupuesto de Empresa A.",
          context_reason: "Aviso rapido por WhatsApp",
        },
      ],
      proposal_drafts: [
        {
          client_name: "Empresa A",
          title: "Presupuesto Empresa A - Fase 1",
          scope_summary: "Despliegue privado e integracion inicial para el equipo comercial.",
          deliverables: [
            "Licencias desktop locales",
            "Conectores de calendario y correo",
          ],
          pricing_notes: "Cuota mensual segun seats activos.",
          next_step: "Validar alcance el dia 12",
          markdown_body: "# Presupuesto Empresa A\n\n- Licencias desktop locales",
        },
      ],
      reminder_tasks: [
        {
          title: "Revisar presupuesto",
          due_iso: "2026-12-12T09:00:00",
          priority: "high",
          target: "apple_reminders",
          notes: "Confirmar tarifas antes de la llamada",
        },
      ],
      generation_source: "offline_structured",
    });

    const executeActionSpy = vi.spyOn(client, "executeActionCard");
    const executeReminderSpy = vi.spyOn(client, "executeReminderAction");

    render(<App client={client} />);

    await waitFor(() => {
      expect(screen.getByTestId("history-item-mtg-demo-1")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: /^Insights$/i }));

    await waitFor(() => {
      expect(screen.getByTestId("offline-ai-upgrade-banner")).toBeInTheDocument();
      expect(screen.getByTestId("smart-actions-capabilities")).toBeInTheDocument();
      expect(screen.getByTestId("smart-email-card-0")).toBeInTheDocument();
      expect(screen.getByTestId("smart-calendar-card-0")).toBeInTheDocument();
      expect(screen.getByTestId("smart-message-card-0")).toBeInTheDocument();
      expect(screen.getByTestId("smart-proposal-card-0")).toBeInTheDocument();
      expect(screen.getByTestId("smart-reminder-card-0")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByTestId("smart-message-exec-0"));
    await waitFor(() => {
      expect(executeActionSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          target: "whatsapp",
          title: "Marta (whatsapp)",
        })
      );
      expect(screen.getByTestId("smart-message-receipt-0")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByTestId("smart-reminder-exec-0-linear"));
    await waitFor(() => {
      expect(executeReminderSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          target: "linear",
          title: "Revisar presupuesto",
        })
      );
      expect(screen.getByTestId("smart-reminder-receipt-0")).toBeInTheDocument();
    });
  });

  it("supports two-step Uninstall Local AI Runtime in History & Settings", async () => {
    const client = createInMemoryHelpyClient({
      onboardingCompleted: true,
      seedDemoData: true,
    });
    await client.provisionLocalRuntime("helpy-pro-local");
    const uninstallSpy = vi.spyOn(client, "uninstallLocalAiRuntime");

    render(<App client={client} />);

    await waitFor(() => {
      expect(screen.getByTestId("sidebar-history-list")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: /History & Settings/i }));

    await waitFor(() => {
      expect(screen.getByTestId("uninstall-local-ai-button")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByTestId("uninstall-local-ai-button"));
    fireEvent.click(screen.getByTestId("confirm-uninstall-local-ai-button"));

    await waitFor(() => {
      expect(uninstallSpy).toHaveBeenCalledTimes(1);
      expect(screen.getByTestId("uninstall-local-ai-feedback")).toHaveTextContent(
        "1930 MB"
      );
    });
  });

  it("renders clean zero-mockup Team Admin Console with live user telemetry only", async () => {
    const client = createInMemoryHelpyClient({
      onboardingCompleted: true,
      seedDemoData: true,
    });
    const overviewSpy = vi.spyOn(client, "getTeamAdminOverview");

    render(<App client={client} />);

    await waitFor(() => {
      expect(screen.getByTestId("sidebar-history-list")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Admin Console" }));

    await waitFor(() => {
      expect(overviewSpy).toHaveBeenCalled();
      expect(screen.getByText("You (Live Local)")).toBeInTheDocument();
    });

    expect(screen.queryByText("Enterprise Account Exec")).not.toBeInTheDocument();
    expect(screen.queryByText("Solutions Architect")).not.toBeInTheDocument();
    expect(screen.queryByText("Customer Success Lead")).not.toBeInTheDocument();
  });

  it("defaults AuthGate to License Key activation and unlocks Helpy v1 with HLP-V1 key", async () => {
    const client = createInMemoryHelpyClient({
      initialAuthSession: null,
      onboardingCompleted: true,
      tourCompleted: true,
      seedDemoData: false,
    });
    const signInSpy = vi.spyOn(client, "signIn");

    render(<App client={client} />);

    const licenseInput = await waitFor(() => screen.getByLabelText(/License Key/i));
    expect(screen.getByRole("tab", { name: /License Key/i })).toHaveAttribute(
      "aria-selected",
      "true"
    );

    fireEvent.change(licenseInput, { target: { value: "HLP-V1-2026-ABCD" } });
    fireEvent.change(screen.getByLabelText(/Email for Receipt/i), {
      target: { value: "founder@studio.es" },
    });
    fireEvent.click(screen.getByRole("button", { name: /^Unlock Helpy$/i }));

    await waitFor(() => {
      expect(signInSpy).toHaveBeenCalledWith({
        mode: "license",
        license_key: "HLP-V1-2026-ABCD",
        email: "founder@studio.es",
      });
      expect(screen.getByTestId("welcome-greeting-card")).toBeInTheDocument();
      expect(screen.queryByTestId("subscription-gate")).not.toBeInTheDocument();
    });
  });

  it("renders centered Adaptive Focus canvas with Quick Starters and toggles live transcript drawer cleanly", async () => {
    const client = createInMemoryHelpyClient({
      onboardingCompleted: true,
      tourCompleted: true,
      seedDemoData: false,
    });

    render(<App client={client} />);

    const newNoteBtns = await waitFor(() =>
      screen.getAllByRole("button", { name: /New Solo Note/i })
    );
    fireEvent.click(newNoteBtns[0]);

    const startersRow = await waitFor(() =>
      screen.getByTestId("quick-starters-row")
    );
    expect(startersRow).toBeInTheDocument();
    expect(screen.queryByTestId("meter-mic")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /1-on-1/i }));
    await waitFor(() => {
      const editor = screen.getByLabelText(/Manual Notes/i) as HTMLTextAreaElement;
      expect(editor.value).toContain("Blockers");
      expect(screen.queryByTestId("quick-starters-row")).not.toBeInTheDocument();
    });

    fireEvent.click(screen.getByTestId("toggle-transcript-drawer-button"));
    expect(screen.getByText(/Waiting for someone to speak/i)).toBeInTheDocument();
  });

  it("shows '--' instead of misleading zeros on empty analytics and toggles 14-day Minutes/Meetings units", async () => {
    const client = createInMemoryHelpyClient({
      onboardingCompleted: true,
      tourCompleted: true,
      seedDemoData: false,
    });

    render(<App client={client} />);

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Analytics" })).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Analytics" }));

    await waitFor(() => {
      expect(screen.getByText(/Last 14 Days Activity/i)).toBeInTheDocument();
    });
    expect(screen.getAllByText("--").length).toBeGreaterThanOrEqual(2);

    const meetingsToggle = screen.getByRole("button", { name: /^Meetings$/i });
    fireEvent.click(meetingsToggle);
    expect(meetingsToggle).toHaveAttribute("aria-pressed", "true");
  });
});
