import helpyMascotPng from "../assets/helpy-mascot.png";
import type { CompanionMood } from "../types";

interface HelpyMascotProps {
  mood?: CompanionMood;
  size?: "xs" | "sm" | "md" | "lg" | "xl";
  showGlow?: boolean;
  className?: string;
}

const SIZE_CLASSES: Record<NonNullable<HelpyMascotProps["size"]>, string> = {
  xs: "h-7 w-7",
  sm: "h-10 w-10",
  md: "h-14 w-14",
  lg: "h-20 w-20",
  xl: "h-28 w-28",
};

const MOOD_ANIMATION_CLASSES: Record<CompanionMood, string> = {
  idle: "helpy-animate-float",
  waving: "helpy-animate-wave",
  listening: "helpy-animate-float",
  thinking: "helpy-animate-float",
  happy: "helpy-animate-wave",
};

export function HelpyMascot({
  mood = "idle",
  size = "md",
  showGlow = false,
  className = "",
}: HelpyMascotProps) {
  const showPulseRing = mood === "listening" || mood === "thinking";

  return (
    <div
      className={`relative inline-flex shrink-0 items-center justify-center select-none ${SIZE_CLASSES[size]} ${className}`}
    >
      {showGlow && (
        <span
          aria-hidden="true"
          className="pointer-events-none absolute -inset-2 rounded-full bg-[#0A66FF]/20 blur-md"
        />
      )}
      {showPulseRing && (
        <span
          aria-hidden="true"
          className="helpy-animate-pulse-ring pointer-events-none absolute -inset-1 rounded-full border border-[#0A66FF]/50"
        />
      )}
      <img
        src={helpyMascotPng}
        alt="Helpy Companion"
        data-testid="helpy-mascot"
        data-mood={mood}
        draggable={false}
        className={`relative h-full w-full object-contain drop-shadow-md ${MOOD_ANIMATION_CLASSES[mood]}`}
      />
    </div>
  );
}
