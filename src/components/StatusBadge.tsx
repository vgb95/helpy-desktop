import { useI18n } from "../i18n";
import type { MeetingStatus } from "../types";

export type StatusBadgeStatus = MeetingStatus | "PENDING" | "SENT";

const STATUS_BADGE_STYLES: Record<StatusBadgeStatus, string> = {
  IDLE: "border-line bg-white text-subtle dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-300",
  RECORDING:
    "border-rose-300 bg-rose-50 text-rose-700 dark:border-rose-500/40 dark:bg-rose-500/15 dark:text-rose-300",
  FINALIZING_TRANSCRIPT:
    "border-amber-300 bg-amber-50 text-amber-700 dark:border-amber-500/40 dark:bg-amber-500/15 dark:text-amber-300",
  GENERATING_INSIGHTS:
    "border-indigo-300 bg-indigo-50 text-indigo-700 dark:border-indigo-500/40 dark:bg-indigo-500/15 dark:text-indigo-300",
  READY_FOR_REVIEW:
    "border-emerald-300 bg-emerald-50 text-emerald-700 dark:border-emerald-500/40 dark:bg-emerald-500/15 dark:text-emerald-300",
  DISPATCHING:
    "border-indigo-300 bg-indigo-50 text-indigo-700 dark:border-indigo-500/40 dark:bg-indigo-500/15 dark:text-indigo-300",
  COMPLETED:
    "border-ink bg-ink text-white dark:border-emerald-500/30 dark:bg-emerald-500/20 dark:text-emerald-200",
  FAILED:
    "border-red-300 bg-red-50 text-red-700 dark:border-red-500/40 dark:bg-red-500/15 dark:text-red-300",
  SENT: "border-emerald-300 bg-emerald-50 text-emerald-700 dark:border-emerald-500/40 dark:bg-emerald-500/15 dark:text-emerald-300",
  PENDING:
    "border-amber-300 bg-amber-50 text-amber-700 dark:border-amber-500/40 dark:bg-amber-500/15 dark:text-amber-300",
};

const VARIANTS = {
  outline: "border px-2 py-0.5",
  plain: "px-2 py-0.5",
} as const;

interface StatusBadgeProps {
  status: StatusBadgeStatus;
  label?: string;
  variant?: keyof typeof VARIANTS;
  dotClassName?: string;
  srStatus?: string;
  testId?: string;
  className?: string;
}

export function StatusBadge({
  status,
  label,
  variant = "outline",
  dotClassName,
  srStatus,
  testId,
  className = "",
}: StatusBadgeProps) {
  const { t } = useI18n();
  const text =
    label ??
    (status === "SENT"
      ? t("status.COMPLETED")
      : status === "PENDING"
        ? t("insights.pending")
        : t(`status.${status}`));

  return (
    <span
      data-testid={testId}
      className={`inline-flex shrink-0 items-center gap-1.5 rounded-full text-[10px] font-medium ${VARIANTS[variant]} ${STATUS_BADGE_STYLES[status]} ${className}`}
    >
      {dotClassName && (
        <span className={`h-1.5 w-1.5 rounded-full ${dotClassName}`} aria-hidden="true" />
      )}
      <span>{text}</span>
      {srStatus && <span className="sr-only"> {srStatus}</span>}
    </span>
  );
}
