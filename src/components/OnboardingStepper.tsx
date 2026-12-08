import { CheckCircle2 } from "lucide-react";
import { useI18n } from "../i18n";

interface OnboardingStepperProps {
  currentStage: 1 | 2 | 3;
}

export function OnboardingStepper({ currentStage }: OnboardingStepperProps) {
  const { t } = useI18n();

  const stages: Array<{ stage: 1 | 2 | 3; label: string }> = [
    { stage: 1, label: t("stepper.stage1") },
    { stage: 2, label: t("stepper.stage2") },
    { stage: 3, label: t("stepper.stage3") },
  ];

  return (
    <div
      data-testid="onboarding-stepper"
      className="mx-auto flex w-full max-w-2xl items-center justify-center gap-2 rounded-2xl border border-stone-200/90 bg-white/80 px-3.5 py-2 text-[11px] font-medium backdrop-blur dark:border-zinc-800 dark:bg-zinc-900/75"
    >
      {stages.map((item, idx) => {
        const done = item.stage < currentStage;
        const active = item.stage === currentStage;
        return (
          <div key={item.stage} className="flex items-center gap-2">
            <div
              className={`inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 transition ${
                active
                  ? "bg-[#0A66FF] font-semibold text-white shadow-xs"
                  : done
                    ? "bg-emerald-500/15 text-emerald-700 dark:text-emerald-300"
                    : "text-stone-500 dark:text-zinc-400"
              }`}
            >
              {done ? (
                <CheckCircle2 className="h-3.5 w-3.5" aria-hidden="true" />
              ) : (
                <span className="inline-flex h-4 w-4 items-center justify-center rounded-full border border-current text-[10px] font-bold">
                  {item.stage}
                </span>
              )}
              <span>{item.label}</span>
            </div>
            {idx < stages.length - 1 && (
              <span
                aria-hidden="true"
                className="hidden h-px w-5 bg-stone-300 sm:inline-block dark:bg-zinc-700"
              />
            )}
          </div>
        );
      })}
    </div>
  );
}
