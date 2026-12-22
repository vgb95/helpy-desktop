import { useEffect, useState } from "react";
import {
  Bell,
  Calendar,
  Check,
  Copy,
  Download,
  ExternalLink,
  FileText,
  Mail,
  MapPin,
  MessageSquare,
  Search,
  Send,
  Sparkles,
  UserPlus,
  Users,
} from "lucide-react";
import { useI18n } from "../i18n";
import type {
  ActionCardExecutionReceipt,
  CalendarActionRequest,
  CalendarActionTarget,
  CalendarEventAction,
  EmailActionRequest,
  EmailActionTarget,
  EmailDraftAction,
  MessageDraftAction,
  ProposalDraftAction,
  ReminderActionRequest,
  ReminderTaskAction,
  ResolvedContact,
} from "../types";

interface SmartActionCardsProps {
  meetingId: string;
  emailDrafts: EmailDraftAction[];
  calendarEvents: CalendarEventAction[];
  messageDrafts?: MessageDraftAction[];
  proposalDrafts?: ProposalDraftAction[];
  reminderTasks?: ReminderTaskAction[];
  hasSmtpConnector?: boolean;
  onSearchContacts: (query: string) => Promise<ResolvedContact[]>;
  onSaveContact: (
    displayName: string,
    email: string,
    organization?: string | null
  ) => Promise<ResolvedContact>;
  onSyncMacOsContacts?: () => Promise<ResolvedContact[]>;
  onExecuteEmailAction: (
    request: EmailActionRequest
  ) => Promise<ActionCardExecutionReceipt>;
  onExecuteCalendarAction: (
    request: CalendarActionRequest
  ) => Promise<ActionCardExecutionReceipt>;
  onExecuteActionCard?: (params: {
    meetingId: string;
    target: string;
    title: string;
    body: string;
    priority?: string | null;
  }) => Promise<ActionCardExecutionReceipt>;
  onExecuteReminderAction?: (
    request: ReminderActionRequest
  ) => Promise<ActionCardExecutionReceipt>;
}

const MONTH_NAMES_SHORT = [
  "JAN",
  "FEB",
  "MAR",
  "APR",
  "MAY",
  "JUN",
  "JUL",
  "AUG",
  "SEP",
  "OCT",
  "NOV",
  "DEC",
];

interface IsoParts {
  month: string;
  day: string;
  time: string;
  localInput: string;
  suffix: string;
}

function parseIsoParts(iso: string, months?: string[]): IsoParts {
  const monthList = months && months.length === 12 ? months : MONTH_NAMES_SHORT;
  const match =
    /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})(?::\d{2}(?:\.\d+)?)?(Z|[+-]\d{2}:?\d{2})?$/.exec(
      iso.trim()
    );
  if (match) {
    const [, year, monthStr, day, hour, minute, suffix = ""] = match;
    const monthIndex = Number(monthStr) - 1;
    return {
      month: monthList[monthIndex] ?? "CAL",
      day,
      time: `${hour}:${minute}`,
      localInput: `${year}-${monthStr}-${day}T${hour}:${minute}`,
      suffix,
    };
  }
  const d = new Date(iso);
  if (!Number.isNaN(d.getTime())) {
    const yyyy = d.getFullYear();
    const mm = String(d.getMonth() + 1).padStart(2, "0");
    const dd = String(d.getDate()).padStart(2, "0");
    const hh = String(d.getHours()).padStart(2, "0");
    const min = String(d.getMinutes()).padStart(2, "0");
    return {
      month: monthList[d.getMonth()] ?? "CAL",
      day: dd,
      time: `${hh}:${min}`,
      localInput: `${yyyy}-${mm}-${dd}T${hh}:${min}`,
      suffix: "",
    };
  }
  return {
    month: "CAL",
    day: "--",
    time: "--:--",
    localInput: "",
    suffix: "",
  };
}

function buildIsoFromLocalInput(localValue: string, originalIso: string): string {
  if (!localValue) {
    return originalIso;
  }
  const { suffix } = parseIsoParts(originalIso);
  return `${localValue}:00${suffix}`;
}

function computeDurationMinutes(
  startIso: string,
  endIso: string,
  fallbackMinutes: number
): number {
  const startMs = Date.parse(startIso);
  const endMs = Date.parse(endIso);
  if (!Number.isNaN(startMs) && !Number.isNaN(endMs) && endMs > startMs) {
    return Math.max(5, Math.round((endMs - startMs) / 60000));
  }
  return fallbackMinutes > 0 ? fallbackMinutes : 30;
}

