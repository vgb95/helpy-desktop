import { useState } from "react";
import {
  CheckCircle2,
  Cloud,
  KeyRound,
  Play,
  ShieldCheck,
  Sparkles,
  X,
} from "lucide-react";
import type { AppSettings, ModelPreset } from "../types";

interface OnboardingModalProps {
  isOpen: boolean;
  settings: AppSettings;
  presets: ModelPreset[];
  onClose: () => void;
  onSaveSettings: (next: AppSettings) => Promise<void>;
  onSaveSecret: (key: string, value: string) => Promise<void>;
  onRunDemoCall?: () => Promise<void>;
}

type SetupChoice = "sandbox" | "cloud" | "local";

export function OnboardingModal({
  isOpen,
  settings,
  presets,
  onClose,
  onSaveSettings,
  onSaveSecret,
  onRunDemoCall,
}: OnboardingModalProps) {
  const [step, setStep] = useState<1 | 2>(1);
  const [selectedChoice, setSelectedChoice] = useState<SetupChoice>(
    settings.execution_mode === "cloud" ? "cloud" : "sandbox"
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

  const persistChoiceSettings = async (choice: SetupChoice) => {
    if (choice === "cloud") {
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
    } else if (choice === "local") {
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
    } else {
      await onSaveSettings({
        ...settings,
        execution_mode: "local",
        onboarding_completed: true,
      });
    }
  };

  const handleComplete = async (triggerDemo = false) => {
    setErrorMsg(null);
    setIsSaving(true);
    try {
      await persistChoiceSettings(selectedChoice);
      setOpenRouterKey("");
      setGroqKey("");
      onClose();
      if ((selectedChoice === "sandbox" || triggerDemo) && onRunDemoCall) {
        await onRunDemoCall();
      }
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
      className="helpy-workspace-glow fixed inset-0 z-50 flex items-center justify-center overflow-y-auto bg-stone-100/95 p-4 backdrop-blur-md sm:p-8 dark:bg-zinc-950/95"
    >
      <div className="w-full max-w-3xl rounded-3xl border border-stone-200 bg-white p-6 text-stone-900 shadow-2xl sm:p-8 dark:border-zinc-800 dark:bg-zinc-900/95 dark:text-zinc-100">
        {/* Top Studio Header & Step Indicator */}
        <div className="flex flex-wrap items-start justify-between gap-4 border-b border-stone-200 pb-5 dark:border-zinc-800">
          <div className="flex items-center gap-3.5">
            <div className="flex h-11 w-11 items-center justify-center rounded-2xl bg-gradient-to-br from-indigo-500 to-indigo-700 text-white shadow-md shadow-indigo-500/20">
              <Sparkles className="h-5 w-5" aria-hidden="true" />
            </div>
            <div>
              <div className="flex items-center gap-2">
                <h2 className="text-lg font-bold tracking-tight">
                  Helpy v0.3 Setup Studio
                </h2>
                <span className="rounded-full bg-indigo-500/15 px-2.5 py-0.5 text-[11px] font-semibold text-indigo-600 dark:text-indigo-300">
                  Step {step} of 2
                </span>
              </div>
              <p className="mt-0.5 text-xs text-stone-500 dark:text-zinc-400">
                Choose your AI workflow or explore immediately with the zero-key 2-minute meeting simulator
              </p>
            </div>
          </div>

          <div className="flex items-center gap-3">
            <div className="hidden items-center gap-1.5 sm:flex" aria-hidden="true">
              <span
                className={`h-2 w-8 rounded-full transition ${
                  step >= 1 ? "bg-indigo-600" : "bg-stone-200 dark:bg-zinc-800"
                }`}
              />
              <span
                className={`h-2 w-8 rounded-full transition ${
                  step === 2 ? "bg-indigo-600" : "bg-stone-200 dark:bg-zinc-800"
                }`}
              />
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
        </div>

        {step === 1 ? (
          <div className="mt-6 space-y-3.5">
            <p className="text-xs font-semibold tracking-wide text-stone-500 uppercase dark:text-zinc-400">
              Step 1: Choose Workspace Mode
            </p>

            <button
              type="button"
              onClick={() => setSelectedChoice("sandbox")}
              className={`flex w-full items-start gap-4 rounded-2xl border p-4 text-left transition ${
                selectedChoice === "sandbox"
                  ? "border-emerald-500 bg-emerald-500/10 ring-1 ring-emerald-500"
                  : "border-stone-200 bg-stone-50 hover:border-stone-300 dark:border-zinc-800 dark:bg-zinc-950/60 dark:hover:border-zinc-700"
              }`}
            >
              <div className="mt-0.5 flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-emerald-500/15 text-emerald-500">
                <Play className="h-4.5 w-4.5" aria-hidden="true" />
              </div>
              <div className="flex-1">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="text-sm font-semibold">
                    Interactive Demo Sandbox (No Keys Needed)
                  </span>
                  <span className="rounded-full bg-emerald-500/15 px-2.5 py-0.5 text-[11px] font-semibold text-emerald-600 dark:text-emerald-300">
                    Recommended · Instant Start
                  </span>
                </div>
                <p className="mt-1 text-xs leading-relaxed text-stone-600 dark:text-zinc-400">
                  Launch a realistic 2-minute dual-speaker enterprise discovery call right away,
                  auto-seed a Local Demo Markdown Vault, and explore Insights, Analytics, and Team Admin.
                </p>
              </div>
            </button>

            <button
              type="button"
              onClick={() => setSelectedChoice("cloud")}
              className={`flex w-full items-start gap-4 rounded-2xl border p-4 text-left transition ${
                selectedChoice === "cloud"
                  ? "border-indigo-500 bg-indigo-500/10 ring-1 ring-indigo-500"
                  : "border-stone-200 bg-stone-50 hover:border-stone-300 dark:border-zinc-800 dark:bg-zinc-950/60 dark:hover:border-zinc-700"
              }`}
            >
              <div className="mt-0.5 flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-indigo-500/15 text-indigo-500">
                <Cloud className="h-4.5 w-4.5" aria-hidden="true" />
              </div>
              <div className="flex-1">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="text-sm font-semibold">
                    Cloud Fast Start (OpenRouter Free + Groq Whisper)
                  </span>
                  <span className="rounded-full bg-indigo-500/15 px-2.5 py-0.5 text-[11px] font-semibold text-indigo-600 dark:text-indigo-300">
                    Zero Local RAM
                  </span>
                </div>
                <p className="mt-1 text-xs leading-relaxed text-stone-600 dark:text-zinc-400">
                  Instant cloud transcription and structured insights using OpenRouter&apos;s free router and Groq Whisper Turbo. Keys stay isolated in your OS Keychain.
                </p>
              </div>
            </button>

            <button
              type="button"
              onClick={() => setSelectedChoice("local")}
              className={`flex w-full items-start gap-4 rounded-2xl border p-4 text-left transition ${
                selectedChoice === "local"
                  ? "border-emerald-500 bg-emerald-500/10 ring-1 ring-emerald-500"
                  : "border-stone-200 bg-stone-50 hover:border-stone-300 dark:border-zinc-800 dark:bg-zinc-950/60 dark:hover:border-zinc-700"
              }`}
            >
              <div className="mt-0.5 flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-teal-500/15 text-teal-500">
                <ShieldCheck className="h-4.5 w-4.5" aria-hidden="true" />
              </div>
              <div className="flex-1">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="text-sm font-semibold">
                    100% Private Local (Ollama + Whisper)
                  </span>
                  <span className="rounded-full bg-teal-500/15 px-2.5 py-0.5 text-[11px] font-semibold text-teal-600 dark:text-teal-300">
                    Offline First
                  </span>
                </div>
                <p className="mt-1 text-xs leading-relaxed text-stone-600 dark:text-zinc-400">
                  All audio capture, Silero VAD, Whisper.cpp transcription, and post-call Ollama insights run locally on your machine with keep_alive=0 memory release.
                </p>
              </div>
            </button>

            <div className="mt-6 flex items-center justify-end gap-2.5 pt-2">
              <button
                type="button"
                onClick={onClose}
                className="rounded-xl border border-stone-300 px-4 py-2 text-xs font-medium text-stone-700 hover:bg-stone-100 dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-zinc-800"
              >
                Skip for Now
              </button>
              <button
                type="button"
                onClick={() => setStep(2)}
                className="rounded-xl bg-indigo-600 px-5 py-2 text-xs font-semibold text-white shadow-sm hover:bg-indigo-500"
              >
                Continue
              </button>
            </div>
          </div>
        ) : (
          <div className="mt-6 space-y-5">
            <p className="text-xs font-semibold tracking-wide text-stone-500 uppercase dark:text-zinc-400">
              Step 2:{" "}
              {selectedChoice === "sandbox"
                ? "Zero-Key Interactive Demo Ready"
                : selectedChoice === "cloud"
                  ? "Optional API Keys (OS Keychain)"
                  : "Optional Local Model Paths"}
            </p>

            {selectedChoice === "sandbox" ? (
              <div className="rounded-2xl border border-emerald-500/30 bg-emerald-500/10 p-5">
                <div className="flex items-start gap-3">
                  <CheckCircle2
                    className="mt-0.5 h-5 w-5 shrink-0 text-emerald-500"
                    aria-hidden="true"
                  />
                  <div className="space-y-2 text-xs leading-relaxed text-stone-700 dark:text-zinc-300">
                    <p className="text-sm font-semibold text-stone-900 dark:text-zinc-100">
                      Zero API keys or local Ollama setup required
                    </p>
                    <p>
                      Helpy will generate a complete 2-minute dual-speaker enterprise meeting,
                      populate Executive Summary, Decisions, Action Items, and auto-seed a Local Demo
                      Markdown Vault connector for instant dry-run or export testing.
                    </p>
                    <p className="text-stone-500 dark:text-zinc-400">
                      You can configure OpenRouter Free, Groq Whisper, or local Ollama anytime in
                      History &amp; Settings.
                    </p>
                  </div>
                </div>
              </div>
            ) : selectedChoice === "cloud" ? (
              <div className="space-y-3.5">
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
                    className="mt-1 w-full rounded-xl border border-stone-200 bg-stone-50 px-3 py-2 text-xs text-stone-900 focus:border-indigo-500 focus:outline-none dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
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
                    className="mt-1 w-full rounded-xl border border-stone-200 bg-stone-50 px-3 py-2 text-xs text-stone-900 focus:border-indigo-500 focus:outline-none dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  />
                </div>
              </div>
            ) : (
              <div className="grid gap-3.5 sm:grid-cols-2">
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
                    className="mt-1 w-full rounded-xl border border-stone-200 bg-stone-50 px-3 py-2 text-xs text-stone-900 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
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
                    className="mt-1 w-full rounded-xl border border-stone-200 bg-stone-50 px-3 py-2 text-xs text-stone-900 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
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
                    className="mt-1 w-full rounded-xl border border-stone-200 bg-stone-50 px-3 py-2 text-xs text-stone-900 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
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
                    className="mt-1 w-full rounded-xl border border-stone-200 bg-stone-50 px-3 py-2 text-xs text-stone-900 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  />
                </div>
              </div>
            )}

            {errorMsg && (
              <p className="rounded-xl bg-red-500/10 px-3 py-2 text-xs text-red-400">
                {errorMsg}
              </p>
            )}

            <div className="flex flex-wrap items-center justify-between gap-2 pt-2">
              <button
                type="button"
                onClick={() => setStep(1)}
                className="rounded-xl border border-stone-300 px-4 py-2 text-xs font-medium text-stone-700 hover:bg-stone-100 dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-zinc-800"
              >
                Back
              </button>

              <div className="flex flex-wrap items-center gap-2">
                {selectedChoice !== "sandbox" && onRunDemoCall && (
                  <button
                    type="button"
                    disabled={isSaving}
                    onClick={() => void handleComplete(true)}
                    className="rounded-xl border border-emerald-500/40 bg-emerald-500/10 px-3.5 py-2 text-xs font-semibold text-emerald-700 hover:bg-emerald-500/20 disabled:opacity-50 dark:text-emerald-300"
                  >
                    Run 2-Min Demo First
                  </button>
                )}

                {selectedChoice === "sandbox" ? (
                  <button
                    type="button"
                    disabled={isSaving}
                    onClick={() => void handleComplete(true)}
                    className="inline-flex items-center gap-1.5 rounded-xl bg-emerald-600 px-5 py-2 text-xs font-semibold text-white shadow-sm hover:bg-emerald-500 disabled:opacity-50"
                  >
                    <Play className="h-3.5 w-3.5" aria-hidden="true" />
                    {isSaving ? "Launching..." : "Complete & Run 2-Min Demo Call"}
                  </button>
                ) : (
                  <button
                    type="button"
                    disabled={isSaving}
                    onClick={() => void handleComplete(false)}
                    className="rounded-xl bg-indigo-600 px-5 py-2 text-xs font-semibold text-white shadow-sm hover:bg-indigo-500 disabled:opacity-50"
                  >
                    {isSaving ? "Saving..." : "Complete Setup"}
                  </button>
                )}
              </div>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
