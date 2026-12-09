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
}: AudioMetersProps) {
  const { t } = useI18n();
  const [levels, setLevels] = useState<AudioLevels>(initialLevels);

  useEffect(() => {
    setLevels(initialLevels);
  }, [initialLevels]);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | null = null;

    void client.onAudioLevels((nextLevels) => {
      if (active) {
        setLevels(nextLevels);
      }
    }).then((fn) => {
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
  }, [client]);

  const eqActive = isRecording || isSimulating;
  const micPct = meterWidthPercent(levels.mic_rms);
  const sysPct = meterWidthPercent(levels.system_rms);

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
          <span className="font-mono text-[11px]">
            {micPct}% · {levels.mic_rms.toFixed(3)}
          </span>
        </div>
        <div className="h-2 w-full overflow-hidden rounded-full bg-stone-100 dark:bg-zinc-800">
          <div
            data-testid="meter-mic"
            className="h-full rounded-full bg-emerald-500 transition-all duration-150"
            style={{ width: `${micPct}%` }}
          />
        </div>
      </div>

      <div>
        <div className="mb-1 flex items-center justify-between text-xs text-stone-600 dark:text-zinc-400">
          <span className="inline-flex items-center gap-1 font-medium">
            <Volume2 className="h-3.5 w-3.5 text-indigo-400" aria-hidden="true" />
            {t("meeting.systemOthers")}
          </span>
          <span className="font-mono text-[11px]">
            {sysPct}% · {levels.system_rms.toFixed(3)}
          </span>
        </div>
        <div className="h-2 w-full overflow-hidden rounded-full bg-stone-100 dark:bg-zinc-800">
          <div
            data-testid="meter-system"
            className="h-full rounded-full bg-indigo-500 transition-all duration-150"
            style={{ width: `${sysPct}%` }}
          />
        </div>
      </div>
    </div>
  );
}
