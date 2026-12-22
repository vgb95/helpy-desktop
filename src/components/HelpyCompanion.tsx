import { useRef, useState } from "react";
import { Send, Sparkles, X } from "lucide-react";
import { useI18n } from "../i18n";
import { useDialogFocus } from "../hooks/useDialogFocus";
import type { CompanionMessage, CompanionMood, CompanionReply, Meeting } from "../types";
import { HelpyMascot } from "./HelpyMascot";

interface HelpyCompanionProps {
  isOpen: boolean;
  isRecording: boolean;
  activeMeetingId: string | null;
  meetings?: Meeting[];
  onToggleOpen: () => void;
  onClose: () => void;
  onAskCompanion: (question: string, meetingId?: string | null) => Promise<CompanionReply>;
  onSelectMeeting: (meetingId: string) => void;
  onTriggerAction: (actionType: string) => void;
}

export function HelpyCompanion({
  isOpen,
  isRecording,
  activeMeetingId,
  meetings = [],
  onToggleOpen,
  onClose,
  onAskCompanion,
  onSelectMeeting,
  onTriggerAction,
}: HelpyCompanionProps) {
  const { t } = useI18n();
  const [input, setInput] = useState("");
  const [isThinking, setIsThinking] = useState(false);
  const [mood, setMood] = useState<CompanionMood>("waving");
  const [messages, setMessages] = useState<CompanionMessage[]>([]);
  const inputRef = useRef<HTMLInputElement | null>(null);

  const dialogRef = useDialogFocus({
    active: isOpen,
    onClose,
    initialFocusRef: inputRef,
  });

  const submitQuestion = async (rawQuestion: string) => {
    const trimmed = rawQuestion.trim();
    if (!trimmed || isThinking) {
      return;
    }

    const userMsg: CompanionMessage = {
      id: `user-${Date.now()}`,
      role: "user",
      content: trimmed,
    };
    setMessages((prev) => [...prev, userMsg]);
    setInput("");
    setIsThinking(true);
    setMood("thinking");

    try {
      const reply = await onAskCompanion(trimmed, activeMeetingId);
      const replyMood =
        reply.mood === "listening" ||
        reply.mood === "thinking" ||
        reply.mood === "waving" ||
        reply.mood === "happy"
          ? reply.mood
          : "happy";
      setMood(replyMood);
      setMessages((prev) => [
        ...prev,
        {
          id: `assistant-${Date.now()}`,
          role: "assistant",
          content: reply.answer,
          reply,
        },
      ]);
    } catch (err) {
      setMood("idle");
      setMessages((prev) => [
        ...prev,
        {
          id: `assistant-err-${Date.now()}`,
          role: "assistant",
          content: err instanceof Error ? err.message : String(err),
        },
      ]);
    } finally {
      setIsThinking(false);
    }
  };

  const quickPrompts = [
    t("companion.promptSummary"),
    t("companion.promptActions"),
    t("companion.promptLocal"),
    t("companion.promptNext"),
  ];

  const launcherMood: CompanionMood = isRecording
    ? "listening"
    : isThinking
      ? "thinking"
      : "idle";

  return (
    <>
      {/* Floating bottom-right Helpy Companion launcher pill */}
      {!isOpen && (
        <button
          type="button"
          data-testid="companion-launcher"
          aria-label={t("companion.askLabel")}
          onClick={onToggleOpen}
          className="helpy-animate-pop motion-reduce:animate-none fixed right-5 bottom-5 z-40 inline-flex items-center gap-2.5 rounded-full border border-brand/35 bg-white py-2 pr-4 pl-2.5 text-xs font-semibold text-ink shadow-xl transition hover:-translate-y-0.5 hover:border-brand dark:bg-zinc-900 dark:text-zinc-100"
        >
          <HelpyMascot mood={launcherMood} size="xs" />
          <span>{t("companion.askLabel")}</span>
          <span
            aria-hidden="true"
            className={`h-2 w-2 rounded-full ${
              isRecording ? "animate-pulse bg-rose-500" : "bg-brand"
            }`}
          />
        </button>
      )}

      {/* Interactive Helpy Companion drawer */}
      {isOpen && (
        <section
          ref={dialogRef}
          tabIndex={-1}
          role="dialog"
          aria-modal="true"
          aria-label={t("companion.dialogLabel")}
          data-testid="companion-drawer"
          className="helpy-animate-fade-up motion-reduce:animate-none fixed right-5 bottom-5 z-40 flex max-h-[80vh] w-[calc(100vw-2.5rem)] max-w-md flex-col overflow-hidden rounded-3xl border border-line bg-white text-ink shadow-2xl dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-100"
        >
          {/* Header */}
          <div className="flex items-center justify-between gap-3 border-b border-stone-200 bg-gradient-to-r from-brand/10 via-transparent to-emerald-500/10 px-4 py-3 dark:border-zinc-800">
            <div className="flex items-center gap-3">
              <HelpyMascot
                mood={isThinking ? "thinking" : isRecording ? "listening" : mood}
                size="sm"
                showGlow
              />
              <div>
                <div className="flex items-center gap-1.5">
                  <h2 className="text-sm font-bold tracking-tight">
                    {t("companion.title")}
                  </h2>
                  <span className="rounded-full bg-brand/15 px-2 py-0.5 text-[10px] font-semibold text-brand dark:text-sky-300">
                    {t("companion.aiBadge")}
                  </span>
                </div>
                <p className="text-[11px] text-stone-500 dark:text-zinc-400">
                  {isThinking
                    ? t("companion.thinkingStatus")
                    : t("companion.subtitle")}
                </p>
              </div>
            </div>

            <button
              type="button"
              aria-label={t("companion.closeLabel")}
              onClick={onClose}
              className="rounded-lg p-1.5 text-stone-500 hover:bg-stone-100 dark:text-zinc-400 dark:hover:bg-zinc-800"
            >
              <X className="h-4 w-4" aria-hidden="true" />
            </button>
          </div>

          {/* Quick Prompt Chips */}
          <div className="flex flex-wrap gap-1.5 border-b border-stone-200/70 px-4 py-2.5 dark:border-zinc-800/70">
            {quickPrompts.map((promptText) => (
              <button
                key={promptText}
                type="button"
                disabled={isThinking}
                onClick={() => void submitQuestion(promptText)}
                className="inline-flex items-center gap-1 rounded-full border border-stone-200 bg-stone-50 px-2.5 py-1 text-[11px] font-medium text-stone-700 transition hover:border-brand/50 hover:text-brand disabled:opacity-50 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-300 dark:hover:text-sky-300"
              >
                <Sparkles className="h-2.5 w-2.5 text-brand" aria-hidden="true" />
                {promptText}
              </button>
            ))}
          </div>

          {/* Chat Thread */}
          <div
            role="log"
            aria-live="polite"
            className="flex-1 space-y-3 overflow-y-auto px-4 py-3 text-xs"
          >
            {messages.length === 0 ? (
              <div className="rounded-2xl border border-stone-200 bg-stone-50/80 p-3.5 text-stone-600 dark:border-zinc-800 dark:bg-zinc-950/70 dark:text-zinc-300">
                <p className="font-semibold text-stone-900 dark:text-zinc-100">
                  {t("companion.welcomeTitle")}
                </p>
                <p className="mt-1 leading-relaxed">{t("companion.welcomeBody")}</p>
              </div>
            ) : (
              messages.map((msg) => (
                <div
                  key={msg.id}
                  className={`helpy-animate-pop motion-reduce:animate-none flex flex-col gap-1.5 ${
                    msg.role === "user" ? "items-end" : "items-start"
                  }`}
                >
                  <div
                    className={`max-w-[90%] rounded-2xl px-3.5 py-2.5 whitespace-pre-wrap leading-relaxed ${
                      msg.role === "user"
                        ? "bg-brand text-white"
                        : "border border-stone-200 bg-stone-50 text-stone-800 dark:border-zinc-800 dark:bg-zinc-950 dark:text-zinc-200"
                    }`}
                  >
                    {msg.content}
                  </div>

                  {msg.reply && (
                    <div className="flex flex-wrap items-center gap-1.5">
                      {msg.reply.cited_meeting_ids.map((mtgId) => {
                        const matchedMeeting = meetings.find((m) => m.id === mtgId);
                        const citedLabel =
                          matchedMeeting?.title?.trim() || t("meeting.untitledMeeting");
                        return (
                          <button
                            key={mtgId}
                            type="button"
                            onClick={() => onSelectMeeting(mtgId)}
                            className="rounded-full border border-indigo-500/30 bg-indigo-500/10 px-2.5 py-0.5 text-[10px] font-medium text-indigo-700 hover:bg-indigo-500/20 dark:text-indigo-300"
                          >
                            {t("companion.citedPrefix")}: {citedLabel}
                          </button>
                        );
                      })}
                      {(msg.reply.suggested_actions ?? [])
                        .filter((action) => action.action_type !== "run_demo")
                        .map((action) => (
                        <button
                          key={action.id}
                          type="button"
                          onClick={() => onTriggerAction(action.action_type)}
                          className="rounded-full border border-emerald-500/35 bg-emerald-500/10 px-2.5 py-0.5 text-[10px] font-semibold text-emerald-700 hover:bg-emerald-500/20 dark:text-emerald-300"
                        >
                          {action.label}
                        </button>
                      ))}
                    </div>
                  )}
                </div>
              ))
            )}
          </div>

          {/* Input Box */}
          <form
            onSubmit={(e) => {
              e.preventDefault();
              void submitQuestion(input);
            }}
            className="flex items-center gap-2 border-t border-stone-200 bg-stone-50/70 px-3 py-2.5 dark:border-zinc-800 dark:bg-zinc-950/70"
          >
            <input
              ref={inputRef}
              type="text"
              value={input}
              onChange={(e) => setInput(e.target.value)}
              placeholder={t("companion.inputPlaceholder")}
              aria-label={t("companion.inputAria")}
              className="flex-1 rounded-xl border border-stone-200 bg-white px-3 py-2 text-xs text-stone-900 placeholder-stone-400 focus:border-brand focus:outline-none dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
            />
            <button
              type="submit"
              disabled={!input.trim() || isThinking}
              aria-label={t("companion.sendLabel")}
              className="inline-flex h-8 w-8 items-center justify-center rounded-xl bg-brand text-white shadow-xs hover:bg-blue-600 disabled:opacity-40"
            >
              <Send className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
          </form>
        </section>
      )}
    </>
  );
}
