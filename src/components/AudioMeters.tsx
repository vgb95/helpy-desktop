import { useEffect, useState } from "react";
import { Mic, Volume2 } from "lucide-react";
import type { HelpyClient } from "../api";
import { useI18n } from "../i18n";
import type { AudioLevels } from "../types";

interface AudioMetersProps {
  client: HelpyClient;
  initialLevels: AudioLevels;
  isRecording: boolean;
  isSimulating?: boolean;
}

const EQ_BAR_DELAYS = ["0ms", "120ms", "240ms", "360ms", "180ms", "90ms", "270ms"];

function meterWidthPercent(rms: number): number {
  return Math.round(Math.min(1, Math.max(0, rms * 3.5)) * 100);
}

export function AudioMeters({
  client,
  initialLevels,
  isRecording,
  isSimulating = false,
  compact = false,
}: AudioMetersProps & { compact?: boolean }) {
  const { t } = useI18n();
  const [levels, setLevels] = useState<AudioLevels>(initialLevels);

  useEffect(() => {
    setLevels(initialLevels);
  }, [initialLevels]);

  const eqActive = isRecording || isSimulating;

  useEffect(() => {
    if (!eqActive) {
      return;
    }
    let active = true;
    let unlisten: (() => void) | null = null;

    void client
      .onAudioLevels((nextLevels) => {
        if (!active) {
          return;
        }
        setLevels((prev) => {
          const prevMic = meterWidthPercent(prev.mic_rms);
          const nextMic = meterWidthPercent(nextLevels.mic_rms);
          const prevSys = meterWidthPercent(prev.system_rms);
          const nextSys = meterWidthPercent(nextLevels.system_rms);
          if (prevMic === nextMic && prevSys === nextSys) {
            return prev;
          }
          return nextLevels;
        });
      })
      .then((fn) => {
        if (active) {
          unlisten = fn;
        } else {
          fn();
        }
      });

    return () => {
      active = false;
      if (unlisten) {
        unlisten();
      }
    };
  }, [client, eqActive]);

  const micPct = meterWidthPercent(levels.mic_rms);
  const sysPct = meterWidthPercent(levels.system_rms);

  if (compact) {
    return (
      <div className="flex items-center gap-3">
        <div
          aria-hidden="true"
          className="flex h-6 items-end gap-0.5 rounded-lg bg-stone-100 px-2 py-1 dark:bg-zinc-800"
        >
          {EQ_BAR_DELAYS.map((delay, idx) => (
            <span
              key={idx}
              className={`w-0.5 rounded-full ${
                eqActive
                  ? "helpy-eq-bar h-3.5 bg-gradient-to-t from-emerald-500 to-indigo-500"
                  : "h-1.5 bg-stone-300 dark:bg-zinc-600"
              }`}
              style={eqActive ? { animationDelay: delay } : undefined}
            />
          ))}
        </div>
        <div className="flex items-center gap-2 text-[11px] text-stone-600 dark:text-zinc-400">
          <div className="w-16">
            <div className="mb-0.5 flex items-center justify-between gap-1">
              <Mic className="h-3 w-3 text-emerald-500" aria-hidden="true" />
              <span className="tabular-nums">{micPct}%</span>
            </div>
            <div className="h-1.5 w-full overflow-hidden rounded-full bg-stone-200 dark:bg-zinc-800">
              <div
                data-testid="meter-mic"
                className="h-full w-full origin-left rounded-full bg-emerald-500 transition-transform duration-100"
                style={{ transform: `scaleX(${micPct / 100})` }}
              />
            </div>
          </div>
          <div className="w-16">
            <div className="mb-0.5 flex items-center justify-between gap-1">
              <Volume2 className="h-3 w-3 text-indigo-400" aria-hidden="true" />
              <span className="tabular-nums">{sysPct}%</span>
            </div>
            <div className="h-1.5 w-full overflow-hidden rounded-full bg-stone-200 dark:bg-zinc-800">
              <div
                data-testid="meter-system"
                className="h-full w-full origin-left rounded-full bg-indigo-500 transition-transform duration-100"
                style={{ transform: `scaleX(${sysPct / 100})` }}
              />
            </div>
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="space-y-3">
      <div className="flex items-center justify-end">
        <div
          aria-hidden="true"
          className="flex h-7 items-end gap-1 rounded-lg border border-stone-200 bg-stone-50 px-2.5 py-1.5 dark:border-zinc-800 dark:bg-zinc-950"
        >
          {EQ_BAR_DELAYS.map((delay, idx) => (
            <span
              key={idx}
              className={`w-1 rounded-full ${
                eqActive
                  ? "helpy-eq-bar h-4 bg-gradient-to-t from-emerald-500 to-indigo-500"
                  : "h-1.5 bg-stone-300 dark:bg-zinc-700"
              }`}
              style={eqActive ? { animationDelay: delay } : undefined}
            />
          ))}
        </div>
      </div>

      <div>
        <div className="mb-1 flex items-center justify-between text-xs text-stone-600 dark:text-zinc-400">
          <span className="inline-flex items-center gap-1 font-medium">
            <Mic className="h-3.5 w-3.5 text-emerald-500" aria-hidden="true" />
            {t("meeting.micMe")}
          </span>
          <span className="tabular-nums text-[11px]">{micPct}%</span>
        </div>
        <div className="h-2 w-full overflow-hidden rounded-full bg-stone-100 dark:bg-zinc-800">
          <div
            data-testid="meter-mic"
            className="h-full w-full origin-left rounded-full bg-emerald-500 transition-transform duration-100"
            style={{ transform: `scaleX(${micPct / 100})` }}
          />
        </div>
      </div>

      <div>
        <div className="mb-1 flex items-center justify-between text-xs text-stone-600 dark:text-zinc-400">
          <span className="inline-flex items-center gap-1 font-medium">
            <Volume2 className="h-3.5 w-3.5 text-indigo-400" aria-hidden="true" />
            {t("meeting.systemOthers")}
          </span>
          <span className="tabular-nums text-[11px]">{sysPct}%</span>
        </div>
        <div className="h-2 w-full overflow-hidden rounded-full bg-stone-100 dark:bg-zinc-800">
          <div
            data-testid="meter-system"
            className="h-full w-full origin-left rounded-full bg-indigo-500 transition-transform duration-100"
            style={{ transform: `scaleX(${sysPct / 100})` }}
          />
        </div>
      </div>
    </div>
  );
}
