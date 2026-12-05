import { useEffect, useState } from "react";
import {
  AudioLines,
  BarChart3,
  Building2,
  FileText,
  History,
  LogOut,
  Mic,
  Play,
  Search,
  Sparkles,
  Square,
  Wand2,
  X,
} from "lucide-react";
import type { MeetingSearchResult, ViewTab } from "../types";

interface CommandPaletteProps {
  isOpen: boolean;
  isRecording: boolean;
  onClose: () => void;
  onSearchMeetings: (query: string) => Promise<MeetingSearchResult[]>;
  onSelectMeeting: (meetingId: string) => void;
  onNavigateTab: (tab: ViewTab) => void;
  onToggleRecording: () => void;
  onSimulateMeeting: () => void;
  onOpenOnboarding: () => void;
  onRunAudioTest: () => void;
  onSignOut: () => void;
}

export function CommandPalette({
  isOpen,
  isRecording,
  onClose,
  onSearchMeetings,
  onSelectMeeting,
  onNavigateTab,
  onToggleRecording,
  onSimulateMeeting,
  onOpenOnboarding,
  onRunAudioTest,
  onSignOut,
}: CommandPaletteProps) {
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<MeetingSearchResult[]>([]);
  const [searching, setSearching] = useState(false);

  useEffect(() => {
    if (!isOpen) {
      setQuery("");
      setResults([]);
      return;
    }
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        onClose();
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [isOpen, onClose]);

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
    return () => {
      active = false;
    };
  }, [isOpen, onSearchMeetings, query]);

  if (!isOpen) {
    return null;
  }

  const quickActions = [
    {
      id: "toggle-recording",
      label: isRecording ? "Stop Meeting" : "Start Meeting",
      icon: isRecording ? Square : Mic,
      onRun: () => {
        onToggleRecording();
        onClose();
      },
    },
    {
      id: "simulate-meeting",
      label: "Simulate 2-Minute Meeting",
      icon: Play,
      onRun: () => {
        onSimulateMeeting();
        onClose();
      },
    },
    {
      id: "open-onboarding",
      label: "Open Setup Wizard",
      icon: Wand2,
      onRun: () => {
        onClose();
        onOpenOnboarding();
      },
    },
    {
      id: "go-meeting",
      label: "Go to Meeting",
      icon: FileText,
      onRun: () => {
        onNavigateTab("meeting");
        onClose();
      },
    },
    {
      id: "go-insights",
      label: "Go to Insights",
      icon: Sparkles,
      onRun: () => {
        onNavigateTab("insights");
        onClose();
      },
    },
    {
      id: "go-analytics",
      label: "Open Analytics Dashboard",
      icon: BarChart3,
      onRun: () => {
        onNavigateTab("analytics");
        onClose();
      },
    },
    {
      id: "go-admin",
      label: "Open Team Admin Console",
      icon: Building2,
      onRun: () => {
        onNavigateTab("admin");
        onClose();
      },
    },
    {
      id: "go-history",
      label: "Go to History & Settings",
      icon: History,
      onRun: () => {
        onNavigateTab("history");
        onClose();
      },
    },
    {
      id: "run-audio-test",
      label: "Run Audio Test",
      icon: AudioLines,
      onRun: () => {
        onRunAudioTest();
        onNavigateTab("history");
        onClose();
      },
    },
    {
      id: "sign-out",
      label: "Sign Out",
      icon: LogOut,
      onRun: () => {
        onSignOut();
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

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Command Palette"
      onClick={onClose}
      className="fixed inset-0 z-50 flex items-start justify-center bg-black/70 px-4 pt-20 backdrop-blur-sm"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-xl overflow-hidden rounded-2xl border border-stone-200 bg-white text-stone-900 shadow-2xl dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-100"
      >
        <div className="flex items-center gap-2 border-b border-stone-200 px-4 py-3 dark:border-zinc-800">
          <Search className="h-4 w-4 text-stone-400 dark:text-zinc-500" aria-hidden="true" />
          <input
            type="search"
            autoFocus
            aria-label="Command Palette Search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search meetings via FTS5 or run a quick action..."
            className="w-full bg-transparent text-sm text-stone-900 placeholder:text-stone-400 focus:outline-none dark:text-zinc-100 dark:placeholder:text-zinc-500"
          />
          <button
            type="button"
            aria-label="Close command palette"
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
                Meeting Search Results {searching ? "(Searching...)" : ""}
              </p>
              {results.length === 0 ? (
                <p className="px-2 py-2 text-xs text-stone-500 dark:text-zinc-400">
                  No meetings matched &ldquo;{query.trim()}&rdquo;.
                </p>
              ) : (
                <ul className="space-y-1">
                  {results.map((hit) => (
                    <li key={hit.meeting.id}>
                      <button
                        type="button"
                        onClick={() => {
                          onSelectMeeting(hit.meeting.id);
                          onClose();
                        }}
                        className="flex w-full items-center justify-between gap-3 rounded-lg px-2.5 py-2 text-left hover:bg-stone-100 dark:hover:bg-zinc-800"
                      >
                        <div className="min-w-0 flex-1">
                          <p className="truncate text-xs font-semibold">
                            {hit.meeting.title || "Untitled Meeting"}
                          </p>
                          {hit.snippet && (
                            <p className="truncate text-[11px] text-stone-500 dark:text-zinc-400">
                              {hit.snippet}
                            </p>
                          )}
                        </div>
                        <span className="shrink-0 rounded-full bg-indigo-500/15 px-2 py-0.5 text-[10px] font-medium text-indigo-400">
                          {hit.meeting.status}
                        </span>
                      </button>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          )}

          <div>
            <p className="px-2 pb-1.5 text-[11px] font-semibold tracking-wide text-stone-500 uppercase dark:text-zinc-400">
              Quick Actions
            </p>
            <ul className="space-y-1">
              {filteredActions.map((action) => {
                const Icon = action.icon;
                return (
                  <li key={action.id}>
                    <button
                      type="button"
                      onClick={action.onRun}
                      className="flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-xs font-medium hover:bg-stone-100 dark:hover:bg-zinc-800"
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
