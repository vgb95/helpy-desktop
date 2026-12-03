import { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  Mail,
  MessageSquare,
  RefreshCw,
  Send,
  Sparkles,
  X,
} from "lucide-react";
import type {
  ActionOwner,
  ActionPriority,
  Connector,
  DispatchLog,
  DispatchReceipt,
  FollowUpSuggestion,
  Meeting,
  MeetingInsights,
  SuggestionType,
} from "../types";

interface PostMeetingViewProps {
  meeting: Meeting | null;
  actionChecks: boolean[];
  dispatchLogs: DispatchLog[];
  connectors: Connector[];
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
}

const SUGGESTION_META: Record<
  SuggestionType,
  { label: string; badge: string }
> = {
  email_draft: { label: "Email Draft", badge: "bg-sky-50 text-sky-700 border-sky-200" },
  chat_message: {
    label: "Chat Message",
    badge: "bg-emerald-50 text-emerald-700 border-emerald-200",
  },
  question_unresolved: {
    label: "Unresolved Question",
    badge: "bg-amber-50 text-amber-700 border-amber-200",
  },
  risk_alert: {
    label: "Risk Alert",
    badge: "bg-rose-50 text-rose-700 border-rose-200",
  },
};

const PRIORITY_STYLES: Record<ActionPriority, string> = {
  high: "bg-rose-100 text-rose-800",
  medium: "bg-amber-100 text-amber-800",
  low: "bg-stone-100 text-stone-700",
};

