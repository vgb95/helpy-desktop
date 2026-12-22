import { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  Check,
  CheckCircle2,
  Clock,
  Copy,
  Cpu,
  Link2,
  Mail,
  MessageSquare,
  RefreshCw,
  Send,
  Sparkles,
  Trash2,
  X,
} from "lucide-react";
import { useI18n } from "../i18n";
import type {
  ActionCardExecutionReceipt,
  ActionOwner,
  ActionPriority,
  CalendarActionRequest,
  Connector,
  DispatchLog,
  DispatchReceipt,
  EmailActionRequest,
  FollowUpSuggestion,
  Meeting,
  MeetingInsights,
  MemoryRecallResponse,
  ReminderActionRequest,
  ResolvedContact,
  ShareLinkReceipt,
  SuggestionType,
  TranscriptSegment,
} from "../types";
import { HelpyMascot } from "./HelpyMascot";
import { SmartActionCards } from "./SmartActionCards";
import { StatusBadge } from "./StatusBadge";
import { formatHumanDuration } from "../utils/format";
import { useDialogFocus } from "../hooks/useDialogFocus";

const ACTION_CARD_TARGETS = [
  { id: "slack", labelKey: "insights.execSlack" },
  { id: "teams", labelKey: "insights.execTeams" },
  { id: "gmail", labelKey: "insights.execGmail" },
  { id: "outlook", labelKey: "insights.execOutlook" },
  { id: "whatsapp", labelKey: "insights.execWhatsApp" },
  { id: "linear", labelKey: "insights.execLinear" },
  { id: "jira", labelKey: "insights.execJira" },
] as const;

interface PostMeetingViewProps {
  meeting: Meeting | null;
  projectName?: string | null;
  segments: TranscriptSegment[];
  actionChecks: boolean[];
  dispatchLogs: DispatchLog[];
  connectors: Connector[];
  memoryRecall?: MemoryRecallResponse | null;
  onRetryMeeting: (meetingId: string) => Promise<void>;
  onUpdateInsights: (
    meetingId: string,
    insights: MeetingInsights,
    actionChecks: boolean[]
  ) => Promise<void>;
  onDispatchMeeting: (params: {
    meetingId: string;
    connectorId: string;
    renderedOverride?: string | null;
    dryRun: boolean;
    force: boolean;
  }) => Promise<DispatchReceipt>;
  onPublishShareLink?: (meetingId: string) => Promise<ShareLinkReceipt>;
  onExecuteActionCard?: (params: {
    meetingId: string;
    target: string;
    title: string;
    body: string;
    priority?: string | null;
  }) => Promise<ActionCardExecutionReceipt>;
  onSearchContacts?: (query: string) => Promise<ResolvedContact[]>;
  onSaveContact?: (
    displayName: string,
    email: string,
    organization?: string | null
  ) => Promise<ResolvedContact>;
  onExecuteEmailAction?: (
    request: EmailActionRequest
  ) => Promise<ActionCardExecutionReceipt>;
  onExecuteCalendarAction?: (
    request: CalendarActionRequest
  ) => Promise<ActionCardExecutionReceipt>;
  onExecuteReminderAction?: (
    request: ReminderActionRequest
  ) => Promise<ActionCardExecutionReceipt>;
  onSyncMacOsContacts?: () => Promise<ResolvedContact[]>;
  onOpenOnboarding?: () => void;
  onSetMeetingProject?: (meetingId: string, projectName: string) => Promise<string>;
  onBackToNotes?: () => void;
  onGenerateNoteInsights?: (meetingId: string) => void;
  onClearInsights?: (meetingId: string) => Promise<void> | void;
  onDeleteMeeting?: (meetingId: string) => Promise<void> | void;
  isAiGenerating?: boolean;
}

const SUGGESTION_STYLE: Record<SuggestionType, { labelKey: string; badge: string }> = {
  email_draft: {
    labelKey: "insights.suggestionEmailDraft",
    badge:
      "border-indigo-200 bg-indigo-50 text-indigo-700 dark:border-indigo-500/30 dark:bg-indigo-500/15 dark:text-indigo-300",
  },
  chat_message: {
    labelKey: "insights.suggestionChatMessage",
    badge:
      "border-emerald-200 bg-emerald-50 text-emerald-700 dark:border-emerald-500/30 dark:bg-emerald-500/15 dark:text-emerald-300",
  },
  question_unresolved: {
    labelKey: "insights.suggestionQuestionUnresolved",
    badge:
      "border-amber-200 bg-amber-50 text-amber-700 dark:border-amber-500/30 dark:bg-amber-500/15 dark:text-amber-300",
  },
  risk_alert: {
    labelKey: "insights.suggestionRiskAlert",
    badge:
      "border-rose-200 bg-rose-50 text-rose-700 dark:border-rose-500/30 dark:bg-rose-500/15 dark:text-rose-300",
  },
};

const PRIORITY_STYLES: Record<ActionPriority, string> = {
  high: "bg-rose-100 text-rose-800 dark:bg-rose-500/20 dark:text-rose-300",
  medium: "bg-amber-100 text-amber-800 dark:bg-amber-500/20 dark:text-amber-300",
  low: "bg-stone-100 text-stone-700 dark:bg-zinc-800 dark:text-zinc-300",
};

