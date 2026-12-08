import { useEffect, useState } from "react";
import {
  ArrowLeft,
  ArrowRight,
  CheckCircle2,
  FileText,
  Mic,
  Play,
  Sparkles,
  X,
} from "lucide-react";
import { useI18n } from "../i18n";
import type { CompanionMood } from "../types";
import { HelpyMascot } from "./HelpyMascot";

interface GuidedTourProps {
  isOpen: boolean;
  onComplete: () => Promise<void> | void;
  onRunDemo?: () => Promise<void> | void;
}

interface TourStepSpec {
  id: string;
  mood: CompanionMood;
  icon: typeof Mic;
  accentClass: string;
  badgeKey: string;
  titleKey: string;
  bodyKey: string;
  previewTitleKey: string;
  previewDetailKey: string;
}

const TOUR_STEPS: TourStepSpec[] = [
  {
    id: "welcome",
    mood: "waving",
    icon: Sparkles,
    accentClass: "border-[#0A66FF]/35 bg-[#0A66FF]/10 text-[#0A66FF] dark:text-sky-300",
    badgeKey: "tour.step1Badge",
    titleKey: "tour.step1Title",
    bodyKey: "tour.step1Body",
    previewTitleKey: "tour.step1PreviewTitle",
    previewDetailKey: "tour.step1PreviewDetail",
  },
  {
    id: "capture",
    mood: "listening",
    icon: Mic,
    accentClass: "border-emerald-500/35 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300",
    badgeKey: "tour.step2Badge",
    titleKey: "tour.step2Title",
    bodyKey: "tour.step2Body",
    previewTitleKey: "tour.step2PreviewTitle",
    previewDetailKey: "tour.step2PreviewDetail",
  },
  {
    id: "notes",
    mood: "thinking",
    icon: FileText,
    accentClass: "border-indigo-500/35 bg-indigo-500/10 text-indigo-700 dark:text-indigo-300",
    badgeKey: "tour.step3Badge",
    titleKey: "tour.step3Title",
    bodyKey: "tour.step3Body",
    previewTitleKey: "tour.step3PreviewTitle",
    previewDetailKey: "tour.step3PreviewDetail",
  },
  {
    id: "companion",
    mood: "happy",
    icon: CheckCircle2,
    accentClass: "border-amber-500/35 bg-amber-500/10 text-amber-700 dark:text-amber-300",
    badgeKey: "tour.step4Badge",
    titleKey: "tour.step4Title",
    bodyKey: "tour.step4Body",
    previewTitleKey: "tour.step4PreviewTitle",
    previewDetailKey: "tour.step4PreviewDetail",
  },
];

export function GuidedTour({ isOpen, onComplete, onRunDemo }: GuidedTourProps) {
  const { t } = useI18n();
  const [stepIndex, setStepIndex] = useState(0);
  const [isFinishing, setIsFinishing] = useState(false);

  useEffect(() => {
    if (isOpen) {
      setStepIndex(0);
    }
  }, [isOpen]);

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

  const step = TOUR_STEPS[stepIndex] ?? TOUR_STEPS[0];
  const StepIcon = step.icon;
  const isFirst = stepIndex === 0;
  const isLast = stepIndex === TOUR_STEPS.length - 1;

  const handleFinish = async (runDemoAfter: boolean) => {
    if (isFinishing) {
      return;
    }
    setIsFinishing(true);
    try {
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
      className="fixed inset-0 z-50 flex items-center justify-center bg-stone-950/60 p-4 backdrop-blur-md sm:p-6"
    >
      <div className="helpy-animate-fade-up w-full max-w-2xl overflow-hidden rounded-3xl border border-stone-200 bg-white text-stone-900 shadow-2xl dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-100">
        {/* Progress bar */}
        <div className="h-1.5 w-full bg-stone-100 dark:bg-zinc-800">
          <div
            className="h-full bg-gradient-to-r from-[#0A66FF] to-emerald-500 transition-all duration-300"
            style={{ width: `${((stepIndex + 1) / TOUR_STEPS.length) * 100}%` }}
          />
        </div>

        <div className="p-6 sm:p-8">
          <div className="flex items-start justify-between gap-4">
            <div className="flex items-center gap-4">
              <HelpyMascot mood={step.mood} size="lg" showGlow />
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
                <h2 className="mt-1.5 text-xl font-bold tracking-tight">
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

          <div key={step.id} className="helpy-animate-fade-up mt-6 space-y-4">
            <p className="text-sm leading-relaxed text-stone-600 dark:text-zinc-300">
              {t(step.bodyKey)}
            </p>

            <div className={`rounded-2xl border p-4 ${step.accentClass}`}>
              <div className="flex items-start gap-3">
                <div className="mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-xl bg-white/80 dark:bg-zinc-950/60">
                  <StepIcon className="h-4 w-4" aria-hidden="true" />
                </div>
                <div>
                  <p className="text-xs font-semibold">{t(step.previewTitleKey)}</p>
                  <p className="mt-1 text-xs leading-relaxed opacity-90">
                    {t(step.previewDetailKey)}
                  </p>
                </div>
              </div>
            </div>
          </div>

          {/* Step Dots + Controls */}
          <div className="mt-7 flex flex-wrap items-center justify-between gap-3 border-t border-stone-200 pt-5 dark:border-zinc-800">
            <div className="flex items-center gap-2">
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
