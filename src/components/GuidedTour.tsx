import { useEffect, useState } from "react";
import {
  ArrowLeft,
  ArrowRight,
  BarChart3,
  Building2,
  CheckCircle2,
  FileText,
  Mic,
  Play,
  Settings2,
  Sparkles,
  X,
} from "lucide-react";
import { useI18n } from "../i18n";
import type { CompanionMood, ViewTab } from "../types";
import { HelpyMascot } from "./HelpyMascot";
import { OnboardingStepper } from "./OnboardingStepper";

interface GuidedTourProps {
  isOpen: boolean;
  onNavigateTab: (tab: ViewTab) => void;
  onHighlightTarget?: (targetId: string | null) => void;
  onComplete: () => Promise<void> | void;
  onRunDemo?: () => Promise<void> | void;
}

interface TourControlItem {
  labelKey: string;
  descKey: string;
}

interface TourStepSpec {
  id: string;
  tab: ViewTab;
  spotlightTarget: "sidebar" | "main" | "companion";
  mood: CompanionMood;
  icon: typeof Mic;
  accentClass: string;
  badgeKey: string;
  titleKey: string;
  bodyKey: string;
  controls: TourControlItem[];
}

const TOUR_STEPS: TourStepSpec[] = [
  {
    id: "sidebar",
    tab: "meeting",
    spotlightTarget: "sidebar",
    mood: "waving",
    icon: Sparkles,
    accentClass: "border-[#0A66FF]/35 bg-[#0A66FF]/8 text-[#0A66FF] dark:text-sky-300",
    badgeKey: "tour.stop1Badge",
    titleKey: "tour.stop1Title",
    bodyKey: "tour.stop1Body",
    controls: [
      { labelKey: "tour.stop1Ctrl1Label", descKey: "tour.stop1Ctrl1Desc" },
      { labelKey: "tour.stop1Ctrl2Label", descKey: "tour.stop1Ctrl2Desc" },
      { labelKey: "tour.stop1Ctrl3Label", descKey: "tour.stop1Ctrl3Desc" },
      { labelKey: "tour.stop1Ctrl4Label", descKey: "tour.stop1Ctrl4Desc" },
    ],
  },
  {
    id: "capture",
    tab: "meeting",
    spotlightTarget: "main",
    mood: "listening",
    icon: Mic,
    accentClass: "border-emerald-500/35 bg-emerald-500/8 text-emerald-700 dark:text-emerald-300",
    badgeKey: "tour.stop2Badge",
    titleKey: "tour.stop2Title",
    bodyKey: "tour.stop2Body",
    controls: [
      { labelKey: "tour.stop2Ctrl1Label", descKey: "tour.stop2Ctrl1Desc" },
      { labelKey: "tour.stop2Ctrl2Label", descKey: "tour.stop2Ctrl2Desc" },
      { labelKey: "tour.stop2Ctrl3Label", descKey: "tour.stop2Ctrl3Desc" },
      { labelKey: "tour.stop2Ctrl4Label", descKey: "tour.stop2Ctrl4Desc" },
    ],
  },
  {
    id: "notes",
    tab: "meeting",
    spotlightTarget: "main",
    mood: "thinking",
    icon: FileText,
    accentClass: "border-indigo-500/35 bg-indigo-500/8 text-indigo-700 dark:text-indigo-300",
    badgeKey: "tour.stop3Badge",
    titleKey: "tour.stop3Title",
    bodyKey: "tour.stop3Body",
    controls: [
      { labelKey: "tour.stop3Ctrl1Label", descKey: "tour.stop3Ctrl1Desc" },
      { labelKey: "tour.stop3Ctrl2Label", descKey: "tour.stop3Ctrl2Desc" },
      { labelKey: "tour.stop3Ctrl3Label", descKey: "tour.stop3Ctrl3Desc" },
      { labelKey: "tour.stop3Ctrl4Label", descKey: "tour.stop3Ctrl4Desc" },
    ],
  },
  {
    id: "insights",
    tab: "insights",
    spotlightTarget: "main",
    mood: "happy",
    icon: CheckCircle2,
    accentClass: "border-amber-500/35 bg-amber-500/8 text-amber-700 dark:text-amber-300",
    badgeKey: "tour.stop4Badge",
    titleKey: "tour.stop4Title",
    bodyKey: "tour.stop4Body",
    controls: [
      { labelKey: "tour.stop4Ctrl1Label", descKey: "tour.stop4Ctrl1Desc" },
      { labelKey: "tour.stop4Ctrl2Label", descKey: "tour.stop4Ctrl2Desc" },
      { labelKey: "tour.stop4Ctrl3Label", descKey: "tour.stop4Ctrl3Desc" },
      { labelKey: "tour.stop4Ctrl4Label", descKey: "tour.stop4Ctrl4Desc" },
    ],
  },
  {
    id: "analytics",
    tab: "analytics",
    spotlightTarget: "main",
    mood: "thinking",
    icon: BarChart3,
    accentClass: "border-cyan-500/35 bg-cyan-500/8 text-cyan-700 dark:text-cyan-300",
    badgeKey: "tour.stop5Badge",
    titleKey: "tour.stop5Title",
    bodyKey: "tour.stop5Body",
    controls: [
      { labelKey: "tour.stop5Ctrl1Label", descKey: "tour.stop5Ctrl1Desc" },
      { labelKey: "tour.stop5Ctrl2Label", descKey: "tour.stop5Ctrl2Desc" },
      { labelKey: "tour.stop5Ctrl3Label", descKey: "tour.stop5Ctrl3Desc" },
      { labelKey: "tour.stop5Ctrl4Label", descKey: "tour.stop5Ctrl4Desc" },
    ],
  },
  {
    id: "admin",
    tab: "admin",
    spotlightTarget: "main",
    mood: "idle",
    icon: Building2,
    accentClass: "border-violet-500/35 bg-violet-500/8 text-violet-700 dark:text-violet-300",
    badgeKey: "tour.stop6Badge",
    titleKey: "tour.stop6Title",
    bodyKey: "tour.stop6Body",
    controls: [
      { labelKey: "tour.stop6Ctrl1Label", descKey: "tour.stop6Ctrl1Desc" },
      { labelKey: "tour.stop6Ctrl2Label", descKey: "tour.stop6Ctrl2Desc" },
      { labelKey: "tour.stop6Ctrl3Label", descKey: "tour.stop6Ctrl3Desc" },
      { labelKey: "tour.stop6Ctrl4Label", descKey: "tour.stop6Ctrl4Desc" },
    ],
  },
  {
    id: "settings_companion",
    tab: "history",
    spotlightTarget: "main",
    mood: "happy",
    icon: Settings2,
    accentClass: "border-emerald-500/35 bg-emerald-500/8 text-emerald-700 dark:text-emerald-300",
    badgeKey: "tour.stop7Badge",
    titleKey: "tour.stop7Title",
    bodyKey: "tour.stop7Body",
    controls: [
      { labelKey: "tour.stop7Ctrl1Label", descKey: "tour.stop7Ctrl1Desc" },
      { labelKey: "tour.stop7Ctrl2Label", descKey: "tour.stop7Ctrl2Desc" },
      { labelKey: "tour.stop7Ctrl3Label", descKey: "tour.stop7Ctrl3Desc" },
      { labelKey: "tour.stop7Ctrl4Label", descKey: "tour.stop7Ctrl4Desc" },
    ],
  },
];