export function PostMeetingView({
  meeting,
  projectName = null,
  segments,
  actionChecks,
  dispatchLogs,
  connectors,
  memoryRecall = null,
  onRetryMeeting,
  onUpdateInsights,
  onDispatchMeeting,
  onPublishShareLink,
  onExecuteActionCard,
  onSearchContacts,
  onSaveContact,
  onSyncMacOsContacts,
  onExecuteEmailAction,
  onExecuteCalendarAction,
  onExecuteReminderAction,
  onOpenOnboarding,
  onSetMeetingProject,
  onBackToNotes,
  onGenerateNoteInsights,
  onClearInsights,
  onDeleteMeeting,
  isAiGenerating = false,
}: PostMeetingViewProps) {
  const { t } = useI18n();
  const [confirmClearSummary, setConfirmClearSummary] = useState(false);
  const [confirmDeleteNote, setConfirmDeleteNote] = useState(false);
  const parsedInsights = useMemo<MeetingInsights | null>(() => {
    if (!meeting?.insights_json) {
      return null;
    }
    try {
      return JSON.parse(meeting.insights_json) as MeetingInsights;
    } catch {
      return null;
    }
  }, [meeting?.insights_json]);

  const [insightsDraft, setInsightsDraft] = useState<MeetingInsights | null>(parsedInsights);
  const [checksDraft, setChecksDraft] = useState<boolean[]>(actionChecks);
  const [editingSummary, setEditingSummary] = useState(false);

  const [shareBusy, setShareBusy] = useState(false);
  const [shareReceipt, setShareReceipt] = useState<ShareLinkReceipt | null>(null);
  const [shareError, setShareError] = useState<string | null>(null);

  const [projectInput, setProjectInput] = useState("");
  const [projectStatus, setProjectStatus] = useState<string | null>(null);
  const [projectError, setProjectError] = useState<string | null>(null);
  const [actionBusy, setActionBusy] = useState<string | null>(null);
  const [actionReceipt, setActionReceipt] = useState<ActionCardExecutionReceipt | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [copiedDraftIdx, setCopiedDraftIdx] = useState<number | null>(null);

  const [modalConnector, setModalConnector] = useState<Connector | null>(null);
  const [previewBody, setPreviewBody] = useState("");
  const [forceResend, setForceResend] = useState(false);
  const [modalStatus, setModalStatus] = useState<string | null>(null);
  const [modalBusy, setModalBusy] = useState(false);
  const dispatchDialogRef = useDialogFocus({
    active: modalConnector !== null,
    onClose: () => setModalConnector(null),
  });

  useEffect(() => {
    setInsightsDraft(parsedInsights);
  }, [parsedInsights]);

  useEffect(() => {
    setChecksDraft(actionChecks);
  }, [actionChecks]);

  useEffect(() => {
    setShareReceipt(null);
    setShareError(null);
    setProjectInput(projectName && projectName !== "General" ? projectName : "");
    setProjectStatus(null);
    setActionReceipt(null);
    setActionError(null);
    setConfirmClearSummary(false);
    setConfirmDeleteNote(false);
  }, [meeting?.id, projectName]);

  const safeConnectors = useMemo(() => connectors ?? [], [connectors]);
  const connectorNameById = useMemo(
    () => new Map(safeConnectors.map((c) => [c.id, c.name])),
    [safeConnectors]
  );

  if (!meeting) {
    return (
      <section className="flex flex-col items-center justify-center gap-3 rounded-3xl border border-line bg-white p-10 text-center shadow-xs dark:border-zinc-800 dark:bg-zinc-900/80">
        <HelpyMascot mood="happy" size="md" showGlow />
        <p className="max-w-md text-sm text-stone-600 dark:text-zinc-400">
          {t("insights.emptySelect")}
        </p>
      </section>
    );
  }

  const safeSegments = segments ?? [];
  const safeDispatchLogs = dispatchLogs ?? [];
  const safeChecks = checksDraft ?? [];
  const enabledConnectors = safeConnectors.filter((c) => c.enabled);

  // Compute per-meeting telemetry summary strip
  const isSoloNote = meeting.id.startsWith("note-") && safeSegments.length === 0;
  const durationSec =
    meeting.ended_at != null
      ? Math.max(0, meeting.ended_at - meeting.started_at)
      : Math.floor(safeSegments.reduce((max, s) => Math.max(max, s.end_ms), 0) / 1000);
  const meTalkMs = safeSegments
    .filter((s) => s.speaker === "me")
    .reduce((sum, s) => sum + Math.max(0, s.end_ms - s.start_ms), 0);
  const othersTalkMs = safeSegments
    .filter((s) => s.speaker === "others")
    .reduce((sum, s) => sum + Math.max(0, s.end_ms - s.start_ms), 0);
  const totalTalkMs = meTalkMs + othersTalkMs;
  const meTalkPct = totalTalkMs > 0 ? Math.round((meTalkMs / totalTalkMs) * 100) : null;
  const firstSentAt = safeDispatchLogs
    .filter((l) => l.status === "SENT" && l.sent_at != null)
    .reduce<number | null>(
      (min, l) => (min == null ? l.sent_at! : Math.min(min, l.sent_at!)),
      null
    );
  const followUpSpeed =
    meeting.ended_at != null && firstSentAt != null
      ? formatHumanDuration(Math.max(0, firstSentAt - meeting.ended_at))
      : t("insights.pending");
  const memoryMatches = memoryRecall?.matches ?? [];

  const handleCreateShareLink = async () => {
    if (!onPublishShareLink) {
      return;
    }
    setShareBusy(true);
    setShareError(null);
    try {
      const receipt = await onPublishShareLink(meeting.id);
      setShareReceipt(receipt);
    } catch (err) {
      setShareError(err instanceof Error ? err.message : String(err));
    } finally {
      setShareBusy(false);
    }
  };

  const handleSaveProject = async () => {
    if (!onSetMeetingProject) {
      return;
    }
    setProjectError(null);
    try {
      const savedName = await onSetMeetingProject(meeting.id, projectInput);
      setProjectInput(savedName);
      setProjectStatus(`${t("insights.projectSaved")}: ${savedName}`);
    } catch (err) {
      setProjectStatus(null);
      setProjectError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleRunActionCard = async (
    target: string,
    title: string,
    body: string,
    priority?: string | null
  ) => {
    if (!onExecuteActionCard) {
      return;
    }
    const key = `${target}:${title}`;
    setActionBusy(key);
    setActionError(null);
    try {
      const receipt = await onExecuteActionCard({
        meetingId: meeting.id,
        target,
        title,
        body,
        priority: priority ?? null,
      });
      setActionReceipt(receipt);
    } catch (err) {
      setActionError(err instanceof Error ? err.message : String(err));
    } finally {
      setActionBusy(null);
    }
  };

  const handleCopyDraft = async (idx: number, title: string, content: string) => {
    const fullText = `${title}\n\n${content}`;
    if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(fullText);
    }
    setCopiedDraftIdx(idx);
    window.setTimeout(() => setCopiedDraftIdx(null), 1500);
  };

  const handleSaveInsights = async (
    nextInsights: MeetingInsights,
    nextChecks: boolean[]
  ) => {
    const previousInsights = insightsDraft;
    const previousChecks = checksDraft;
    setInsightsDraft(nextInsights);
    setChecksDraft(nextChecks);
    setActionError(null);
    try {
      await onUpdateInsights(meeting.id, nextInsights, nextChecks);
    } catch (err) {
      setInsightsDraft(previousInsights);
      setChecksDraft(previousChecks);
      setActionError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleToggleCheck = async (index: number) => {
    if (!insightsDraft) {
      return;
    }
    const nextChecks = insightsDraft.action_items.map((_, i) =>
      i === index ? !checksDraft[i] : Boolean(checksDraft[i])
    );
    await handleSaveInsights(insightsDraft, nextChecks);
  };

  const handleUpdateOwner = async (index: number, owner: ActionOwner) => {
    if (!insightsDraft) {
      return;
    }
    const nextItems = insightsDraft.action_items.map((item, i) =>
      i === index ? { ...item, owner } : item
    );
    await handleSaveInsights({ ...insightsDraft, action_items: nextItems }, checksDraft);
  };

  const handleUpdatePriority = async (index: number, priority: ActionPriority) => {
    if (!insightsDraft) {
      return;
    }
    const nextItems = insightsDraft.action_items.map((item, i) =>
      i === index ? { ...item, priority } : item
    );
    await handleSaveInsights({ ...insightsDraft, action_items: nextItems }, checksDraft);
  };

  const openPreviewModal = async (
    connector: Connector,
    initialOverride?: string
  ) => {
    setModalConnector(connector);
    setForceResend(false);
    setModalStatus(null);

    if (initialOverride !== undefined) {
      setPreviewBody(initialOverride);
      return;
    }

    setModalBusy(true);
    try {
      const receipt = await onDispatchMeeting({
        meetingId: meeting.id,
        connectorId: connector.id,
        renderedOverride: null,
        dryRun: true,
        force: false,
      });
      setPreviewBody(receipt.preview_body);
      setModalStatus(receipt.summary);
    } catch (err) {
      setModalStatus(err instanceof Error ? err.message : String(err));
    } finally {
      setModalBusy(false);
    }
  };

  const handleDraftSuggestion = async (suggestion: FollowUpSuggestion) => {
    const preferred =
      suggestion.type === "email_draft"
        ? enabledConnectors.find((c) =>
            ["email_draft", "smtp", "gmail_oauth", "graph_oauth"].includes(
              c.connector_type
            )
          ) ?? enabledConnectors[0]
        : enabledConnectors.find((c) =>
            ["slack_webhook", "teams_webhook", "telegram", "whatsapp", "webhook"].includes(
              c.connector_type
            )
          ) ?? enabledConnectors[0];

    if (!preferred) {
      setModalStatus(t("insights.noConnectors"));
      return;
    }

    const formatted = `# ${suggestion.title}\n\n${suggestion.suggested_content}`;
    await openPreviewModal(preferred, formatted);
  };

  const handleRunModalDispatch = async (dryRun: boolean) => {
    if (!modalConnector) {
      return;
    }
    setModalBusy(true);
    try {
      const receipt = await onDispatchMeeting({
        meetingId: meeting.id,
        connectorId: modalConnector.id,
        renderedOverride: previewBody,
        dryRun,
        force: forceResend,
      });
      setModalStatus(receipt.summary);
      if (!dryRun) {
        setPreviewBody(receipt.preview_body);
      }
    } catch (err) {
      setModalStatus(err instanceof Error ? err.message : String(err));
    } finally {
      setModalBusy(false);
    }
  };

  const keyDecisionsList = insightsDraft?.key_decisions ?? [];
  const actionItemsList = insightsDraft?.action_items ?? [];
  const emailDraftsList = insightsDraft?.email_drafts ?? [];
  const calendarEventsList = insightsDraft?.calendar_events ?? [];
  const messageDraftsList = insightsDraft?.message_drafts ?? [];
  const proposalDraftsList = insightsDraft?.proposal_drafts ?? [];
  const reminderTasksList = insightsDraft?.reminder_tasks ?? [];
  const hasAnySmartAction =
    emailDraftsList.length > 0 ||
    calendarEventsList.length > 0 ||
    messageDraftsList.length > 0 ||
    proposalDraftsList.length > 0 ||
    reminderTasksList.length > 0;
  const generationSource = insightsDraft?.generation_source ?? null;
  const isLocalLlmSource = Boolean(generationSource?.startsWith("local_llm:"));
  const isCloudLlmSource = Boolean(generationSource?.startsWith("cloud_llm:"));
  const llmSourceModel = isLocalLlmSource
    ? generationSource!.slice("local_llm:".length)
    : isCloudLlmSource
      ? generationSource!.slice("cloud_llm:".length)
      : "";
  const hasSmtpConnector = enabledConnectors.some(
    (c) => c.connector_type.toLowerCase() === "smtp"
  );
  const suggestionsList = insightsDraft?.follow_up_suggestions ?? [];
  const visibleSuggestionsList =
    emailDraftsList.length > 0
      ? suggestionsList.filter((s) => s.type !== "email_draft")
      : suggestionsList;
  const openQuestionsList = insightsDraft?.open_questions ?? [];
  const totalActionCount = actionItemsList.length;
  const completedActionCount = safeChecks
    .slice(0, totalActionCount)
    .filter(Boolean).length;
  const completionPct =
    totalActionCount > 0 ? Math.round((completedActionCount / totalActionCount) * 100) : 0;

  return (
    <div className="space-y-4">
      {onBackToNotes && (
        <div className="flex items-center justify-between gap-3">
          <div
            data-testid="session-view-switcher"
            className="inline-flex items-center gap-0.5 rounded-full border border-line bg-white p-0.5 shadow-2xs dark:border-zinc-800 dark:bg-zinc-900"
          >
            <button
              type="button"
              aria-pressed="false"
              onClick={onBackToNotes}
              className="rounded-full px-3 py-1 text-xs font-medium text-muted hover:text-ink dark:text-zinc-400 dark:hover:text-zinc-100"
            >
              {t("meeting.viewNotes")}
            </button>
            <button
              type="button"
              aria-pressed="true"
              className="rounded-full bg-ink px-3 py-1 text-xs font-semibold text-white dark:bg-indigo-600"
            >
              {t("meeting.viewSummary")}
            </button>
          </div>
        </div>
      )}
      {meeting.status === "FAILED" && (
        <section
          role="alert"
          className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-red-200 bg-red-50 p-4 text-red-900 dark:border-red-500/40 dark:bg-red-500/10 dark:text-red-200"
        >
          <div className="flex items-start gap-3">
            <AlertTriangle className="mt-0.5 h-5 w-5 shrink-0 text-red-500" aria-hidden="true" />
            <div>
              <p className="text-sm font-semibold">
                {t("insights.failedAt", {
                  status: meeting.last_valid_status ?? "UNKNOWN",
                })}
              </p>
              <p className="mt-0.5 text-xs text-red-700 dark:text-red-300">
                {meeting.last_error ?? t("insights.failedFallback")}
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={() => void onRetryMeeting(meeting.id)}
            className="inline-flex items-center gap-1.5 rounded-lg bg-red-600 px-3.5 py-2 text-xs font-semibold text-white hover:bg-red-500"
          >
            <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
            {t("insights.retry")}
          </button>
        </section>
      )}

      {!isSoloNote && (
        <section className="grid gap-4 rounded-3xl border border-line bg-white p-5 shadow-xs sm:grid-cols-3 dark:border-zinc-800 dark:bg-zinc-900/80">
          <div className="flex items-center gap-2.5">
            <Clock className="h-4 w-4 text-indigo-400" aria-hidden="true" />
            <div>
              <p className="text-[11px] text-stone-500 dark:text-zinc-400">
                {t("insights.duration")}
              </p>
              <p className="font-mono text-sm font-semibold text-stone-900 dark:text-zinc-100">
                {durationSec > 0 ? formatHumanDuration(durationSec) : t("insights.pending")}
              </p>
            </div>
          </div>
          <div>
            <div className="flex items-center justify-between text-[11px] text-stone-500 dark:text-zinc-400">
              <span>{t("insights.talkToListen")}</span>
              <span className="font-mono">
                {meTalkPct == null
                  ? t("insights.pending")
                  : `${t("insights.meShort")} ${meTalkPct}% / ${t("insights.othersShort")} ${100 - meTalkPct}%`}
              </span>
            </div>
            <div className="mt-1.5 flex h-2 w-full overflow-hidden rounded-full bg-stone-200 dark:bg-zinc-800">
              {meTalkPct != null && (
                <>
                  <div className="bg-emerald-500" style={{ width: `${meTalkPct}%` }} />
                  <div className="bg-indigo-500" style={{ width: `${100 - meTalkPct}%` }} />
                </>
              )}
            </div>
          </div>
          <div className="sm:text-right">
            <p className="text-[11px] text-stone-500 dark:text-zinc-400">
              {t("insights.followUpSpeed")}
            </p>
            <p className="font-mono text-sm font-semibold text-amber-600 dark:text-amber-400">
              {followUpSpeed}
            </p>
          </div>
        </section>
      )}

      {!insightsDraft ? (
        <section className="rounded-3xl border border-line bg-white p-8 text-center shadow-2xs dark:border-zinc-800 dark:bg-zinc-900/80">
          <Sparkles className="mx-auto mb-2 h-6 w-6 text-brand" aria-hidden="true" />
          <h2 className="text-base font-semibold text-ink dark:text-zinc-100">
            {t("insights.noInsightsTitle")}
          </h2>
          <p className="mx-auto mt-1 max-w-md text-sm text-muted dark:text-zinc-400">
            {t("insights.noInsightsBody")}
          </p>
          <div className="mt-5 flex flex-wrap items-center justify-center gap-2.5">
            {onGenerateNoteInsights && (
              <button
                type="button"
                data-testid="generate-summary-button"
                disabled={
                  isAiGenerating ||
                  (!meeting.manual_notes.trim() && safeSegments.length === 0)
                }
                onClick={() => onGenerateNoteInsights(meeting.id)}
                className="inline-flex items-center gap-1.5 rounded-full bg-brand px-4 py-2 text-xs font-semibold text-white shadow-2xs transition hover:bg-blue-600 disabled:opacity-45"
              >
                <Sparkles className="h-3.5 w-3.5" aria-hidden="true" />
                {isAiGenerating
                  ? t("meeting.enhancingWithAi")
                  : t("meeting.generateSummaryCta")}
              </button>
            )}
            {onBackToNotes && (
              <button
                type="button"
                onClick={onBackToNotes}
                className="rounded-full border border-line bg-paper px-4 py-2 text-xs font-semibold text-ink transition hover:bg-[#EFECE6] hover:text-ink dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-200 dark:hover:bg-zinc-700 dark:hover:text-zinc-100"
              >
                {t("insights.backToNotes")}
              </button>
            )}
          </div>
        </section>
      ) : (
        <>
          <section className="rounded-3xl border border-line bg-white p-6 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/80">
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div>
                <h2 className="text-xl font-bold tracking-tight text-ink dark:text-zinc-100">
                  {insightsDraft.title}
                </h2>
                {!isSoloNote && durationSec > 0 && (
                  <p className="mt-0.5 text-xs font-medium text-muted dark:text-zinc-400">
                    {formatHumanDuration(durationSec)}
                  </p>
                )}
              </div>
              <div className="flex flex-wrap items-center gap-2">
                {onSetMeetingProject && (
                  <div className="flex items-center gap-1.5">
                    <input
                      id="meeting-project-input"
                      aria-label={t("insights.projectTagLabel")}
                      type="text"
                      value={projectInput}
                      onChange={(e) => setProjectInput(e.target.value)}
                      placeholder={t("insights.projectPlaceholder")}
                      className="w-36 rounded-lg border border-stone-200 bg-stone-50 px-2.5 py-1 text-xs text-stone-900 focus:border-indigo-500 focus:outline-none dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                    />
                    <button
                      type="button"
                      onClick={() => void handleSaveProject()}
                      className="rounded-lg border border-stone-200 px-2.5 py-1 text-xs font-medium text-stone-700 hover:bg-stone-50 dark:border-zinc-700 dark:text-zinc-200 dark:hover:bg-zinc-800"
                    >
                      {t("insights.saveProject")}
                    </button>
                  </div>
                )}
                {onPublishShareLink && (
                  <button
                    type="button"
                    disabled={shareBusy}
                    onClick={() => void handleCreateShareLink()}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-indigo-500/40 bg-indigo-500/10 px-3 py-1.5 text-xs font-semibold text-indigo-700 hover:bg-indigo-500/20 disabled:opacity-50 dark:text-indigo-300"
                  >
                    <Link2 className="h-3.5 w-3.5" aria-hidden="true" />
                    {shareBusy
                      ? t("insights.creatingShareLink")
                      : t("insights.createShareLink")}
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => setEditingSummary((prev) => !prev)}
                  className="rounded-lg border border-stone-200 px-3 py-1.5 text-xs font-medium text-stone-700 hover:bg-stone-50 dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-zinc-800"
                >
                  {editingSummary ? t("insights.done") : t("insights.editSummary")}
                </button>
                {onClearInsights && (
                  confirmClearSummary ? (
                    <button
                      type="button"
                      data-testid="confirm-clear-summary-button"
                      onClick={() => {
                        setConfirmClearSummary(false);
                        void onClearInsights(meeting.id);
                      }}
                      className="rounded-lg bg-rose-600 px-2.5 py-1.5 text-xs font-semibold text-white hover:bg-rose-500"
                    >
                      {t("insights.confirmClearSummary")}
                    </button>
                  ) : (
                    <button
                      type="button"
                      data-testid="clear-summary-button"
                      onClick={() => setConfirmClearSummary(true)}
                      className="inline-flex items-center gap-1 rounded-lg border border-stone-200 px-2.5 py-1.5 text-xs font-medium text-rose-600 hover:bg-rose-50 dark:border-zinc-700 dark:text-rose-400 dark:hover:bg-rose-500/15"
                    >
                      <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                      <span>{t("insights.clearSummaryButton")}</span>
                    </button>
                  )
                )}
                {onDeleteMeeting && (
                  confirmDeleteNote ? (
                    <button
                      type="button"
                      data-testid="confirm-delete-insights-note-button"
                      onClick={() => {
                        setConfirmDeleteNote(false);
                        void onDeleteMeeting(meeting.id);
                      }}
                      className="rounded-lg bg-rose-600 px-2.5 py-1.5 text-xs font-semibold text-white hover:bg-rose-500"
                    >
                      {t("insights.confirmDeleteNote")}
                    </button>
                  ) : (
                    <button
                      type="button"
                      data-testid="delete-insights-note-button"
                      onClick={() => setConfirmDeleteNote(true)}
                      className="inline-flex items-center gap-1 rounded-lg border border-stone-200 px-2.5 py-1.5 text-xs font-medium text-rose-600 hover:bg-rose-50 dark:border-zinc-700 dark:text-rose-400 dark:hover:bg-rose-500/15"
                    >
                      <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                      <span>{t("insights.deleteNoteButton")}</span>
                    </button>
                  )
                )}
              </div>
            </div>

            {!isLocalLlmSource && !isCloudLlmSource && (
              <div
                data-testid="offline-ai-upgrade-banner"
                className="mt-3 flex flex-wrap items-center justify-between gap-2 rounded-2xl border border-amber-500/35 bg-amber-500/10 px-3.5 py-2.5 text-xs text-amber-900 dark:text-amber-200"
              >
                <div>
                  <p className="font-semibold">{t("insights.offlineFallbackBannerTitle")}</p>
                  <p className="text-[11px] opacity-90">
                    {t("insights.offlineFallbackBannerBody")}
                  </p>
                </div>
                {onOpenOnboarding && (
                  <button
                    type="button"
                    onClick={onOpenOnboarding}
                    className="inline-flex items-center gap-1 rounded-full bg-amber-600 px-3 py-1 text-[11px] font-semibold text-white hover:bg-amber-500"
                  >
                    <Sparkles className="h-3 w-3" aria-hidden="true" />
                    {t("insights.activateLocalAiNow")}
                  </button>
                )}
              </div>
            )}

            {projectStatus && (
              <p className="mt-2 text-xs font-medium text-emerald-600 dark:text-emerald-400">
                {projectStatus}
              </p>
            )}

            {projectError && (
              <p className="mt-2 rounded-lg bg-red-500/10 px-3 py-2 text-xs text-red-500">
                {projectError}
              </p>
            )}

            {shareReceipt && (
              <div
                data-testid="share-link-banner"
                className="mt-3 flex flex-wrap items-center justify-between gap-2 rounded-xl border border-emerald-500/35 bg-emerald-500/10 px-3.5 py-2.5 text-xs text-emerald-800 dark:text-emerald-200"
              >
                <div>
                  <p className="font-semibold">
                    {t("insights.shareLinkCreated")}: {shareReceipt.title}
                  </p>
                  <p className="font-mono text-[11px]">{shareReceipt.share_url}</p>
                </div>
                <span className="rounded-full bg-emerald-500/20 px-2 py-0.5 font-mono text-[10px] font-semibold">
                  {shareReceipt.share_id}
                </span>
              </div>
            )}

            {shareError && (
              <p className="mt-3 rounded-xl bg-red-500/10 px-3 py-2 text-xs text-red-500">
                {shareError}
              </p>
            )}

            <div className="mt-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <h3 className="text-xs font-semibold tracking-wide text-stone-500 uppercase dark:text-zinc-400">
                  {t("insights.executiveSummary")}
                </h3>
                <div className="flex flex-wrap items-center gap-2">
                  <span
                    data-testid="ai-engine-pill"
                    className={`inline-flex items-center gap-1 rounded-full border px-2.5 py-0.5 text-[11px] font-medium ${
                      isLocalLlmSource
                        ? "border-teal-500/35 bg-teal-500/10 text-teal-700 dark:text-teal-300"
                        : isCloudLlmSource
                          ? "border-indigo-500/35 bg-indigo-500/10 text-indigo-700 dark:text-indigo-300"
                          : "border-amber-500/35 bg-amber-500/10 text-amber-800 dark:text-amber-300"
                    }`}
                  >
                    <Cpu className="h-3 w-3" aria-hidden="true" />
                    {isLocalLlmSource
                      ? t("insights.engineLocalAi", { model: llmSourceModel })
                      : isCloudLlmSource
                        ? t("insights.engineCloudAi", { model: llmSourceModel })
                        : t("insights.engineOfflineStructured")}
                  </span>
                  {!isLocalLlmSource && !isCloudLlmSource && onOpenOnboarding && (
                    <button
                      type="button"
                      data-testid="upgrade-local-ai-button"
                      onClick={onOpenOnboarding}
                      className="inline-flex items-center gap-1 rounded-full border border-brand/35 bg-brand/10 px-2.5 py-0.5 text-[11px] font-semibold text-brand transition hover:bg-brand/15 dark:text-sky-300"
                    >
                      <Sparkles className="h-3 w-3" aria-hidden="true" />
                      {t("insights.upgradeLocalAi")}
                    </button>
                  )}
                </div>
              </div>
              {editingSummary ? (
                <div className="mt-2 space-y-2">
                  <textarea
                    aria-label={t("insights.executiveSummaryEditor")}
                    rows={3}
                    value={insightsDraft.executive_summary}
                    onChange={(e) =>
                      setInsightsDraft({
                        ...insightsDraft,
                        executive_summary: e.target.value,
                      })
                    }
                    className="w-full rounded-xl border border-stone-200 bg-stone-50 p-3 text-sm text-stone-800 focus:border-indigo-500 focus:bg-white focus:outline-none dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  />
                  <button
                    type="button"
                    onClick={() => {
                      void handleSaveInsights(insightsDraft, checksDraft);
                      setEditingSummary(false);
                    }}
                    className="rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-indigo-500"
                  >
                    {t("insights.saveSummary")}
                  </button>
                </div>
              ) : (
                <p className="mt-1.5 text-sm leading-relaxed text-stone-700 dark:text-zinc-300">
                  {insightsDraft.executive_summary}
                </p>
              )}
            </div>

            {keyDecisionsList.length > 0 && (
              <div className="mt-5">
                <h3 className="text-xs font-semibold tracking-wide text-stone-500 uppercase dark:text-zinc-400">
                  {t("insights.keyDecisions")}
                </h3>
                <ul className="mt-2 space-y-1.5">
                  {keyDecisionsList.map((decision, idx) => (
                    <li
                      key={`${decision}-${idx}`}
                      className="flex items-start gap-2 text-sm text-stone-800 dark:text-zinc-200"
                    >
                      <CheckCircle2
                        className="mt-0.5 h-4 w-4 shrink-0 text-emerald-500"
                        aria-hidden="true"
                      />
                      <span>{decision}</span>
                    </li>
                  ))}
                </ul>
              </div>
            )}
          </section>

          {memoryMatches.length > 0 && (
            <section
              data-testid="post-meeting-memory-card"
              className="rounded-2xl border border-indigo-500/25 bg-indigo-500/5 p-5 shadow-xs dark:bg-zinc-900/80"
            >
              <div className="flex items-center gap-2">
                <Sparkles className="h-4 w-4 text-indigo-400" aria-hidden="true" />
                <div>
                  <h3 className="text-sm font-semibold text-stone-900 dark:text-zinc-100">
                    {t("insights.memoryTitle")}
                  </h3>
                  <p className="text-xs text-stone-500 dark:text-zinc-400">
                    {t("insights.memorySubtitle")}
                  </p>
                </div>
              </div>
              <div className="mt-3 grid gap-3 sm:grid-cols-2">
                {memoryMatches.map((match) => {
                  const decisions = match.key_decisions ?? match.past_decisions ?? [];
                  const score = match.similarity_score ?? match.relevance_score ?? 0;
                  const openItems = match.open_action_items ?? [];
                  return (
                    <article
                      key={match.meeting_id}
                      className="rounded-xl border border-line bg-white p-3.5 dark:border-zinc-800 dark:bg-zinc-950/60"
                    >
                      <div className="flex items-center justify-between gap-2">
                        <h4 className="text-xs font-semibold text-stone-900 dark:text-zinc-100">
                          {match.title}
                        </h4>
                        <span className="rounded-full bg-indigo-500/15 px-2 py-0.5 font-mono text-[10px] font-semibold text-indigo-600 dark:text-indigo-300">
                          {t("insights.memoryMatchScore", {
                            pct: Math.round(score * 100),
                          })}
                        </span>
                      </div>
                      <p className="mt-1 text-xs text-stone-600 dark:text-zinc-400">
                        {match.excerpt}
                      </p>
                      {decisions.length > 0 && (
                        <p className="mt-1.5 text-[11px] font-medium text-emerald-700 dark:text-emerald-300">
                          {t("insights.memoryDecisions")}: {decisions.join(" · ")}
                        </p>
                      )}
                      {openItems.length > 0 && (
                        <p className="mt-1 text-[11px] font-medium text-amber-700 dark:text-amber-300">
                          {t("insights.memoryOpenCommitments")}:{" "}
                          {openItems.join(" · ")}
                        </p>
                      )}
                    </article>
                  );
                })}
              </div>
            </section>
          )}

          <section className="rounded-3xl border border-line bg-white p-6 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/80">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h3 className="text-sm font-semibold text-stone-900 dark:text-zinc-100">
                {t("insights.actionItems")}
              </h3>
              <span className="font-mono text-xs text-stone-500 dark:text-zinc-400">
                {t("insights.completedProgress", {
                  done: completedActionCount,
                  total: totalActionCount,
                  pct: completionPct,
                })}
              </span>
            </div>
            <div className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-stone-100 dark:bg-zinc-800">
              <div
                className="h-full rounded-full bg-emerald-500 transition-all"
                style={{ width: `${completionPct}%` }}
              />
            </div>

            {actionItemsList.length === 0 ? (
              <p className="mt-3 text-sm text-stone-500 dark:text-zinc-400">
                {t("insights.noActionItems")}
              </p>
            ) : (
              <ul className="mt-3 divide-y divide-stone-100 dark:divide-zinc-800">
                {actionItemsList.map((item, idx) => {
                  const checked = Boolean(safeChecks[idx]);
                  return (
                    <li
                      key={`${item.task}-${idx}`}
                      className="flex flex-wrap items-center justify-between gap-3 py-2.5"
                    >
                      <label className="flex flex-1 cursor-pointer items-center gap-3">
                        <input
                          type="checkbox"
                          checked={checked}
                          onChange={() => void handleToggleCheck(idx)}
                          className="h-4 w-4 rounded border-stone-300 text-indigo-600 dark:border-zinc-700 dark:bg-zinc-900"
                        />
                        <span
                          className={`text-sm ${
                            checked
                              ? "text-stone-400 line-through dark:text-zinc-500"
                              : "text-stone-800 dark:text-zinc-200"
                          }`}
                        >
                          {item.task}
                        </span>
                      </label>

                      <div className="flex flex-wrap items-center gap-2">
                        {item.due_hint && (
                          <span className="rounded-md bg-stone-100 px-2 py-0.5 text-xs text-stone-600 dark:bg-zinc-800 dark:text-zinc-300">
                            {t("insights.duePrefix", { due: item.due_hint })}
                          </span>
                        )}
                        <select
                          aria-label={t("insights.ownerFor", { task: item.task })}
                          value={item.owner}
                          onChange={(e) =>
                            void handleUpdateOwner(idx, e.target.value as ActionOwner)
                          }
                          className="rounded-md border border-stone-200 bg-white px-2 py-1 text-xs text-stone-700 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-200"
                        >
                          <option value="me">{t("insights.ownerMe")}</option>
                          <option value="other">{t("insights.ownerOther")}</option>
                          <option value="unassigned">{t("insights.ownerUnassigned")}</option>
                        </select>
                        <select
                          aria-label={t("insights.priorityFor", { task: item.task })}
                          value={item.priority}
                          onChange={(e) =>
                            void handleUpdatePriority(idx, e.target.value as ActionPriority)
                          }
                          className={`rounded-md px-2 py-1 text-xs font-medium ${PRIORITY_STYLES[item.priority]}`}
                        >
                          <option value="high">{t("insights.priorityHigh")}</option>
                          <option value="medium">{t("insights.priorityMedium")}</option>
                          <option value="low">{t("insights.priorityLow")}</option>
                        </select>
                      </div>
                      {onExecuteActionCard && (
                        <div className="mt-1.5 flex w-full flex-wrap items-center gap-1.5 pl-7">
                          <span className="text-[11px] font-medium text-stone-400 dark:text-zinc-500">
                            {t("insights.actionCardHint")}
                          </span>
                          {ACTION_CARD_TARGETS.map((target) => {
                            const body = `${item.task}\n\n${insightsDraft.executive_summary}`;
                            const isBusy = actionBusy === `${target.id}:${item.task}`;
                            return (
                              <button
                                key={target.id}
                                type="button"
                                disabled={isBusy}
                                onClick={() =>
                                  void handleRunActionCard(
                                    target.id,
                                    item.task,
                                    body,
                                    item.priority
                                  )
                                }
                                className="rounded-md border border-stone-200 bg-stone-50 px-2 py-0.5 text-[11px] font-medium text-stone-700 hover:bg-indigo-50 hover:text-indigo-700 disabled:opacity-50 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-300 dark:hover:bg-indigo-500/20 dark:hover:text-indigo-200"
                              >
                                {t(target.labelKey)}
                              </button>
                            );
                          })}
                        </div>
                      )}
                    </li>
                  );
                })}
              </ul>
            )}
          </section>

          {onSearchContacts &&
            onSaveContact &&
            onExecuteEmailAction &&
            onExecuteCalendarAction && (
              <SmartActionCards
                meetingId={meeting.id}
                emailDrafts={emailDraftsList}
                calendarEvents={calendarEventsList}
                messageDrafts={messageDraftsList}
                proposalDrafts={proposalDraftsList}
                reminderTasks={reminderTasksList}
                hasSmtpConnector={hasSmtpConnector}
                onSearchContacts={onSearchContacts}
                onSaveContact={onSaveContact}
                onSyncMacOsContacts={onSyncMacOsContacts}
                onExecuteEmailAction={onExecuteEmailAction}
                onExecuteCalendarAction={onExecuteCalendarAction}
                onExecuteActionCard={onExecuteActionCard}
                onExecuteReminderAction={onExecuteReminderAction}
              />
            )}

          {(visibleSuggestionsList.length > 0 ||
            openQuestionsList.length > 0 ||
            Boolean(actionReceipt) ||
            Boolean(actionError) ||
            !hasAnySmartAction) && (
          <section className="rounded-3xl border border-line bg-white p-6 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/80">
            <h3 className="text-sm font-semibold text-ink dark:text-zinc-100">
              {t("insights.actionInbox")}
            </h3>
            {actionReceipt && (
              <div
                data-testid="action-card-receipt"
                className="mt-3 flex flex-wrap items-center justify-between gap-2 rounded-2xl border border-emerald-500/35 bg-emerald-500/10 px-4 py-3 text-xs text-emerald-800 dark:text-emerald-200"
              >
                <div>
                  <p className="font-semibold">
                    {t("insights.actionExecuted", { target: actionReceipt.target })}
                  </p>
                  <p>{actionReceipt.summary}</p>
                </div>
                {actionReceipt.launch_url && (
                  <a
                    href={actionReceipt.launch_url}
                    target="_blank"
                    rel="noreferrer"
                    className="rounded-lg border border-emerald-500/40 px-2.5 py-1 font-mono text-[11px] font-semibold hover:bg-emerald-500/15"
                  >
                    {t("smartActions.openLink")}
                  </a>
                )}
              </div>
            )}
            {actionError && (
              <p className="mt-2 rounded-lg bg-red-500/10 px-3 py-2 text-xs text-red-500">
                {actionError}
              </p>
            )}
            {visibleSuggestionsList.length === 0 ? (
              emailDraftsList.length === 0 &&
              calendarEventsList.length === 0 && (
                <p className="mt-2 text-sm text-stone-500 dark:text-zinc-400">
                  {t("insights.noSuggestions")}
                </p>
              )
            ) : (
              <div className="mt-3 grid gap-4 sm:grid-cols-2">
                {visibleSuggestionsList.map((suggestion, idx) => {
                  const meta = SUGGESTION_STYLE[suggestion.type];
                  const isCopied = copiedDraftIdx === idx;
                  return (
                    <article
                      key={`${suggestion.title}-${idx}`}
                      className="flex flex-col justify-between rounded-2xl border border-line bg-paper p-5 dark:border-zinc-800 dark:bg-zinc-950/60"
                    >
                      <div>
                        <span
                          className={`inline-flex items-center gap-1 rounded-full border px-2.5 py-0.5 text-[11px] font-medium ${meta.badge}`}
                        >
                          {suggestion.type === "email_draft" ? (
                            <Mail className="h-3 w-3" aria-hidden="true" />
                          ) : (
                            <MessageSquare className="h-3 w-3" aria-hidden="true" />
                          )}
                          {t(meta.labelKey)}
                        </span>
                        <h4 className="mt-2.5 text-sm font-semibold text-ink dark:text-zinc-100">
                          {suggestion.title}
                        </h4>
                        <p className="mt-2 whitespace-pre-line text-xs leading-relaxed text-subtle dark:text-zinc-300">
                          {suggestion.suggested_content}
                        </p>
                      </div>

                      <div className="mt-4 flex flex-wrap items-center gap-1.5">
                        <button
                          type="button"
                          onClick={() => void handleDraftSuggestion(suggestion)}
                          className="inline-flex w-fit items-center gap-1.5 rounded-full border border-line bg-white px-3 py-1.5 text-xs font-semibold text-ink transition hover:bg-stone-100 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-200 dark:hover:bg-zinc-800"
                        >
                          <Send className="h-3 w-3" aria-hidden="true" />
                          {t("insights.draftDispatch")}
                        </button>
                        {onExecuteActionCard && (
                          <>
                            {(
                              [
                                ["slack", "insights.execSlack"],
                                ["teams", "insights.execTeams"],
                                ["gmail", "insights.execGmail"],
                                ["outlook", "insights.execOutlook"],
                              ] as const
                            ).map(([targetId, labelKey]) => (
                              <button
                                key={targetId}
                                type="button"
                                onClick={() =>
                                  void handleRunActionCard(
                                    targetId,
                                    suggestion.title,
                                    suggestion.suggested_content,
                                    "medium"
                                  )
                                }
                                className="rounded-full border border-line bg-white px-2.5 py-1.5 text-[11px] font-semibold text-ink transition hover:border-brand/40 hover:text-brand dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300"
                              >
                                {t(labelKey)}
                              </button>
                            ))}
                          </>
                        )}
                        <button
                          type="button"
                          onClick={() =>
                            void handleCopyDraft(
                              idx,
                              suggestion.title,
                              suggestion.suggested_content
                            )
                          }
                          className="inline-flex items-center gap-1 rounded-full border border-line bg-white px-2.5 py-1.5 text-[11px] font-medium text-stone-600 transition hover:bg-stone-100 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300"
                        >
                          {isCopied ? (
                            <Check className="h-3 w-3 text-emerald-600" aria-hidden="true" />
                          ) : (
                            <Copy className="h-3 w-3" aria-hidden="true" />
                          )}
                          {isCopied ? t("insights.copiedDraft") : t("insights.copyDraft")}
                        </button>
                      </div>
                    </article>
                  );
                })}
              </div>
            )}

            {openQuestionsList.length > 0 && (
              <div className="mt-5 border-t border-stone-100 pt-4 dark:border-zinc-800">
                <h4 className="text-xs font-semibold tracking-wide text-stone-500 uppercase dark:text-zinc-400">
                  {t("insights.openQuestions")}
                </h4>
                <ul className="mt-2 list-disc space-y-1 pl-5 text-sm text-stone-700 dark:text-zinc-300">
                  {openQuestionsList.map((q, idx) => (
                    <li key={`${q}-${idx}`}>{q}</li>
                  ))}
                </ul>
              </div>
            )}
          </section>
          )}

          <section className="rounded-3xl border border-line bg-white p-6 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/80">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div>
                <h3 className="text-sm font-semibold text-stone-900 dark:text-zinc-100">
                  {t("insights.connectorDispatch")}
                </h3>
                <p className="text-xs text-stone-500 dark:text-zinc-400">
                  {t("insights.connectorDispatchSubtitle")}
                </p>
              </div>
            </div>

            <div className="mt-3 flex flex-wrap gap-2">
              {enabledConnectors.length === 0 ? (
                <p className="text-xs text-stone-500 dark:text-zinc-400">
                  {t("insights.noConnectors")}
                </p>
              ) : (
                enabledConnectors.map((connector) => (
                  <button
                    key={connector.id}
                    type="button"
                    onClick={() => void openPreviewModal(connector)}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-stone-300 bg-white px-3 py-2 text-xs font-medium text-stone-800 hover:bg-stone-50 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-200 dark:hover:bg-zinc-800"
                  >
                    <Send className="h-3.5 w-3.5 text-indigo-400" aria-hidden="true" />
                    {t("insights.dispatchTo", { name: connector.name })}
                  </button>
                ))
              )}
            </div>

            {dispatchLogs.length > 0 && (
              <div className="mt-4 border-t border-stone-100 pt-3 dark:border-zinc-800">
                <h4 className="text-xs font-semibold tracking-wide text-stone-500 uppercase dark:text-zinc-400">
                  {t("insights.deliveryAuditLog")}
                </h4>
                <ul className="mt-2 space-y-1.5">
                  {dispatchLogs.map((log) => (
                    <li
                      key={log.id}
                      className="flex items-center justify-between rounded-lg bg-stone-50 px-3 py-2 text-xs dark:bg-zinc-950/60"
                    >
                      <span className="font-medium text-stone-800 dark:text-zinc-200">
                        {connectorNameById.get(log.connector_id) ?? log.connector_id}
                      </span>
                      <StatusBadge status={log.status} variant="plain" />
                    </li>
                  ))}
                </ul>
              </div>
            )}
          </section>
        </>
      )}

      {modalConnector && (
        <div
          ref={dispatchDialogRef}
          role="dialog"
          aria-modal="true"
          aria-label={t("insights.dispatchPreviewAria", { name: modalConnector.name })}
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 backdrop-blur-sm"
        >
          <div className="w-full max-w-2xl rounded-2xl border border-line bg-white p-5 text-stone-900 shadow-2xl dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-100">
            <div className="flex items-center justify-between border-b border-stone-100 pb-3 dark:border-zinc-800">
              <div>
                <h3 className="text-base font-semibold">
                  {t("insights.modalTitle", { name: modalConnector.name })}
                </h3>
                <p className="text-xs text-stone-500 dark:text-zinc-400">
                  {t("insights.connectorType", { type: modalConnector.name })}
                </p>
              </div>
              <button
                type="button"
                aria-label={t("insights.closePreviewModal")}
                onClick={() => setModalConnector(null)}
                className="rounded-lg p-1.5 text-stone-500 hover:bg-stone-100 dark:text-zinc-400 dark:hover:bg-zinc-800"
              >
                <X className="h-4 w-4" aria-hidden="true" />
              </button>
            </div>

            <div className="mt-4">
              <label
                htmlFor="dispatch-preview-textarea"
                className="mb-1.5 block text-xs font-medium text-stone-700 dark:text-zinc-300"
              >
                {t("insights.renderedPayload")}
              </label>
              <textarea
                id="dispatch-preview-textarea"
                rows={10}
                value={previewBody}
                onChange={(e) => setPreviewBody(e.target.value)}
                className="w-full rounded-xl border border-stone-200 bg-stone-50 p-3 font-mono text-xs text-stone-800 focus:border-indigo-500 focus:bg-white focus:outline-none dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
              />
            </div>

            {modalStatus && (
              <p
                data-testid="dispatch-modal-status"
                className="mt-2 rounded-lg bg-stone-100 px-3 py-2 text-xs text-stone-700 dark:bg-zinc-800 dark:text-zinc-200"
              >
                {modalStatus}
              </p>
            )}

            <div className="mt-4 flex flex-wrap items-center justify-between gap-3">
              <label className="inline-flex cursor-pointer items-center gap-2 text-xs text-stone-700 dark:text-zinc-300">
                <input
                  type="checkbox"
                  checked={forceResend}
                  onChange={(e) => setForceResend(e.target.checked)}
                  className="h-4 w-4 rounded border-stone-300 dark:border-zinc-700"
                />
                {t("insights.forceResend")}
              </label>

              <div className="flex items-center gap-2">
                <button
                  type="button"
                  disabled={modalBusy}
                  onClick={() => void handleRunModalDispatch(true)}
                  className="rounded-lg border border-stone-300 bg-white px-3.5 py-2 text-xs font-medium text-stone-800 hover:bg-stone-50 disabled:opacity-50 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-200 dark:hover:bg-zinc-700"
                >
                  {t("insights.dryRun")}
                </button>
                <button
                  type="button"
                  disabled={modalBusy}
                  onClick={() => void handleRunModalDispatch(false)}
                  className="inline-flex items-center gap-1.5 rounded-lg bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-50"
                >
                  <Send className="h-3.5 w-3.5" aria-hidden="true" />
                  {t("insights.sendNow")}
                </button>
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
