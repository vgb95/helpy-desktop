import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import {
  AudioLines,
  BarChart3,
  Building2,
  FileText,
  History,
  Mic,
  Search,
  Sparkles,
  Square,
  Wand2,
  X,
} from "lucide-react";
import { useI18n } from "../i18n";
import { useDialogFocus } from "../hooks/useDialogFocus";
import { StatusBadge } from "./StatusBadge";
import type { MeetingSearchResult, ViewTab } from "../types";

interface CommandPaletteProps {
  isOpen: boolean;
  isRecording: boolean;
  onClose: () => void;
  onSearchMeetings: (query: string) => Promise<MeetingSearchResult[]>;
  onSelectMeeting: (meetingId: string) => void;
  onNavigateTab: (tab: ViewTab) => void;
  onToggleRecording: () => void;
  onOpenOnboarding: () => void;
  onRunAudioTest: () => void;
}

export function CommandPalette({
  isOpen,
  isRecording,
  onClose,
  onSearchMeetings,
  onSelectMeeting,
  onNavigateTab,
  onToggleRecording,
  onOpenOnboarding,
  onRunAudioTest,
}: CommandPaletteProps) {
  const { t } = useI18n();
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<MeetingSearchResult[]>([]);
  const [searching, setSearching] = useState(false);
  const [highlightedIndex, setHighlightedIndex] = useState(0);
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (!isOpen) {
      setQuery("");
      setResults([]);
      setHighlightedIndex(0);
    }
  }, [isOpen]);

  useEffect(() => {
    setHighlightedIndex(0);
  }, [query]);

  const dialogRef = useDialogFocus({
    active: isOpen,
    onClose,
    initialFocusRef: inputRef,
  });

  useEffect(() => {
    if (!isOpen) {
      return;
    }
    const trimmed = query.trim();
    if (!trimmed) {
      setResults([]);
      return;
    }
    let active = true;
    const timer = window.setTimeout(() => {
      setSearching(true);
      void onSearchMeetings(trimmed)
        .then((hits) => {
          if (active) {
            setResults(hits);
          }
        })
        .finally(() => {
          if (active) {
            setSearching(false);
          }
        });
    }, 180);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [isOpen, onSearchMeetings, query]);

  if (!isOpen) {
    return null;
  }

  const quickActions = [
    {
      id: "toggle-recording",
      label: isRecording
        ? t("commandPalette.stopMeeting")
        : t("commandPalette.startMeeting"),
      icon: isRecording ? Square : Mic,
      onRun: () => {
        onToggleRecording();
        onClose();
      },
    },
    {
      id: "open-onboarding",
      label: t("commandPalette.openSetupWizard"),
      icon: Wand2,
      onRun: () => {
        onClose();
        onOpenOnboarding();
      },
    },
    {
      id: "go-meeting",
      label: t("commandPalette.goMeeting"),
      icon: FileText,
      onRun: () => {
        onNavigateTab("meeting");
        onClose();
      },
    },
    {
      id: "go-insights",
      label: t("commandPalette.goInsights"),
      icon: Sparkles,
      onRun: () => {
        onNavigateTab("insights");
        onClose();
      },
    },
    {
      id: "go-analytics",
      label: t("commandPalette.openAnalytics"),
      icon: BarChart3,
      onRun: () => {
        onNavigateTab("analytics");
        onClose();
      },
    },
    {
      id: "go-admin",
      label: t("commandPalette.openAdmin"),
      icon: Building2,
      onRun: () => {
        onNavigateTab("admin");
        onClose();
      },
    },
    {
      id: "go-history",
      label: t("commandPalette.goHistory"),
      icon: History,
      onRun: () => {
        onNavigateTab("history");
        onClose();
      },
    },
    {
      id: "run-audio-test",
      label: t("commandPalette.runAudioTest"),
      icon: AudioLines,
      onRun: () => {
        onRunAudioTest();
        onNavigateTab("history");
        onClose();
      },
    },
  ];

  const normalizedQuery = query.trim().toLowerCase();
  const filteredActions = normalizedQuery
    ? quickActions.filter((action) =>
        action.label.toLowerCase().includes(normalizedQuery)
      )
    : quickActions;

  const meetingItems = query.trim()
    ? results.map((hit) => ({
        id: `command-option-meeting-${hit.meeting.id}`,
        onRun: () => {
          onSelectMeeting(hit.meeting.id);
          onClose();
        },
      }))
    : [];
  const actionItems = filteredActions.map((action) => ({
    id: `command-option-action-${action.id}`,
    onRun: action.onRun,
  }));
  const flatItems = [...meetingItems, ...actionItems];
  const activeIndex =
    flatItems.length === 0
      ? -1
      : Math.min(highlightedIndex, flatItems.length - 1);
  const activeDescendant =
    activeIndex >= 0 ? flatItems[activeIndex].id : undefined;

  const handleInputKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    if (flatItems.length === 0) {
      return;
    }
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const delta = e.key === "ArrowDown" ? 1 : -1;
      setHighlightedIndex((prev) => {
        const current = Math.min(prev, flatItems.length - 1);
        return (current + delta + flatItems.length) % flatItems.length;
      });
    } else if (e.key === "Enter") {
      const item = flatItems[activeIndex];
      if (item) {
        e.preventDefault();
        item.onRun();
      }
    }
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={t("commandPalette.dialogAria")}
      onClick={onClose}
      className="fixed inset-0 z-50 flex items-start justify-center bg-black/70 px-4 pt-20 backdrop-blur-sm"
    >
      <div
        ref={dialogRef}
        tabIndex={-1}
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-xl overflow-hidden rounded-2xl border border-line bg-white text-stone-900 shadow-2xl dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-100"
      >
        <div className="flex items-center gap-2 border-b border-stone-200 px-4 py-3 dark:border-zinc-800">
          <Search className="h-4 w-4 text-stone-400 dark:text-zinc-500" aria-hidden="true" />
          <input
            ref={inputRef}
            type="search"
            aria-label={t("commandPalette.searchAria")}
            aria-activedescendant={activeDescendant}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={handleInputKeyDown}
            placeholder={t("commandPalette.searchPlaceholder")}
            className="w-full bg-transparent text-sm text-stone-900 placeholder:text-stone-400 focus:outline-none dark:text-zinc-100 dark:placeholder:text-zinc-500"
          />
          <button
            type="button"
            aria-label={t("commandPalette.closeAria")}
            onClick={onClose}
            className="rounded-md p-1 text-stone-400 hover:bg-stone-100 dark:text-zinc-400 dark:hover:bg-zinc-800"
          >
            <X className="h-4 w-4" aria-hidden="true" />
          </button>
        </div>

        <div className="max-h-96 overflow-y-auto p-3 space-y-4">
          {query.trim() && (
            <div>
              <p className="px-2 pb-1.5 text-[11px] font-semibold tracking-wide text-stone-500 uppercase dark:text-zinc-400">
                {t("commandPalette.searchResults")}{" "}
                {searching ? t("commandPalette.searching") : ""}
              </p>
              {results.length === 0 ? (
                <p className="px-2 py-2 text-xs text-stone-500 dark:text-zinc-400">
                  {t("commandPalette.noMatch")} &ldquo;{query.trim()}&rdquo;.
                </p>
              ) : (
                <ul
                  role="listbox"
                  aria-label={t("commandPalette.searchResults")}
                  className="space-y-1"
                >
                  {results.map((hit, index) => {
                    const selected = activeIndex === index;
                    return (
                      <li key={hit.meeting.id} role="presentation">
                        <button
                          id={meetingItems[index].id}
                          type="button"
                          role="option"
                          aria-selected={selected}
                          onClick={meetingItems[index].onRun}
                          className={`flex w-full items-center justify-between gap-3 rounded-lg px-2.5 py-2 text-left hover:bg-stone-100 dark:hover:bg-zinc-800 ${
                            selected ? "bg-stone-100 dark:bg-zinc-800" : ""
                          }`}
                        >
                          <div className="min-w-0 flex-1">
                            <p className="truncate text-xs font-semibold">
                              {hit.meeting.title || t("meeting.untitledMeeting")}
                            </p>
                            {hit.snippet && (
                              <p className="truncate text-[11px] text-stone-500 dark:text-zinc-400">
                                {hit.snippet}
                              </p>
                            )}
                          </div>
                          <StatusBadge status={hit.meeting.status} variant="plain" />
                        </button>
                      </li>
                    );
                  })}
                </ul>
              )}
            </div>
          )}

          <div>
            <p className="px-2 pb-1.5 text-[11px] font-semibold tracking-wide text-stone-500 uppercase dark:text-zinc-400">
              {t("commandPalette.quickActions")}
            </p>
            <ul
              role="listbox"
              aria-label={t("commandPalette.quickActions")}
              className="space-y-1"
            >
              {filteredActions.map((action, index) => {
                const Icon = action.icon;
                const flatIndex = meetingItems.length + index;
                const selected = activeIndex === flatIndex;
                return (
                  <li key={action.id} role="presentation">
                    <button
                      id={actionItems[index].id}
                      type="button"
                      role="option"
                      aria-selected={selected}
                      onClick={action.onRun}
                      className={`flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-xs font-medium hover:bg-stone-100 dark:hover:bg-zinc-800 ${
                        selected ? "bg-stone-100 dark:bg-zinc-800" : ""
                      }`}
                    >
                      <Icon className="h-3.5 w-3.5 text-indigo-400" aria-hidden="true" />
                      <span>{action.label}</span>
                    </button>
                  </li>
                );
              })}
            </ul>
          </div>
        </div>
      </div>
    </div>
  );
}
