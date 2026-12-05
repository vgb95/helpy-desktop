import { useState } from "react";
import { Cloud, KeyRound, ShieldCheck, Sparkles, X } from "lucide-react";
import type { AppSettings, ExecutionMode, ModelPreset } from "../types";

interface OnboardingModalProps {
  isOpen: boolean;
  settings: AppSettings;
  presets: ModelPreset[];
  onClose: () => void;
  onSaveSettings: (next: AppSettings) => Promise<void>;
  onSaveSecret: (key: string, value: string) => Promise<void>;
}

export function OnboardingModal({
  isOpen,
  settings,
  presets,
  onClose,
  onSaveSettings,
  onSaveSecret,
}: OnboardingModalProps) {
  const [step, setStep] = useState<1 | 2>(1);
  const [selectedMode, setSelectedMode] = useState<ExecutionMode>(
    settings.execution_mode === "cloud" ? "cloud" : "local"
  );
  const [openRouterKey, setOpenRouterKey] = useState("");
  const [groqKey, setGroqKey] = useState("");
  const [ollamaUrl, setOllamaUrl] = useState(settings.llm_base_url);
  const [ollamaModel, setOllamaModel] = useState(settings.llm_model);
  const [whisperModelPath, setWhisperModelPath] = useState(
    settings.whisper_model_path ?? ""
  );
  const [vadModelPath, setVadModelPath] = useState(settings.vad_model_path ?? "");
  const [isSaving, setIsSaving] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  if (!isOpen) {
    return null;
  }

  const openRouterPreset = presets.find((p) => p.id === "openrouter-free");
  const groqPreset = presets.find((p) => p.id === "groq-whisper-turbo");
  const ollamaPreset = presets.find((p) => p.id === "ollama-qwen25-7b");

  const handleComplete = async () => {
    setErrorMsg(null);
    setIsSaving(true);
    try {
      if (selectedMode === "cloud") {
        if (openRouterKey.trim()) {
          await onSaveSecret("openrouter_api_key", openRouterKey.trim());
        }
        if (groqKey.trim()) {
          await onSaveSecret("groq_api_key", groqKey.trim());
        }
        await onSaveSettings({
          ...settings,
          execution_mode: "cloud",
          llm_backend: "openrouter",
          llm_base_url: openRouterPreset?.base_url ?? "https://openrouter.ai/api/v1",
          llm_model: openRouterPreset?.model ?? "openrouter/free",
          byok_secret_key: "openrouter_api_key",
          stt_backend: "groq_whisper",
          stt_cloud_base_url:
            groqPreset?.base_url ??
            "https://api.groq.com/openai/v1/audio/transcriptions",
          stt_cloud_model: groqPreset?.model ?? "whisper-large-v3-turbo",
          stt_secret_key: "groq_api_key",
          onboarding_completed: true,
        });
      } else {
        await onSaveSettings({
          ...settings,
          execution_mode: "local",
          llm_backend: "ollama",
          llm_base_url:
            ollamaUrl.trim() ||
            ollamaPreset?.base_url ||
            "http://127.0.0.1:11434/v1",
          llm_model:
            ollamaModel.trim() ||
            ollamaPreset?.model ||
            "qwen2.5:7b-instruct-q4_K_M",
          byok_secret_key: null,
          stt_backend:
            settings.stt_backend === "mock" ? "mock" : "whisper_cpp",
          whisper_model_path: whisperModelPath.trim() || null,
          vad_model_path: vadModelPath.trim() || null,
          onboarding_completed: true,
        });
      }
      setOpenRouterKey("");
      setGroqKey("");
      onClose();
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setIsSaving(false);
    }
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Helpy Setup Wizard"
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 backdrop-blur-sm"
    >
      <div className="w-full max-w-xl rounded-2xl border border-stone-200 bg-white p-6 text-stone-900 shadow-2xl dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-100">
        <div className="flex items-start justify-between border-b border-stone-200 pb-4 dark:border-zinc-800">
          <div className="flex items-center gap-3">
            <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-indigo-500/15 text-indigo-500">
              <Sparkles className="h-5 w-5" aria-hidden="true" />
            </div>
            <div>
              <h2 className="text-base font-semibold">Helpy v0.2 Setup Wizard</h2>
              <p className="text-xs text-stone-500 dark:text-zinc-400">
                Step {step} of 2 · Choose how Helpy transcribes and summarizes your meetings
              </p>
            </div>
          </div>
          <button
            type="button"
            aria-label="Close setup wizard"
            onClick={onClose}
            className="rounded-lg p-1.5 text-stone-500 hover:bg-stone-100 dark:text-zinc-400 dark:hover:bg-zinc-800"
          >
            <X className="h-4 w-4" aria-hidden="true" />
          </button>
        </div>

        {step === 1 ? (
          <div className="mt-5 space-y-3">
            <p className="text-xs font-medium tracking-wide text-stone-500 uppercase dark:text-zinc-400">
              Step 1: Choose AI Mode
            </p>

            <button
              type="button"
              onClick={() => setSelectedMode("cloud")}
              className={`flex w-full items-start gap-3.5 rounded-xl border p-4 text-left transition ${
                selectedMode === "cloud"
                  ? "border-indigo-500 bg-indigo-500/10 ring-1 ring-indigo-500"
                  : "border-stone-200 bg-stone-50 hover:border-stone-300 dark:border-zinc-800 dark:bg-zinc-950/60 dark:hover:border-zinc-700"
              }`}
            >
              <Cloud className="mt-0.5 h-5 w-5 shrink-0 text-indigo-500" aria-hidden="true" />
              <div className="flex-1">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-sm font-semibold">
                    Cloud Fast Start (OpenRouter Free + Groq Whisper)
                  </span>
                  <span className="rounded-full bg-emerald-500/15 px-2 py-0.5 text-[11px] font-medium text-emerald-500">
                    Zero Local RAM
                  </span>
                </div>
                <p className="mt-1 text-xs text-stone-600 dark:text-zinc-400">
                  Instant cloud transcription and structured insights using OpenRouter&apos;s free router and Groq Whisper Turbo. Keys stay isolated in your OS Keychain.
                </p>
              </div>
            </button>

            <button
              type="button"
              onClick={() => setSelectedMode("local")}
              className={`flex w-full items-start gap-3.5 rounded-xl border p-4 text-left transition ${
                selectedMode === "local"
                  ? "border-emerald-500 bg-emerald-500/10 ring-1 ring-emerald-500"
                  : "border-stone-200 bg-stone-50 hover:border-stone-300 dark:border-zinc-800 dark:bg-zinc-950/60 dark:hover:border-zinc-700"
              }`}
            >
              <ShieldCheck className="mt-0.5 h-5 w-5 shrink-0 text-emerald-500" aria-hidden="true" />
              <div className="flex-1">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-sm font-semibold">
                    100% Private Local (Ollama + Whisper)
                  </span>
                  <span className="rounded-full bg-indigo-500/15 px-2 py-0.5 text-[11px] font-medium text-indigo-400">
                    Offline First
                  </span>
                </div>
                <p className="mt-1 text-xs text-stone-600 dark:text-zinc-400">
                  All audio capture, Silero VAD, Whisper.cpp transcription, and post-call Ollama insights run locally on your machine with keep_alive=0 memory release.
                </p>
              </div>
            </button>

            <div className="mt-5 flex items-center justify-end gap-2 pt-2">
              <button
                type="button"
                onClick={onClose}
                className="rounded-lg border border-stone-300 px-3.5 py-2 text-xs font-medium text-stone-700 hover:bg-stone-100 dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-zinc-800"
              >
                Skip for Now
              </button>
              <button
                type="button"
                onClick={() => setStep(2)}
                className="rounded-lg bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500"
              >
                Continue
              </button>
            </div>
          </div>
        ) : (
          <div className="mt-5 space-y-4">
            <p className="text-xs font-medium tracking-wide text-stone-500 uppercase dark:text-zinc-400">
              Step 2: {selectedMode === "cloud" ? "Optional API Keys (OS Keychain)" : "Optional Local Model Paths"}
            </p>

            {selectedMode === "cloud" ? (
              <div className="space-y-3">
                <div>
                  <label
                    htmlFor="onboarding-openrouter-key"
                    className="flex items-center gap-1.5 text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    <KeyRound className="h-3.5 w-3.5 text-indigo-400" aria-hidden="true" />
                    OpenRouter API Key
                  </label>
                  <input
                    id="onboarding-openrouter-key"
                    type="password"
                    value={openRouterKey}
                    onChange={(e) => setOpenRouterKey(e.target.value)}
                    placeholder="sk-or-v1-... (stored only in OS Keychain)"
                    className="mt-1 w-full rounded-lg border border-stone-200 bg-stone-50 px-3 py-2 text-xs text-stone-900 focus:border-indigo-500 focus:outline-none dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  />
                </div>
                <div>
                  <label
                    htmlFor="onboarding-groq-key"
                    className="flex items-center gap-1.5 text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    <KeyRound className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
                    Groq API Key
                  </label>
                  <input
                    id="onboarding-groq-key"
                    type="password"
                    value={groqKey}
                    onChange={(e) => setGroqKey(e.target.value)}
                    placeholder="gsk_... (stored only in OS Keychain)"
                    className="mt-1 w-full rounded-lg border border-stone-200 bg-stone-50 px-3 py-2 text-xs text-stone-900 focus:border-indigo-500 focus:outline-none dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  />
                </div>
              </div>
            ) : (
              <div className="grid gap-3 sm:grid-cols-2">
                <div>
                  <label
                    htmlFor="onboarding-ollama-url"
                    className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    Ollama Base URL
                  </label>
                  <input
                    id="onboarding-ollama-url"
                    type="url"
                    value={ollamaUrl}
                    onChange={(e) => setOllamaUrl(e.target.value)}
                    className="mt-1 w-full rounded-lg border border-stone-200 bg-stone-50 px-3 py-2 text-xs text-stone-900 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  />
                </div>
                <div>
                  <label
                    htmlFor="onboarding-ollama-model"
                    className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    Ollama Model
                  </label>
                  <input
                    id="onboarding-ollama-model"
                    type="text"
                    value={ollamaModel}
                    onChange={(e) => setOllamaModel(e.target.value)}
                    className="mt-1 w-full rounded-lg border border-stone-200 bg-stone-50 px-3 py-2 text-xs text-stone-900 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  />
                </div>
                <div>
                  <label
                    htmlFor="onboarding-whisper-model"
                    className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    Whisper Model Path (Optional)
                  </label>
                  <input
                    id="onboarding-whisper-model"
                    type="text"
                    value={whisperModelPath}
                    onChange={(e) => setWhisperModelPath(e.target.value)}
                    placeholder="~/models/ggml-large-v3-turbo-q5_0.bin"
                    className="mt-1 w-full rounded-lg border border-stone-200 bg-stone-50 px-3 py-2 text-xs text-stone-900 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  />
                </div>
                <div>
                  <label
                    htmlFor="onboarding-vad-model"
                    className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    Silero VAD Path (Optional)
                  </label>
                  <input
                    id="onboarding-vad-model"
                    type="text"
                    value={vadModelPath}
                    onChange={(e) => setVadModelPath(e.target.value)}
                    placeholder="~/models/silero_vad.onnx"
                    className="mt-1 w-full rounded-lg border border-stone-200 bg-stone-50 px-3 py-2 text-xs text-stone-900 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  />
                </div>
              </div>
            )}

            {errorMsg && (
              <p className="rounded-lg bg-red-500/10 px-3 py-2 text-xs text-red-400">
                {errorMsg}
              </p>
            )}

            <div className="flex items-center justify-between pt-2">
              <button
                type="button"
                onClick={() => setStep(1)}
                className="rounded-lg border border-stone-300 px-3.5 py-2 text-xs font-medium text-stone-700 hover:bg-stone-100 dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-zinc-800"
              >
                Back
              </button>
              <button
                type="button"
                disabled={isSaving}
                onClick={() => void handleComplete()}
                className="rounded-lg bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-50"
              >
                {isSaving ? "Saving..." : "Complete Setup"}
              </button>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