export function PostMeetingView({
  meeting,
  actionChecks,
  dispatchLogs,
  connectors,
  onRetryMeeting,
  onUpdateInsights,
  onDispatchMeeting,
}: PostMeetingViewProps) {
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

  const [modalConnector, setModalConnector] = useState<Connector | null>(null);
  const [previewBody, setPreviewBody] = useState("");
  const [forceResend, setForceResend] = useState(false);
  const [modalStatus, setModalStatus] = useState<string | null>(null);
  const [modalBusy, setModalBusy] = useState(false);

  useEffect(() => {
    setInsightsDraft(parsedInsights);
  }, [parsedInsights]);

  useEffect(() => {
    setChecksDraft(actionChecks);
  }, [actionChecks]);

  if (!meeting) {
    return (
      <section className="rounded-2xl border border-stone-200 bg-white p-8 text-center shadow-xs">
        <p className="text-sm text-stone-600">
          Select a meeting from History or record a new meeting to inspect insights.
        </p>
      </section>
    );
  }

  const enabledConnectors = connectors.filter((c) => c.enabled);

  const handleSaveInsights = async (
    nextInsights: MeetingInsights,
    nextChecks: boolean[]
  ) => {
    setInsightsDraft(nextInsights);
    setChecksDraft(nextChecks);
    await onUpdateInsights(meeting.id, nextInsights, nextChecks);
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
            ["telegram", "teams_webhook", "whatsapp", "webhook"].includes(
              c.connector_type
            )
          ) ?? enabledConnectors[0];

    if (!preferred) {
      setModalStatus("Configure and enable a connector in Settings to dispatch drafts.");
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

  return (
    <div className="space-y-4">
      {meeting.status === "FAILED" && (
        <section
          role="alert"
          className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-red-200 bg-red-50 p-4 text-red-900"
        >
          <div className="flex items-start gap-3">
            <AlertTriangle className="mt-0.5 h-5 w-5 shrink-0 text-red-600" aria-hidden="true" />
            <div>
              <p className="text-sm font-semibold">
                Meeting processing failed at {meeting.last_valid_status ?? "UNKNOWN"}
              </p>
              <p className="mt-0.5 text-xs text-red-700">
                {meeting.last_error ?? "An unexpected error interrupted processing."}
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={() => void onRetryMeeting(meeting.id)}
            className="inline-flex items-center gap-1.5 rounded-lg bg-red-600 px-3.5 py-2 text-xs font-semibold text-white hover:bg-red-700"
          >
            <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
            Retry
          </button>
        </section>
      )}

      {!insightsDraft ? (
        <section className="rounded-2xl border border-stone-200 bg-white p-8 text-center shadow-xs">
          <Sparkles className="mx-auto mb-2 h-6 w-6 text-stone-400" aria-hidden="true" />
          <h2 className="text-base font-semibold text-stone-900">
            No structured insights generated yet
          </h2>
          <p className="mt-1 text-sm text-stone-500">
            Stop an active recording to run lazy post-call LLM insight extraction.
          </p>
        </section>
      ) : (
        <>
          <section className="rounded-2xl border border-stone-200 bg-white p-5 shadow-xs">
            <div className="flex items-start justify-between gap-3">
              <div>
                <h2 className="text-lg font-semibold text-stone-900">
                  {insightsDraft.title}
                </h2>
                <p className="text-xs text-stone-500">
                  Language: {insightsDraft.language.toUpperCase()} · Status: {meeting.status}
                </p>
              </div>
              <button
                type="button"
                onClick={() => setEditingSummary((prev) => !prev)}
                className="rounded-lg border border-stone-200 px-3 py-1.5 text-xs font-medium text-stone-700 hover:bg-stone-50"
              >
                {editingSummary ? "Done" : "Edit Summary"}
              </button>
            </div>

            <div className="mt-4">
              <h3 className="text-xs font-semibold tracking-wide text-stone-500 uppercase">
                Executive Summary
              </h3>
              {editingSummary ? (
                <div className="mt-2 space-y-2">
                  <textarea
                    aria-label="Executive Summary Editor"
                    rows={3}
                    value={insightsDraft.executive_summary}
                    onChange={(e) =>
                      setInsightsDraft({
                        ...insightsDraft,
                        executive_summary: e.target.value,
                      })
                    }
                    className="w-full rounded-xl border border-stone-200 bg-stone-50 p-3 text-sm text-stone-800 focus:border-stone-400 focus:bg-white focus:outline-none"
                  />
                  <button
                    type="button"
                    onClick={() => {
                      void handleSaveInsights(insightsDraft, checksDraft);
                      setEditingSummary(false);
                    }}
                    className="rounded-lg bg-stone-900 px-3 py-1.5 text-xs font-medium text-white hover:bg-stone-800"
                  >
                    Save Summary
                  </button>
                </div>
              ) : (
                <p className="mt-1.5 text-sm leading-relaxed text-stone-700">
                  {insightsDraft.executive_summary}
                </p>
              )}
            </div>

            {insightsDraft.key_decisions.length > 0 && (
              <div className="mt-5">
                <h3 className="text-xs font-semibold tracking-wide text-stone-500 uppercase">
                  Key Decisions
                </h3>
                <ul className="mt-2 space-y-1.5">
                  {insightsDraft.key_decisions.map((decision, idx) => (
                    <li
                      key={`${decision}-${idx}`}
                      className="flex items-start gap-2 text-sm text-stone-800"
                    >
                      <CheckCircle2
                        className="mt-0.5 h-4 w-4 shrink-0 text-emerald-600"
                        aria-hidden="true"
                      />
                      <span>{decision}</span>
                    </li>
                  ))}
                </ul>
              </div>
            )}
          </section>

          <section className="rounded-2xl border border-stone-200 bg-white p-5 shadow-xs">
            <h3 className="text-sm font-semibold text-stone-900">Action Items</h3>
            {insightsDraft.action_items.length === 0 ? (
              <p className="mt-2 text-sm text-stone-500">No action items extracted.</p>
            ) : (
              <ul className="mt-3 divide-y divide-stone-100">
                {insightsDraft.action_items.map((item, idx) => {
                  const checked = Boolean(checksDraft[idx]);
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
                          className="h-4 w-4 rounded border-stone-300 text-stone-900"
                        />
                        <span
                          className={`text-sm ${
                            checked ? "text-stone-400 line-through" : "text-stone-800"
                          }`}
                        >
                          {item.task}
                        </span>
                      </label>

                      <div className="flex items-center gap-2">
                        {item.due_hint && (
                          <span className="rounded-md bg-stone-100 px-2 py-0.5 text-xs text-stone-600">
                            Due: {item.due_hint}
                          </span>
                        )}
                        <select
                          aria-label={`Owner for ${item.task}`}
                          value={item.owner}
                          onChange={(e) =>
                            void handleUpdateOwner(idx, e.target.value as ActionOwner)
                          }
                          className="rounded-md border border-stone-200 bg-white px-2 py-1 text-xs text-stone-700"
                        >
                          <option value="me">me</option>
                          <option value="other">other</option>
                          <option value="unassigned">unassigned</option>
                        </select>
                        <select
                          aria-label={`Priority for ${item.task}`}
                          value={item.priority}
                          onChange={(e) =>
                            void handleUpdatePriority(idx, e.target.value as ActionPriority)
                          }
                          className={`rounded-md px-2 py-1 text-xs font-medium ${PRIORITY_STYLES[item.priority]}`}
                        >
                          <option value="high">high</option>
                          <option value="medium">medium</option>
                          <option value="low">low</option>
                        </select>
                      </div>
                    </li>
                  );
                })}
              </ul>
            )}
          </section>

          <section className="rounded-2xl border border-stone-200 bg-white p-5 shadow-xs">
            <h3 className="text-sm font-semibold text-stone-900">
              Follow-Up Suggestions
            </h3>
            {insightsDraft.follow_up_suggestions.length === 0 ? (
              <p className="mt-2 text-sm text-stone-500">
                No follow-up suggestions for this meeting.
              </p>
            ) : (
              <div className="mt-3 grid gap-3 sm:grid-cols-2">
                {insightsDraft.follow_up_suggestions.map((suggestion, idx) => {
                  const meta = SUGGESTION_META[suggestion.type];
                  return (
                    <article
                      key={`${suggestion.title}-${idx}`}
                      className="flex flex-col justify-between rounded-xl border border-stone-200 bg-stone-50/70 p-4"
                    >
                      <div>
                        <span
                          className={`inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[11px] font-medium ${meta.badge}`}
                        >
                          {suggestion.type === "email_draft" ? (
                            <Mail className="h-3 w-3" aria-hidden="true" />
                          ) : (
                            <MessageSquare className="h-3 w-3" aria-hidden="true" />
                          )}
                          {meta.label}
                        </span>
                        <h4 className="mt-2 text-sm font-semibold text-stone-900">
                          {suggestion.title}
                        </h4>
                        <p className="mt-1 text-xs leading-relaxed text-stone-600">
                          {suggestion.suggested_content}
                        </p>
                      </div>

                      <button
                        type="button"
                        onClick={() => void handleDraftSuggestion(suggestion)}
                        className="mt-3 inline-flex w-fit items-center gap-1.5 rounded-lg border border-stone-300 bg-white px-3 py-1.5 text-xs font-medium text-stone-800 hover:bg-stone-100"
                      >
                        <Send className="h-3 w-3" aria-hidden="true" />
                        Draft Dispatch
                      </button>
                    </article>
                  );
                })}
              </div>
            )}

            {insightsDraft.open_questions.length > 0 && (
              <div className="mt-5 border-t border-stone-100 pt-4">
                <h4 className="text-xs font-semibold tracking-wide text-stone-500 uppercase">
                  Open Questions
                </h4>
                <ul className="mt-2 list-disc space-y-1 pl-5 text-sm text-stone-700">
                  {insightsDraft.open_questions.map((q, idx) => (
                    <li key={`${q}-${idx}`}>{q}</li>
                  ))}
                </ul>
              </div>
            )}
          </section>

          <section className="rounded-2xl border border-stone-200 bg-white p-5 shadow-xs">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div>
                <h3 className="text-sm font-semibold text-stone-900">
                  Connector Dispatch
                </h3>
                <p className="text-xs text-stone-500">
                  Preview and edit any export payload before delivery.
                </p>
              </div>
            </div>

            <div className="mt-3 flex flex-wrap gap-2">
              {enabledConnectors.length === 0 ? (
                <p className="text-xs text-stone-500">
                  No enabled connectors. Add one in History &amp; Settings.
                </p>
              ) : (
                enabledConnectors.map((connector) => (
                  <button
                    key={connector.id}
                    type="button"
                    onClick={() => void openPreviewModal(connector)}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-stone-300 bg-white px-3 py-2 text-xs font-medium text-stone-800 hover:bg-stone-50"
                  >
                    <Send className="h-3.5 w-3.5 text-stone-500" aria-hidden="true" />
                    Dispatch to {connector.name}
                  </button>
                ))
              )}
            </div>

            {dispatchLogs.length > 0 && (
              <div className="mt-4 border-t border-stone-100 pt-3">
                <h4 className="text-xs font-semibold tracking-wide text-stone-500 uppercase">
                  Delivery Audit Log
                </h4>
                <ul className="mt-2 space-y-1.5">
                  {dispatchLogs.map((log) => (
                    <li
                      key={log.id}
                      className="flex items-center justify-between rounded-lg bg-stone-50 px-3 py-2 text-xs"
                    >
                      <span className="font-medium text-stone-800">
                        {log.connector_id}
                      </span>
                      <span
                        className={`rounded-full px-2 py-0.5 font-medium ${
                          log.status === "SENT"
                            ? "bg-emerald-100 text-emerald-800"
                            : log.status === "FAILED"
                              ? "bg-red-100 text-red-800"
                              : "bg-amber-100 text-amber-800"
                        }`}
                      >
                        {log.status}
                      </span>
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
          role="dialog"
          aria-modal="true"
          aria-label={`Dispatch Preview for ${modalConnector.name}`}
          className="fixed inset-0 z-50 flex items-center justify-center bg-stone-900/40 p-4"
        >
          <div className="w-full max-w-2xl rounded-2xl border border-stone-200 bg-white p-5 shadow-xl">
            <div className="flex items-center justify-between border-b border-stone-100 pb-3">
              <div>
                <h3 className="text-base font-semibold text-stone-900">
                  Editable Dispatch Preview — {modalConnector.name}
                </h3>
                <p className="text-xs text-stone-500">
                  Connector type: {modalConnector.connector_type}
                </p>
              </div>
              <button
                type="button"
                aria-label="Close preview modal"
                onClick={() => setModalConnector(null)}
                className="rounded-lg p-1.5 text-stone-500 hover:bg-stone-100"
              >
                <X className="h-4 w-4" aria-hidden="true" />
              </button>
            </div>

            <div className="mt-4">
              <label
                htmlFor="dispatch-preview-textarea"
                className="mb-1.5 block text-xs font-medium text-stone-700"
              >
                Rendered Payload
              </label>
              <textarea
                id="dispatch-preview-textarea"
                rows={10}
                value={previewBody}
                onChange={(e) => setPreviewBody(e.target.value)}
                className="w-full rounded-xl border border-stone-200 bg-stone-50 p-3 font-mono text-xs text-stone-800 focus:border-stone-400 focus:bg-white focus:outline-none"
              />
            </div>

            {modalStatus && (
              <p
                data-testid="dispatch-modal-status"
                className="mt-2 rounded-lg bg-stone-100 px-3 py-2 text-xs text-stone-700"
              >
                {modalStatus}
              </p>
            )}

            <div className="mt-4 flex flex-wrap items-center justify-between gap-3">
              <label className="inline-flex cursor-pointer items-center gap-2 text-xs text-stone-700">
                <input
                  type="checkbox"
                  checked={forceResend}
                  onChange={(e) => setForceResend(e.target.checked)}
                  className="h-4 w-4 rounded border-stone-300"
                />
                Force Resend
              </label>

              <div className="flex items-center gap-2">
                <button
                  type="button"
                  disabled={modalBusy}
                  onClick={() => void handleRunModalDispatch(true)}
                  className="rounded-lg border border-stone-300 bg-white px-3.5 py-2 text-xs font-medium text-stone-800 hover:bg-stone-50 disabled:opacity-50"
                >
                  Dry Run
                </button>
                <button
                  type="button"
                  disabled={modalBusy}
                  onClick={() => void handleRunModalDispatch(false)}
                  className="inline-flex items-center gap-1.5 rounded-lg bg-stone-900 px-4 py-2 text-xs font-semibold text-white hover:bg-stone-800 disabled:opacity-50"
                >
                  <Send className="h-3.5 w-3.5" aria-hidden="true" />
                  Send Now
                </button>
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