export function GuidedTour({
  isOpen,
  onNavigateTab,
  onHighlightTarget,
  onComplete,
  onRunDemo,
}: GuidedTourProps) {
  const { t } = useI18n();
  const [stepIndex, setStepIndex] = useState(0);
  const [isFinishing, setIsFinishing] = useState(false);

  useEffect(() => {
    if (isOpen) {
      setStepIndex(0);
    } else if (onHighlightTarget) {
      onHighlightTarget(null);
    }
  }, [isOpen, onHighlightTarget]);

  const step = TOUR_STEPS[stepIndex] ?? TOUR_STEPS[0];

  useEffect(() => {
    if (!isOpen) {
      return;
    }
    onNavigateTab(step.tab);
    if (onHighlightTarget) {
      onHighlightTarget(step.spotlightTarget);
    }
  }, [isOpen, step.id, step.tab, step.spotlightTarget, onNavigateTab, onHighlightTarget]);

  useEffect(() => {
    if (!isOpen) {
      return;
    }
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        void handleFinish(false);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  });

  if (!isOpen) {
    return null;
  }

  const StepIcon = step.icon;
  const isFirst = stepIndex === 0;
  const isLast = stepIndex === TOUR_STEPS.length - 1;

  const handleFinish = async (runDemoAfter: boolean) => {
    if (isFinishing) {
      return;
    }
    setIsFinishing(true);
    try {
      if (onHighlightTarget) {
        onHighlightTarget(null);
      }
      onNavigateTab("meeting");
      await onComplete();
      if (runDemoAfter && onRunDemo) {
        await onRunDemo();
      }
    } finally {
      setIsFinishing(false);
    }
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={t("tour.dialogLabel")}
      className="pointer-events-none fixed inset-0 z-50 flex items-end justify-center bg-stone-950/35 p-3 sm:p-5"
    >
      <div className="helpy-animate-fade-up pointer-events-auto w-full max-w-3xl overflow-hidden rounded-3xl border border-stone-200 bg-white/97 text-stone-900 shadow-2xl backdrop-blur-xl dark:border-zinc-700 dark:bg-zinc-900/97 dark:text-zinc-100">
        {/* Progress bar */}
        <div className="h-1.5 w-full bg-stone-100 dark:bg-zinc-800">
          <div
            className="h-full bg-gradient-to-r from-[#0A66FF] to-emerald-500 transition-all duration-300"
            style={{ width: `${((stepIndex + 1) / TOUR_STEPS.length) * 100}%` }}
          />
        </div>

        <div className="space-y-3.5 p-4 sm:p-6">
          <OnboardingStepper currentStage={3} />

          <div className="flex items-start justify-between gap-3">
            <div className="flex items-center gap-3.5">
              <HelpyMascot mood={step.mood} size="md" showGlow />
              <div>
                <div className="flex flex-wrap items-center gap-2">
                  <span className="rounded-full bg-[#0A66FF]/15 px-2.5 py-0.5 text-[11px] font-semibold text-[#0A66FF] dark:text-sky-300">
                    {t(step.badgeKey)}
                  </span>
                  <span className="text-[11px] font-medium text-stone-500 dark:text-zinc-400">
                    {t("tour.stepCounter", {
                      current: stepIndex + 1,
                      total: TOUR_STEPS.length,
                    })}
                  </span>
                </div>
                <h2 className="mt-1 text-base font-bold tracking-tight sm:text-lg">
                  {t(step.titleKey)}
                </h2>
              </div>
            </div>

            <button
              type="button"
              aria-label={t("tour.closeLabel")}
              onClick={() => void handleFinish(false)}
              className="rounded-lg p-1.5 text-stone-500 hover:bg-stone-100 dark:text-zinc-400 dark:hover:bg-zinc-800"
            >
              <X className="h-4 w-4" aria-hidden="true" />
            </button>
          </div>

          <div key={step.id} className="helpy-animate-fade-up space-y-3">
            <p className="text-xs leading-relaxed text-stone-600 sm:text-sm dark:text-zinc-300">
              {t(step.bodyKey)}
            </p>

            <div className={`rounded-2xl border p-3 ${step.accentClass}`}>
              <div className="mb-2 flex items-center gap-2 text-[11px] font-bold tracking-wide uppercase">
                <StepIcon className="h-3.5 w-3.5" aria-hidden="true" />
                <span>{t("tour.controlsHeading")}</span>
              </div>
              <div className="grid gap-2 sm:grid-cols-2">
                {step.controls.map((ctrl) => (
                  <div
                    key={ctrl.labelKey}
                    className="rounded-xl border border-black/5 bg-white/85 px-3 py-2 text-stone-800 dark:border-white/5 dark:bg-zinc-950/75 dark:text-zinc-200"
                  >
                    <p className="text-[11px] font-bold text-[#0A66FF] dark:text-sky-300">
                      {t(ctrl.labelKey)}
                    </p>
                    <p className="mt-0.5 text-[11px] leading-snug text-stone-600 dark:text-zinc-400">
                      {t(ctrl.descKey)}
                    </p>
                  </div>
                ))}
              </div>
            </div>
          </div>

          {/* Step Dots + Navigation */}
          <div className="flex flex-wrap items-center justify-between gap-3 border-t border-stone-200 pt-3.5 dark:border-zinc-800">
            <div className="flex items-center gap-1.5">
              {TOUR_STEPS.map((item, idx) => (
                <button
                  key={item.id}
                  type="button"
                  aria-label={t("tour.stepCounter", {
                    current: idx + 1,
                    total: TOUR_STEPS.length,
                  })}
                  onClick={() => setStepIndex(idx)}
                  className={`h-2 rounded-full transition-all ${
                    idx === stepIndex
                      ? "w-7 bg-[#0A66FF]"
                      : "w-2 bg-stone-300 hover:bg-stone-400 dark:bg-zinc-700 dark:hover:bg-zinc-600"
                  }`}
                />
              ))}
            </div>

            <div className="flex flex-wrap items-center gap-2">
              {!isLast && (
                <button
                  type="button"
                  disabled={isFinishing}
                  onClick={() => void handleFinish(false)}
                  className="rounded-xl px-3 py-2 text-xs font-medium text-stone-500 hover:bg-stone-100 hover:text-stone-900 dark:text-zinc-400 dark:hover:bg-zinc-800 dark:hover:text-zinc-100"
                >
                  {t("tour.skip")}
                </button>
              )}

              {!isFirst && (
                <button
                  type="button"
                  onClick={() => setStepIndex((i) => Math.max(0, i - 1))}
                  className="inline-flex items-center gap-1 rounded-xl border border-stone-300 px-3.5 py-2 text-xs font-medium text-stone-700 hover:bg-stone-100 dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-zinc-800"
                >
                  <ArrowLeft className="h-3.5 w-3.5" aria-hidden="true" />
                  {t("tour.back")}
                </button>
              )}

              {isLast ? (
                <>
                  {onRunDemo && (
                    <button
                      type="button"
                      disabled={isFinishing}
                      onClick={() => void handleFinish(true)}
                      className="inline-flex items-center gap-1.5 rounded-xl border border-emerald-500/40 bg-emerald-500/10 px-3.5 py-2 text-xs font-semibold text-emerald-700 hover:bg-emerald-500/20 disabled:opacity-50 dark:text-emerald-300"
                    >
                      <Play className="h-3.5 w-3.5" aria-hidden="true" />
                      {t("tour.finishAndDemo")}
                    </button>
                  )}
                  <button
                    type="button"
                    disabled={isFinishing}
                    onClick={() => void handleFinish(false)}
                    className="inline-flex items-center gap-1.5 rounded-xl bg-[#0A66FF] px-5 py-2 text-xs font-semibold text-white shadow-sm hover:bg-blue-600 disabled:opacity-50"
                  >
                    <CheckCircle2 className="h-3.5 w-3.5" aria-hidden="true" />
                    {t("tour.finish")}
                  </button>
                </>
              ) : (
                <button
                  type="button"
                  onClick={() =>
                    setStepIndex((i) => Math.min(TOUR_STEPS.length - 1, i + 1))
                  }
                  className="inline-flex items-center gap-1 rounded-xl bg-[#0A66FF] px-4 py-2 text-xs font-semibold text-white shadow-sm hover:bg-blue-600"
                >
                  {t("tour.next")}
                  <ArrowRight className="h-3.5 w-3.5" aria-hidden="true" />
                </button>
              )}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