function SmartEmailCard({
  index,
  meetingId,
  draft,
  hasSmtpConnector,
  onSearchContacts,
  onSaveContact,
  onSyncMacOsContacts,
  onExecuteEmailAction,
}: {
  index: number;
  meetingId: string;
  draft: EmailDraftAction;
  hasSmtpConnector: boolean;
  onSearchContacts: (query: string) => Promise<ResolvedContact[]>;
  onSaveContact: (
    displayName: string,
    email: string,
    organization?: string | null
  ) => Promise<ResolvedContact>;
  onSyncMacOsContacts?: () => Promise<ResolvedContact[]>;
  onExecuteEmailAction: (
    request: EmailActionRequest
  ) => Promise<ActionCardExecutionReceipt>;
}) {
  const { t } = useI18n();
  const [toName, setToName] = useState(draft.recipient_name);
  const [toEmail, setToEmail] = useState(draft.recipient_email ?? "");
  const [subject, setSubject] = useState(draft.subject);
  const [body, setBody] = useState(draft.body);
  const [suggestions, setSuggestions] = useState<ResolvedContact[]>([]);
  const [searching, setSearching] = useState(false);
  const [syncingContacts, setSyncingContacts] = useState(false);
  const [searchDebounceTimer, setSearchDebounceTimer] = useState<number | null>(null);
  const [busyTarget, setBusyTarget] = useState<EmailActionTarget | null>(null);
  const [receipt, setReceipt] = useState<ActionCardExecutionReceipt | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [savingContact, setSavingContact] = useState(false);
  const [contactSaved, setContactSaved] = useState(false);

  useEffect(() => {
    setToName(draft.recipient_name);
    setToEmail(draft.recipient_email ?? "");
    setSubject(draft.subject);
    setBody(draft.body);
    setReceipt(null);
    setErrorMsg(null);
    setContactSaved(false);
  }, [
    meetingId,
    draft.recipient_name,
    draft.recipient_email,
    draft.subject,
    draft.body,
  ]);

  useEffect(() => {
    let active = true;
    const seedQuery = draft.recipient_name.trim();
    if (!draft.recipient_email?.trim() && seedQuery) {
      setSearching(true);
      void onSearchContacts(seedQuery)
        .then((results) => {
          if (active) {
            setSuggestions(results);
          }
        })
        .catch(() => {
          if (active) {
            setSuggestions([]);
          }
        })
        .finally(() => {
          if (active) {
            setSearching(false);
          }
        });
    } else {
      setSuggestions([]);
    }
    return () => {
      active = false;
    };
  }, [meetingId, draft.recipient_name, draft.recipient_email, onSearchContacts]);

  const formatSourceLabel = (source: string): string => {
    if (source === "helpy_directory") {
      return t("smartActions.sourceHelpy");
    }
    if (source === "macos_contacts") {
      return t("smartActions.sourceMacos");
    }
    if (source === "calendar_history") {
      return t("smartActions.sourceCalendar");
    }
    if (source === "meeting_notes") {
      return t("smartActions.sourceNotes");
    }
    return source;
  };

  useEffect(() => {
    return () => {
      if (searchDebounceTimer !== null) {
        window.clearTimeout(searchDebounceTimer);
      }
    };
  }, [searchDebounceTimer]);

  const handleEmailInputChange = (value: string) => {
    setToEmail(value);
    setContactSaved(false);
    const query = value.trim() || toName.trim();
    if (searchDebounceTimer !== null) {
      window.clearTimeout(searchDebounceTimer);
    }
    if (!query) {
      setSuggestions([]);
      return;
    }
    const timerId = window.setTimeout(() => {
      setSearching(true);
      void onSearchContacts(query)
        .then((results) => {
          setSuggestions(results);
        })
        .catch(() => {
          setSuggestions([]);
        })
        .finally(() => {
          setSearching(false);
        });
    }, 250);
    setSearchDebounceTimer(timerId);
  };

  const handleSyncMacContacts = async () => {
    if (!onSyncMacOsContacts) {
      return;
    }
    setSyncingContacts(true);
    setErrorMsg(null);
    try {
      await onSyncMacOsContacts();
      const query = toName.trim() || toEmail.trim();
      if (query) {
        const refreshed = await onSearchContacts(query);
        setSuggestions(refreshed);
      }
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setSyncingContacts(false);
    }
  };

  const handleSelectSuggestion = (contact: ResolvedContact) => {
    setToEmail(contact.email);
    if (contact.display_name.trim()) {
      setToName(contact.display_name);
    }
    setContactSaved(false);
  };

  const handleSaveContact = async () => {
    const cleanEmail = toEmail.trim();
    if (!cleanEmail) {
      return;
    }
    setSavingContact(true);
    setErrorMsg(null);
    try {
      const saved = await onSaveContact(toName.trim() || cleanEmail, cleanEmail, null);
      setToEmail(saved.email);
      setToName(saved.display_name);
      setContactSaved(true);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setSavingContact(false);
    }
  };

  const handleExecute = async (target: EmailActionTarget) => {
    setBusyTarget(target);
    setErrorMsg(null);
    try {
      const res = await onExecuteEmailAction({
        meeting_id: meetingId,
        target,
        to_name: toName.trim(),
        to_email: toEmail.trim(),
        subject: subject.trim(),
        body,
      });
      setReceipt(res);
      if (target === "copy") {
        const textToCopy = res.clipboard_text ?? `${subject}\n\n${body}`;
        if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
          await navigator.clipboard.writeText(textToCopy);
        }
        setCopied(true);
        window.setTimeout(() => setCopied(false), 1600);
      }
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyTarget(null);
    }
  };

  return (
    <article
      data-testid={`smart-email-card-${index}`}
      className="flex flex-col justify-between rounded-2xl border border-line bg-paper p-5 transition dark:border-zinc-800 dark:bg-zinc-950/60"
    >
      <div className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <span className="inline-flex items-center gap-1.5 rounded-full border border-indigo-200 bg-indigo-50 px-2.5 py-0.5 text-[11px] font-semibold text-indigo-700 dark:border-indigo-500/30 dark:bg-indigo-500/15 dark:text-indigo-300">
            <Mail className="h-3 w-3" aria-hidden="true" />
            {t("smartActions.toBadge", { name: toName || toEmail || "..." })}
          </span>
          {draft.context_reason && (
            <span className="rounded-full bg-stone-200/70 px-2 py-0.5 text-[10px] font-medium text-stone-600 dark:bg-zinc-800 dark:text-zinc-300">
              {draft.context_reason}
            </span>
          )}
        </div>

        <div className="space-y-1.5">
          <div className="flex items-center justify-between gap-2">
            <label
              htmlFor={`smart-email-to-${index}`}
              className="text-[11px] font-medium text-stone-600 dark:text-zinc-400"
            >
              {t("smartActions.toEmailLabel")}
            </label>
            {searching && (
              <span className="inline-flex items-center gap-1 text-[10px] text-stone-400 dark:text-zinc-500">
                <Search className="h-2.5 w-2.5" aria-hidden="true" />
                {t("smartActions.searchingContacts")}
              </span>
            )}
          </div>
          <div className="flex items-center gap-1.5">
            <input
              id={`smart-email-to-${index}`}
              data-testid={`smart-email-to-input-${index}`}
              aria-label={t("smartActions.toEmailLabel")}
              type="email"
              value={toEmail}
              onChange={(e) => handleEmailInputChange(e.target.value)}
              placeholder={t("smartActions.toEmailPlaceholder")}
              className="w-full rounded-xl border border-line bg-white px-3 py-1.5 text-xs text-ink focus:border-brand focus:outline-none dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
            />
            {toEmail.trim() && (
              <button
                type="button"
                aria-label={t("smartActions.saveContact")}
                disabled={savingContact}
                onClick={() => void handleSaveContact()}
                className="inline-flex shrink-0 items-center gap-1 rounded-xl border border-line bg-white px-2.5 py-1.5 text-[11px] font-medium text-ink hover:bg-stone-100 disabled:opacity-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-200 dark:hover:bg-zinc-800"
              >
                {contactSaved ? (
                  <Check className="h-3.5 w-3.5 text-emerald-600" aria-hidden="true" />
                ) : (
                  <UserPlus className="h-3.5 w-3.5 text-brand" aria-hidden="true" />
                )}
                <span className="hidden sm:inline">
                  {contactSaved
                    ? t("smartActions.contactSaved")
                    : t("smartActions.saveContact")}
                </span>
              </button>
            )}
            {onSyncMacOsContacts && (
              <button
                type="button"
                data-testid={`smart-email-sync-contacts-${index}`}
                disabled={syncingContacts}
                onClick={() => void handleSyncMacContacts()}
                className="inline-flex shrink-0 items-center gap-1 rounded-xl border border-line bg-white px-2.5 py-1.5 text-[11px] font-medium text-ink hover:bg-stone-100 disabled:opacity-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-200 dark:hover:bg-zinc-800"
              >
                <Users className="h-3.5 w-3.5 text-brand" aria-hidden="true" />
                <span className="hidden sm:inline">
                  {syncingContacts
                    ? t("smartActions.syncingMacosContacts")
                    : t("smartActions.syncMacosContacts")}
                </span>
              </button>
            )}
          </div>

          {suggestions.length > 0 && (
            <div
              data-testid={`smart-email-suggestions-${index}`}
              className="flex flex-wrap items-center gap-1.5 pt-1"
            >
              <span className="text-[10px] font-medium text-stone-500 dark:text-zinc-400">
                {t("smartActions.suggestionsLabel")}
              </span>
              {suggestions.map((contact, sIdx) => {
                const isSelected =
                  toEmail.trim().toLowerCase() === contact.email.toLowerCase();
                return (
                  <button
                    key={`${contact.email}-${sIdx}`}
                    type="button"
                    data-testid={`smart-email-suggestion-${index}-${sIdx}`}
                    onClick={() => handleSelectSuggestion(contact)}
                    className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-[11px] transition ${
                      isSelected
                        ? "border-brand bg-brand/10 font-semibold text-brand dark:text-sky-300"
                        : "border-line bg-white text-ink hover:border-brand/50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-200"
                    }`}
                  >
                    <span>
                      {contact.display_name} · {contact.email}
                    </span>
                    <span className="rounded-full bg-stone-100 px-1.5 py-0.2 text-[9px] font-medium text-stone-500 dark:bg-zinc-800 dark:text-zinc-400">
                      {formatSourceLabel(contact.source)}
                    </span>
                  </button>
                );
              })}
            </div>
          )}
        </div>

        <div>
          <label
            htmlFor={`smart-email-subject-${index}`}
            className="text-[11px] font-medium text-stone-600 dark:text-zinc-400"
          >
            {t("smartActions.subjectLabel")}
          </label>
          <input
            id={`smart-email-subject-${index}`}
            data-testid={`smart-email-subject-input-${index}`}
            aria-label={t("smartActions.subjectLabel")}
            type="text"
            value={subject}
            onChange={(e) => setSubject(e.target.value)}
            className="mt-1 w-full rounded-xl border border-line bg-white px-3 py-1.5 text-xs font-medium text-ink focus:border-brand focus:outline-none dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
          />
        </div>

        <div>
          <label
            htmlFor={`smart-email-body-${index}`}
            className="text-[11px] font-medium text-stone-600 dark:text-zinc-400"
          >
            {t("smartActions.bodyLabel")}
          </label>
          <textarea
            id={`smart-email-body-${index}`}
            data-testid={`smart-email-body-input-${index}`}
            aria-label={t("smartActions.bodyLabel")}
            rows={4}
            value={body}
            onChange={(e) => setBody(e.target.value)}
            className="mt-1 w-full rounded-xl border border-line bg-white p-3 text-xs leading-relaxed text-ink focus:border-brand focus:outline-none dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
          />
        </div>
      </div>

      <div className="mt-4 space-y-2.5">
        <div className="flex flex-wrap items-center gap-1.5">
          {(
            [
              ["apple_mail", "smartActions.appleMail"],
              ["gmail", "smartActions.gmail"],
              ["outlook", "smartActions.outlook"],
            ] as const
          ).map(([targetId, labelKey]) => (
            <button
              key={targetId}
              type="button"
              disabled={busyTarget === targetId}
              onClick={() => void handleExecute(targetId)}
              className="inline-flex items-center gap-1 rounded-full border border-line bg-white px-3 py-1.5 text-[11px] font-semibold text-ink transition hover:border-brand/50 hover:text-brand disabled:opacity-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-200 dark:hover:text-sky-300"
            >
              <Send className="h-3 w-3" aria-hidden="true" />
              {t(labelKey)}
            </button>
          ))}

          {hasSmtpConnector && (
            <button
              type="button"
              disabled={busyTarget === "smtp"}
              onClick={() => void handleExecute("smtp")}
              className="inline-flex items-center gap-1 rounded-full border border-brand/30 bg-brand/10 px-3 py-1.5 text-[11px] font-semibold text-brand transition hover:bg-brand/15 disabled:opacity-50 dark:text-sky-300"
            >
              <Send className="h-3 w-3" aria-hidden="true" />
              {t("smartActions.smtp")}
            </button>
          )}

          <button
            type="button"
            disabled={busyTarget === "copy"}
            onClick={() => void handleExecute("copy")}
            className="inline-flex items-center gap-1 rounded-full border border-line bg-white px-3 py-1.5 text-[11px] font-medium text-stone-600 transition hover:bg-stone-100 disabled:opacity-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800"
          >
            {copied ? (
              <Check className="h-3 w-3 text-emerald-600" aria-hidden="true" />
            ) : (
              <Copy className="h-3 w-3" aria-hidden="true" />
            )}
            {copied ? t("smartActions.copied") : t("smartActions.copy")}
          </button>
        </div>

        {receipt && (
          <div
            data-testid={`smart-email-receipt-${index}`}
            className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-emerald-500/35 bg-emerald-500/10 px-3 py-2 text-[11px] text-emerald-800 dark:text-emerald-200"
          >
            <span className="font-medium">{receipt.summary}</span>
            {receipt.launch_url && (
              <a
                href={receipt.launch_url}
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-1 rounded-md border border-emerald-500/40 px-2 py-0.5 font-mono text-[10px] font-semibold hover:bg-emerald-500/15"
              >
                {t("smartActions.openLink")}
                <ExternalLink className="h-2.5 w-2.5" aria-hidden="true" />
              </a>
            )}
          </div>
        )}

        {errorMsg && (
          <p className="rounded-xl bg-red-500/10 px-3 py-2 text-[11px] text-red-600 dark:text-red-300">
            {errorMsg}
          </p>
        )}
      </div>
    </article>
  );
}

function SmartCalendarCard({
  index,
  meetingId,
  event,
  onSearchContacts,
  onExecuteCalendarAction,
}: {
  index: number;
  meetingId: string;
  event: CalendarEventAction;
  onSearchContacts: (query: string) => Promise<ResolvedContact[]>;
  onExecuteCalendarAction: (
    request: CalendarActionRequest
  ) => Promise<ActionCardExecutionReceipt>;
}) {
  const { t } = useI18n();
  const [title, setTitle] = useState(event.title);
  const [startIso, setStartIso] = useState(event.start_iso);
  const [endIso, setEndIso] = useState(event.end_iso);
  const [location, setLocation] = useState(event.location ?? "");
  const [attendees] = useState<string[]>(event.attendees ?? []);
  const [attendeeEmailsText, setAttendeeEmailsText] = useState(
    (event.attendee_emails ?? []).join(", ")
  );
  const [notes, setNotes] = useState(event.notes ?? "");
  const [attendeeSuggestions, setAttendeeSuggestions] = useState<ResolvedContact[]>([]);
  const [busyTarget, setBusyTarget] = useState<CalendarActionTarget | null>(null);
  const [receipt, setReceipt] = useState<ActionCardExecutionReceipt | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  useEffect(() => {
    setTitle(event.title);
    setStartIso(event.start_iso);
    setEndIso(event.end_iso);
    setLocation(event.location ?? "");
    setAttendeeEmailsText((event.attendee_emails ?? []).join(", "));
    setNotes(event.notes ?? "");
    setReceipt(null);
    setErrorMsg(null);
  }, [
    meetingId,
    event.title,
    event.start_iso,
    event.end_iso,
    event.location,
    event.attendee_emails,
    event.notes,
  ]);

  useEffect(() => {
    let active = true;
    const firstAttendee = (event.attendees ?? [])[0]?.trim() ?? "";
    if ((event.attendee_emails ?? []).length === 0 && firstAttendee) {
      void onSearchContacts(firstAttendee)
        .then((res) => {
          if (active) {
            setAttendeeSuggestions(res);
          }
        })
        .catch(() => {
          if (active) {
            setAttendeeSuggestions([]);
          }
        });
    } else {
      setAttendeeSuggestions([]);
    }
    return () => {
      active = false;
    };
  }, [meetingId, event.attendees, event.attendee_emails, onSearchContacts]);

  const months = t("smartActions.months")
    .split(",")
    .map((m) => m.trim())
    .filter(Boolean);
  const startParts = parseIsoParts(startIso, months);
  const endParts = parseIsoParts(endIso, months);
  const durationMinutes = computeDurationMinutes(
    startIso,
    endIso,
    event.duration_minutes
  );

  const parsedAttendeeEmails = attendeeEmailsText
    .split(",")
    .map((s) => s.trim())
    .filter(Boolean);

  const handleAddAttendeeSuggestion = (contact: ResolvedContact) => {
    const existing = new Set(parsedAttendeeEmails.map((e) => e.toLowerCase()));
    if (!existing.has(contact.email.toLowerCase())) {
      setAttendeeEmailsText(
        parsedAttendeeEmails.length > 0
          ? `${attendeeEmailsText.trim()}, ${contact.email}`
          : contact.email
      );
    }
  };

  const handleExecute = async (target: CalendarActionTarget) => {
    setBusyTarget(target);
    setErrorMsg(null);
    try {
      const res = await onExecuteCalendarAction({
        meeting_id: meetingId,
        target,
        title: title.trim(),
        start_iso: startIso,
        end_iso: endIso,
        duration_minutes: durationMinutes,
        attendees,
        attendee_emails: parsedAttendeeEmails,
        location: location.trim() || null,
        notes: notes.trim() || null,
      });
      setReceipt(res);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyTarget(null);
    }
  };

  return (
    <article
      data-testid={`smart-calendar-card-${index}`}
      className="flex flex-col justify-between rounded-2xl border border-line bg-paper p-5 transition dark:border-zinc-800 dark:bg-zinc-950/60"
    >
      <div className="space-y-3">
        <div className="flex items-start gap-3">
          <div
            data-testid={`smart-calendar-tile-${index}`}
            className="flex w-14 shrink-0 flex-col items-center overflow-hidden rounded-xl border border-line bg-white text-center shadow-2xs dark:border-zinc-700 dark:bg-zinc-900"
          >
            <span className="w-full bg-brand py-0.5 text-[10px] font-bold tracking-wider text-white uppercase">
              {startParts.month}
            </span>
            <span className="pt-1 text-lg leading-none font-bold text-ink dark:text-zinc-100">
              {startParts.day}
            </span>
            <span className="pb-1.5 font-mono text-[10px] font-medium text-stone-500 dark:text-zinc-400">
              {startParts.time}
            </span>
          </div>

          <div className="min-w-0 flex-1 space-y-1.5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <label
                htmlFor={`smart-cal-title-${index}`}
                className="text-[11px] font-medium text-stone-600 dark:text-zinc-400"
              >
                {t("smartActions.eventTitleLabel")}
              </label>
              <span className="rounded-full bg-teal-500/12 px-2 py-0.5 font-mono text-[10px] font-semibold text-teal-700 dark:text-teal-300">
                {t("smartActions.durationBadge", { minutes: durationMinutes })}
              </span>
            </div>
            <input
              id={`smart-cal-title-${index}`}
              data-testid={`smart-calendar-title-input-${index}`}
              aria-label={t("smartActions.eventTitleLabel")}
              type="text"
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              className="w-full rounded-xl border border-line bg-white px-3 py-1.5 text-xs font-semibold text-ink focus:border-brand focus:outline-none dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
            />
          </div>
        </div>

        <div className="grid gap-2.5 sm:grid-cols-2">
          <div>
            <label
              htmlFor={`smart-cal-start-${index}`}
              className="text-[11px] font-medium text-stone-600 dark:text-zinc-400"
            >
              {t("smartActions.startLabel")}
            </label>
            <input
              id={`smart-cal-start-${index}`}
              data-testid={`smart-calendar-start-input-${index}`}
              aria-label={t("smartActions.startLabel")}
              type="datetime-local"
              value={startParts.localInput}
              onChange={(e) =>
                setStartIso(buildIsoFromLocalInput(e.target.value, startIso))
              }
              className="mt-1 w-full rounded-xl border border-line bg-white px-2.5 py-1.5 font-mono text-[11px] text-ink focus:border-brand focus:outline-none dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
            />
          </div>

          <div>
            <label
              htmlFor={`smart-cal-end-${index}`}
              className="text-[11px] font-medium text-stone-600 dark:text-zinc-400"
            >
              {t("smartActions.endLabel")}
            </label>
            <input
              id={`smart-cal-end-${index}`}
              data-testid={`smart-calendar-end-input-${index}`}
              aria-label={t("smartActions.endLabel")}
              type="datetime-local"
              value={endParts.localInput}
              onChange={(e) =>
                setEndIso(buildIsoFromLocalInput(e.target.value, endIso))
              }
              className="mt-1 w-full rounded-xl border border-line bg-white px-2.5 py-1.5 font-mono text-[11px] text-ink focus:border-brand focus:outline-none dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
            />
          </div>
        </div>

        <div className="grid gap-2.5 sm:grid-cols-2">
          <div>
            <label
              htmlFor={`smart-cal-location-${index}`}
              className="flex items-center gap-1 text-[11px] font-medium text-stone-600 dark:text-zinc-400"
            >
              <MapPin className="h-3 w-3" aria-hidden="true" />
              {t("smartActions.locationLabel")}
            </label>
            <input
              id={`smart-cal-location-${index}`}
              data-testid={`smart-calendar-location-input-${index}`}
              aria-label={t("smartActions.locationLabel")}
              type="text"
              value={location}
              onChange={(e) => setLocation(e.target.value)}
              placeholder={t("smartActions.locationPlaceholder")}
              className="mt-1 w-full rounded-xl border border-line bg-white px-3 py-1.5 text-xs text-ink focus:border-brand focus:outline-none dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
            />
          </div>

          <div>
            <label
              htmlFor={`smart-cal-attendees-${index}`}
              className="flex items-center gap-1 text-[11px] font-medium text-stone-600 dark:text-zinc-400"
            >
              <Users className="h-3 w-3" aria-hidden="true" />
              {t("smartActions.attendeesLabel")}
              {attendees.length > 0 ? ` (${attendees.join(", ")})` : ""}
            </label>
            <input
              id={`smart-cal-attendees-${index}`}
              data-testid={`smart-calendar-attendees-input-${index}`}
              aria-label={t("smartActions.attendeesLabel")}
              type="text"
              value={attendeeEmailsText}
              onChange={(e) => setAttendeeEmailsText(e.target.value)}
              placeholder={t("smartActions.attendeeEmailsPlaceholder")}
              className="mt-1 w-full rounded-xl border border-line bg-white px-3 py-1.5 text-xs text-ink focus:border-brand focus:outline-none dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
            />
          </div>
        </div>

        {attendeeSuggestions.length > 0 && (
          <div className="flex flex-wrap items-center gap-1.5">
            <span className="text-[10px] font-medium text-stone-500 dark:text-zinc-400">
              {t("smartActions.suggestionsLabel")}
            </span>
            {attendeeSuggestions.map((contact, cIdx) => (
              <button
                key={`${contact.email}-${cIdx}`}
                type="button"
                onClick={() => handleAddAttendeeSuggestion(contact)}
                className="rounded-full border border-line bg-white px-2 py-0.5 text-[11px] text-ink hover:border-brand/50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-200"
              >
                + {contact.display_name} ({contact.email})
              </button>
            ))}
          </div>
        )}

        <div>
          <label
            htmlFor={`smart-cal-notes-${index}`}
            className="text-[11px] font-medium text-stone-600 dark:text-zinc-400"
          >
            {t("smartActions.notesLabel")}
          </label>
          <textarea
            id={`smart-cal-notes-${index}`}
            data-testid={`smart-calendar-notes-input-${index}`}
            aria-label={t("smartActions.notesLabel")}
            rows={2}
            value={notes}
            onChange={(e) => setNotes(e.target.value)}
            className="mt-1 w-full rounded-xl border border-line bg-white p-2.5 text-xs text-ink focus:border-brand focus:outline-none dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
          />
        </div>
      </div>

      <div className="mt-4 space-y-2.5">
        <div className="flex flex-wrap items-center gap-1.5">
          {(
            [
              ["apple_calendar", "smartActions.appleCalendar"],
              ["google_calendar", "smartActions.googleCalendar"],
              ["outlook_calendar", "smartActions.outlookCalendar"],
            ] as const
          ).map(([targetId, labelKey]) => (
            <button
              key={targetId}
              type="button"
              disabled={busyTarget === targetId}
              onClick={() => void handleExecute(targetId)}
              className="inline-flex items-center gap-1 rounded-full border border-line bg-white px-3 py-1.5 text-[11px] font-semibold text-ink transition hover:border-brand/50 hover:text-brand disabled:opacity-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-200 dark:hover:text-sky-300"
            >
              <Calendar className="h-3 w-3" aria-hidden="true" />
              {t(labelKey)}
            </button>
          ))}

          <button
            type="button"
            disabled={busyTarget === "ics"}
            onClick={() => void handleExecute("ics")}
            className="inline-flex items-center gap-1 rounded-full border border-line bg-white px-3 py-1.5 text-[11px] font-medium text-stone-700 transition hover:bg-stone-100 disabled:opacity-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800"
          >
            <Download className="h-3 w-3" aria-hidden="true" />
            {t("smartActions.exportIcs")}
          </button>
        </div>

        {receipt && (
          <div
            data-testid={`smart-calendar-receipt-${index}`}
            className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-emerald-500/35 bg-emerald-500/10 px-3 py-2 text-[11px] text-emerald-800 dark:text-emerald-200"
          >
            <span className="font-medium">{receipt.summary}</span>
            {receipt.launch_url && (
              <a
                href={receipt.launch_url}
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-1 rounded-md border border-emerald-500/40 px-2 py-0.5 font-mono text-[10px] font-semibold hover:bg-emerald-500/15"
              >
                {t("smartActions.openLink")}
                <ExternalLink className="h-2.5 w-2.5" aria-hidden="true" />
              </a>
            )}
          </div>
        )}

        {errorMsg && (
          <p className="rounded-xl bg-red-500/10 px-3 py-2 text-[11px] text-red-600 dark:text-red-300">
            {errorMsg}
          </p>
        )}
      </div>
    </article>
  );
}

function SmartMessageCard({
  index,
  meetingId,
  draft,
  onExecuteActionCard,
}: {
  index: number;
  meetingId: string;
  draft: MessageDraftAction;
  onExecuteActionCard?: SmartActionCardsProps["onExecuteActionCard"];
}) {
  const { t } = useI18n();
  const [recipient, setRecipient] = useState(draft.recipient);
  const [message, setMessage] = useState(draft.message);
  const [copied, setCopied] = useState(false);
  const [busy, setBusy] = useState(false);
  const [receipt, setReceipt] = useState<ActionCardExecutionReceipt | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  useEffect(() => {
    setRecipient(draft.recipient);
    setMessage(draft.message);
    setReceipt(null);
  }, [draft]);

  const handleCopy = async () => {
    try {
      await navigator.clipboard?.writeText(message);
    } catch {
      // Clipboard optional in headless DOM
    }
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1800);
  };

  const handleSend = async (target: "whatsapp" | "slack" | "teams") => {
    if (!onExecuteActionCard) {
      await handleCopy();
      return;
    }
    setBusy(true);
    setErrorMsg(null);
    try {
      const res = await onExecuteActionCard({
        meetingId,
        target,
        title: `${recipient.trim()} (${target})`,
        body: message,
      });
      setReceipt(res);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const channelLabel =
    draft.channel.toLowerCase() === "whatsapp"
      ? "WhatsApp"
      : draft.channel.toLowerCase() === "teams"
        ? "Teams"
        : "Slack";

  return (
    <article
      data-testid={`smart-message-card-${index}`}
      className="flex flex-col justify-between rounded-2xl border border-line bg-paper p-4 dark:border-zinc-800 dark:bg-zinc-950/70"
    >
      <div className="space-y-2.5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <span className="inline-flex h-7 w-7 items-center justify-center rounded-lg bg-emerald-500/15 text-emerald-600 dark:text-emerald-300">
              <MessageSquare className="h-3.5 w-3.5" aria-hidden="true" />
            </span>
            <span className="text-xs font-semibold text-ink dark:text-zinc-100">
              {channelLabel} · {recipient || draft.recipient}
            </span>
          </div>
          {draft.context_reason && (
            <span className="rounded-full bg-stone-200/70 px-2 py-0.5 text-[10px] font-medium text-stone-700 dark:bg-zinc-800 dark:text-zinc-300">
              {draft.context_reason}
            </span>
          )}
        </div>
        <textarea
          rows={3}
          aria-label={t("smartActions.bodyLabel")}
          value={message}
          onChange={(e) => setMessage(e.target.value)}
          className="w-full rounded-xl border border-line bg-white p-2.5 text-xs text-ink focus:border-brand focus:outline-none dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
        />
      </div>

      <div className="mt-3 space-y-2">
        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            disabled={busy}
            data-testid={`smart-message-exec-${index}`}
            onClick={() =>
              void handleSend(
                draft.channel === "slack" || draft.channel === "teams"
                  ? draft.channel
                  : "whatsapp"
              )
            }
            className="inline-flex items-center gap-1 rounded-full bg-brand px-3 py-1.5 text-[11px] font-semibold text-white transition hover:bg-blue-600 disabled:opacity-50"
          >
            <Send className="h-3 w-3" aria-hidden="true" />
            {draft.channel === "slack"
              ? t("smartActions.sendSlack")
              : draft.channel === "teams"
                ? t("smartActions.sendTeams")
                : t("smartActions.sendWhatsapp")}
          </button>
          <button
            type="button"
            onClick={() => void handleCopy()}
            className="inline-flex items-center gap-1 rounded-full border border-line bg-white px-3 py-1.5 text-[11px] font-medium text-stone-700 hover:bg-stone-100 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-200"
          >
            <Copy className="h-3 w-3" aria-hidden="true" />
            {copied ? t("smartActions.copied") : t("smartActions.copyMessage")}
          </button>
        </div>
        {receipt && (
          <p
            data-testid={`smart-message-receipt-${index}`}
            className="rounded-xl border border-emerald-500/30 bg-emerald-500/10 px-3 py-1.5 text-[11px] font-medium text-emerald-800 dark:text-emerald-200"
          >
            {receipt.summary}
          </p>
        )}
        {errorMsg && (
          <p className="rounded-xl bg-red-500/10 px-3 py-2 text-[11px] text-red-600 dark:text-red-300">
            {errorMsg}
          </p>
        )}
      </div>
    </article>
  );
}

function SmartProposalCard({
  index,
  draft,
}: {
  index: number;
  draft: ProposalDraftAction;
}) {
  const { t } = useI18n();
  const [body, setBody] = useState(draft.markdown_body);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    setBody(draft.markdown_body);
  }, [draft]);

  const handleCopy = async () => {
    try {
      await navigator.clipboard?.writeText(body);
    } catch {
      // Clipboard optional in headless DOM
    }
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1800);
  };

  return (
    <article
      data-testid={`smart-proposal-card-${index}`}
      className="flex flex-col justify-between rounded-2xl border border-line bg-paper p-4 dark:border-zinc-800 dark:bg-zinc-950/70"
    >
      <div className="space-y-2">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <span className="inline-flex h-7 w-7 items-center justify-center rounded-lg bg-indigo-500/15 text-indigo-600 dark:text-indigo-300">
              <FileText className="h-3.5 w-3.5" aria-hidden="true" />
            </span>
            <div>
              <h5 className="text-xs font-semibold text-ink dark:text-zinc-100">
                {draft.title}
              </h5>
              <p className="text-[11px] text-stone-500 dark:text-zinc-400">
                {draft.client_name}
              </p>
            </div>
          </div>
        </div>
        <p className="text-xs text-stone-700 dark:text-zinc-300">{draft.scope_summary}</p>
        {draft.deliverables.length > 0 && (
          <div>
            <p className="text-[10px] font-semibold tracking-wide text-stone-500 uppercase dark:text-zinc-400">
              {t("smartActions.deliverablesLabel")}
            </p>
            <ul className="mt-1 list-disc space-y-0.5 pl-4 text-xs text-stone-700 dark:text-zinc-300">
              {draft.deliverables.map((item, dIdx) => (
                <li key={dIdx}>{item}</li>
              ))}
            </ul>
          </div>
        )}
        {draft.pricing_notes && (
          <p className="rounded-lg bg-white px-2.5 py-1.5 text-[11px] text-stone-600 dark:bg-zinc-900 dark:text-zinc-300">
            <strong className="font-semibold">{t("smartActions.pricingNotesLabel")}:</strong>{" "}
            {draft.pricing_notes}
          </p>
        )}
        <textarea
          rows={3}
          aria-label={draft.title}
          value={body}
          onChange={(e) => setBody(e.target.value)}
          className="w-full rounded-xl border border-line bg-white p-2.5 font-mono text-[11px] text-ink focus:border-brand focus:outline-none dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
        />
      </div>

      <div className="mt-3 flex flex-wrap items-center gap-2">
        <button
          type="button"
          data-testid={`smart-proposal-copy-${index}`}
          onClick={() => void handleCopy()}
          className="inline-flex items-center gap-1 rounded-full bg-ink px-3 py-1.5 text-[11px] font-semibold text-white transition hover:bg-stone-800 dark:bg-indigo-600 dark:hover:bg-indigo-500"
        >
          {copied ? (
            <Check className="h-3 w-3" aria-hidden="true" />
          ) : (
            <Copy className="h-3 w-3" aria-hidden="true" />
          )}
          {copied ? t("smartActions.copiedProposal") : t("smartActions.copyProposalMarkdown")}
        </button>
      </div>
    </article>
  );
}

function SmartReminderCard({
  index,
  meetingId,
  task,
  onExecuteReminderAction,
}: {
  index: number;
  meetingId: string;
  task: ReminderTaskAction;
  onExecuteReminderAction?: SmartActionCardsProps["onExecuteReminderAction"];
}) {
  const { t } = useI18n();
  const [title, setTitle] = useState(task.title);
  const [busyTarget, setBusyTarget] = useState<string | null>(null);
  const [receipt, setReceipt] = useState<ActionCardExecutionReceipt | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  useEffect(() => {
    setTitle(task.title);
    setReceipt(null);
  }, [task]);

  const handleTrigger = async (target: "apple_reminders" | "linear" | "jira" | "notion") => {
    if (!onExecuteReminderAction) {
      return;
    }
    setBusyTarget(target);
    setErrorMsg(null);
    try {
      const res = await onExecuteReminderAction({
        meeting_id: meetingId,
        target,
        title: title.trim() || task.title,
        due_iso: task.due_iso ?? null,
        priority: task.priority,
        notes: task.notes ?? null,
      });
      setReceipt(res);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyTarget(null);
    }
  };

  return (
    <article
      data-testid={`smart-reminder-card-${index}`}
      className="flex flex-col justify-between rounded-2xl border border-line bg-paper p-4 dark:border-zinc-800 dark:bg-zinc-950/70"
    >
      <div className="space-y-2">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <span className="inline-flex h-7 w-7 items-center justify-center rounded-lg bg-amber-500/15 text-amber-600 dark:text-amber-300">
              <Bell className="h-3.5 w-3.5" aria-hidden="true" />
            </span>
            <span className="text-xs font-semibold text-ink dark:text-zinc-100">
              {task.priority.toLowerCase() === "high"
                ? t("smartActions.priorityHigh")
                : task.priority.toLowerCase() === "low"
                ? t("smartActions.priorityLow")
                : t("smartActions.priorityMedium")}
            </span>
          </div>
          {task.due_iso && (
            <span className="rounded-full bg-white px-2 py-0.5 font-mono text-[10px] font-medium text-stone-700 dark:bg-zinc-900 dark:text-zinc-300">
              {t("smartActions.dueLabel")}: {task.due_iso.slice(0, 16).replace("T", " ")}
            </span>
          )}
        </div>
        <input
          type="text"
          aria-label={task.title}
          value={title}
          onChange={(e) => setTitle(e.target.value)}
          className="w-full rounded-xl border border-line bg-white px-2.5 py-1.5 text-xs font-medium text-ink focus:border-brand focus:outline-none dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
        />
        {task.notes && (
          <p className="text-[11px] text-stone-500 dark:text-zinc-400">{task.notes}</p>
        )}
      </div>

      <div className="mt-3 space-y-2">
        <div className="flex flex-wrap items-center gap-1.5">
          {(
            [
              ["apple_reminders", "smartActions.appleReminders"],
              ["linear", "smartActions.createLinear"],
              ["jira", "smartActions.createJira"],
              ["notion", "smartActions.copyNotion"],
            ] as const
          ).map(([targetId, key]) => (
            <button
              key={targetId}
              type="button"
              data-testid={`smart-reminder-exec-${index}-${targetId}`}
              disabled={busyTarget === targetId}
              onClick={() => void handleTrigger(targetId)}
              className="inline-flex items-center gap-1 rounded-full border border-line bg-white px-2.5 py-1 text-[11px] font-semibold text-ink transition hover:border-brand/50 hover:text-brand disabled:opacity-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-200 dark:hover:text-sky-300"
            >
              {t(key)}
            </button>
          ))}
        </div>
        {receipt && (
          <p
            data-testid={`smart-reminder-receipt-${index}`}
            className="rounded-xl border border-emerald-500/30 bg-emerald-500/10 px-3 py-1.5 text-[11px] font-medium text-emerald-800 dark:text-emerald-200"
          >
            {receipt.summary}
          </p>
        )}
        {errorMsg && (
          <p className="rounded-xl bg-red-500/10 px-3 py-2 text-[11px] text-red-600 dark:text-red-300">
            {errorMsg}
          </p>
        )}
      </div>
    </article>
  );
}

export function SmartActionCards({
  meetingId,
  emailDrafts,
  calendarEvents,
  messageDrafts = [],
  proposalDrafts = [],
  reminderTasks = [],
  hasSmtpConnector = false,
  onSearchContacts,
  onSaveContact,
  onSyncMacOsContacts,
  onExecuteEmailAction,
  onExecuteCalendarAction,
  onExecuteActionCard,
  onExecuteReminderAction,
}: SmartActionCardsProps) {
  const { t } = useI18n();

  return (
    <section
      data-testid="smart-action-cards"
      className="rounded-3xl border border-line bg-white p-6 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/80"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <div className="flex h-7 w-7 items-center justify-center rounded-xl bg-brand/10 text-brand dark:text-sky-300">
            <Sparkles className="h-4 w-4" aria-hidden="true" />
          </div>
          <div>
            <h3 className="text-sm font-semibold text-ink dark:text-zinc-100">
              {t("smartActions.sectionTitle")}
            </h3>
            <p className="text-xs text-muted dark:text-zinc-400">
              {t("smartActions.sectionSubtitle")}
            </p>
          </div>
        </div>
      </div>

      <div
        data-testid="smart-actions-capabilities"
        className="mt-3 flex flex-wrap items-center gap-1.5 text-[10px] text-muted dark:text-zinc-400"
      >
        <span className="font-semibold text-subtle dark:text-zinc-300">
          {t("smartActions.capabilitiesHint")}
        </span>
        {(
          [
            "smartActions.capEmail",
            "smartActions.capCalendar",
            "smartActions.capMessages",
            "smartActions.capProposals",
            "smartActions.capReminders",
          ] as const
        ).map((capKey) => (
          <span
            key={capKey}
            className="rounded-full border border-line bg-paper px-2 py-0.5 font-medium dark:border-zinc-800 dark:bg-zinc-950/60 dark:text-zinc-300"
          >
            {t(capKey)}
          </span>
        ))}
      </div>

      {emailDrafts.length > 0 && (
        <div className="mt-4 space-y-3">
          <h4 className="text-xs font-semibold tracking-wide text-stone-500 uppercase dark:text-zinc-400">
            {t("smartActions.emailSectionTitle")}
          </h4>
          <div className="grid gap-4 lg:grid-cols-2">
            {emailDrafts.map((draft, idx) => (
              <SmartEmailCard
                key={`email-${meetingId}-${idx}`}
                index={idx}
                meetingId={meetingId}
                draft={draft}
                hasSmtpConnector={hasSmtpConnector}
                onSearchContacts={onSearchContacts}
                onSaveContact={onSaveContact}
                onSyncMacOsContacts={onSyncMacOsContacts}
                onExecuteEmailAction={onExecuteEmailAction}
              />
            ))}
          </div>
        </div>
      )}

      {calendarEvents.length > 0 && (
        <div className="mt-5 space-y-3">
          <h4 className="text-xs font-semibold tracking-wide text-stone-500 uppercase dark:text-zinc-400">
            {t("smartActions.calendarSectionTitle")}
          </h4>
          <div className="grid gap-4 lg:grid-cols-2">
            {calendarEvents.map((event, idx) => (
              <SmartCalendarCard
                key={`calendar-${meetingId}-${idx}`}
                index={idx}
                meetingId={meetingId}
                event={event}
                onSearchContacts={onSearchContacts}
                onExecuteCalendarAction={onExecuteCalendarAction}
              />
            ))}
          </div>
        </div>
      )}

      {proposalDrafts.length > 0 && (
        <div className="mt-5 space-y-3">
          <h4 className="text-xs font-semibold tracking-wide text-stone-500 uppercase dark:text-zinc-400">
            {t("smartActions.proposalSectionTitle")}
          </h4>
          <div className="grid gap-4 lg:grid-cols-2">
            {proposalDrafts.map((prop, idx) => (
              <SmartProposalCard key={`proposal-${meetingId}-${idx}`} index={idx} draft={prop} />
            ))}
          </div>
        </div>
      )}

      {messageDrafts.length > 0 && (
        <div className="mt-5 space-y-3">
          <h4 className="text-xs font-semibold tracking-wide text-stone-500 uppercase dark:text-zinc-400">
            {t("smartActions.messageSectionTitle")}
          </h4>
          <div className="grid gap-4 lg:grid-cols-2">
            {messageDrafts.map((msg, idx) => (
              <SmartMessageCard
                key={`msg-${meetingId}-${idx}`}
                index={idx}
                meetingId={meetingId}
                draft={msg}
                onExecuteActionCard={onExecuteActionCard}
              />
            ))}
          </div>
        </div>
      )}

      {reminderTasks.length > 0 && (
        <div className="mt-5 space-y-3">
          <h4 className="text-xs font-semibold tracking-wide text-stone-500 uppercase dark:text-zinc-400">
            {t("smartActions.reminderSectionTitle")}
          </h4>
          <div className="grid gap-4 lg:grid-cols-2">
            {reminderTasks.map((rem, idx) => (
              <SmartReminderCard
                key={`rem-${meetingId}-${idx}`}
                index={idx}
                meetingId={meetingId}
                task={rem}
                onExecuteReminderAction={onExecuteReminderAction}
              />
            ))}
          </div>
        </div>
      )}
    </section>
  );
}
