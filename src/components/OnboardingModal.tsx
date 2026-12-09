import { useEffect, useState } from "react";
import {
  CheckCircle2,
  Cloud,
  Cpu,
  KeyRound,
  Mic,
  Play,
  ShieldCheck,
  X,
} from "lucide-react";
import { useI18n } from "../i18n";
import type {
  AppSettings,
  AudioDiagnosticReport,
  LocalRuntimeStatus,
  ModelPreset,
  RuntimeProgressEvent,
} from "../types";
import { HelpyMascot } from "./HelpyMascot";
import { OnboardingStepper } from "./OnboardingStepper";

interface OnboardingModalProps {
  isOpen: boolean;
  settings: AppSettings;
  presets: ModelPreset[];
  runtimeStatus: LocalRuntimeStatus | null;
  runtimeProgress?: RuntimeProgressEvent | null;
  onClose: () => void;
  onSaveSettings: (next: AppSettings) => Promise<void>;
  onSaveSecret: (key: string, value: string) => Promise<void>;
  onProvisionLocalRuntime: (packId?: string | null) => Promise<LocalRuntimeStatus>;
  onTestAudio?: () => Promise<AudioDiagnosticReport>;
  onRunDemoCall?: () => Promise<void>;
}

type SetupChoice = "bundled" | "sandbox" | "cloud" | "local";

export function OnboardingModal({
  isOpen,
  settings,
  presets,
  runtimeStatus,
  runtimeProgress,
  onClose,
  onSaveSettings,
  onSaveSecret,
  onProvisionLocalRuntime,
  onTestAudio,
  onRunDemoCall,
}: OnboardingModalProps) {
  const { language, setLanguage, t } = useI18n();
  const [step, setStep] = useState<1 | 2>(1);
  const [selectedChoice, setSelectedChoice] = useState<SetupChoice>(
    settings.execution_mode === "cloud" ? "cloud" : "bundled"
  );
  const [selectedPackId, setSelectedPackId] = useState<string>(
    settings.local_runtime_pack || "auto"
  );
  const [provisioning, setProvisioning] = useState(false);
  const [provisionPercent, setProvisionPercent] = useState(0);
  const [provisionStatus, setProvisionStatus] = useState<LocalRuntimeStatus | null>(
    runtimeStatus
  );
  const [audioCheckBusy, setAudioCheckBusy] = useState(false);
  const [audioCheckResult, setAudioCheckResult] = useState<AudioDiagnosticReport | null>(
    null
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

  useEffect(() => {
    setProvisionStatus(runtimeStatus);
  }, [runtimeStatus]);

  useEffect(() => {
    setSelectedPackId(settings.local_runtime_pack || "auto");
  }, [settings.local_runtime_pack]);

  if (!isOpen) {
    return null;
  }

  const openRouterPreset = presets.find((p) => p.id === "openrouter-free");
  const groqPreset = presets.find((p) => p.id === "groq-whisper-turbo");
  const ollamaPreset = presets.find((p) => p.id === "ollama-qwen25-7b");

  const activeRuntime = provisionStatus ?? runtimeStatus;
  const hwCores = activeRuntime?.hardware.cpu_cores ?? 8;
  const hwRamGb = activeRuntime?.hardware.total_ram_gb ?? 16;
  const guardThreads = activeRuntime?.policy.recommended_threads ?? 4;
  const packName = activeRuntime?.selected_pack.name ?? "Helpy Pro Local";

  const handlePrepareBundle = async () => {
    setErrorMsg(null);
    setProvisioning(true);
    setProvisionPercent(25);
    try {
      const timer = setTimeout(() => setProvisionPercent((p) => (p < 75 ? 75 : p)), 180);
      const updated = await onProvisionLocalRuntime(selectedPackId);
      clearTimeout(timer);
      setProvisionPercent(100);
      setProvisionStatus(updated);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setProvisioning(false);
    }
  };

  const handleTestAudio = async () => {
    if (!onTestAudio) {
      return;
    }
    setAudioCheckBusy(true);
    try {
      const report = await onTestAudio();
      setAudioCheckResult(report);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setAudioCheckBusy(false);
    }
  };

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
    } else if (choice === "bundled") {
      await onSaveSettings({
        ...settings,
        execution_mode: "local",
        llm_backend: "llama_server",
        llm_base_url: activeRuntime?.llm_endpoint || "http://127.0.0.1:11435/v1",
        stt_backend: settings.stt_backend === "mock" ? "mock" : "bundled_local",
        local_runtime_pack: selectedPackId || "auto",
        low_impact_mode: true,
        byok_secret_key: null,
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

  const step2Heading =
    selectedChoice === "bundled"
      ? t("onboarding.step2Bundled")
      : selectedChoice === "sandbox"
        ? t("onboarding.step2Sandbox")
        : selectedChoice === "cloud"
          ? t("onboarding.step2Cloud")
          : t("onboarding.step2Local");

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={t("onboarding.dialogLabel")}
      className="helpy-workspace-glow fixed inset-0 z-50 flex items-center justify-center overflow-y-auto bg-[#FAF9F6]/95 p-4 backdrop-blur-md sm:p-8 dark:bg-zinc-950/95"
    >
      <div className="helpy-animate-fade-up w-full max-w-3xl rounded-3xl border border-[#E8E6E1] bg-white p-6 text-[#181613] shadow-2xl sm:p-8 dark:border-zinc-800 dark:bg-zinc-900/95 dark:text-zinc-100">
        <div className="mb-4">
          <OnboardingStepper currentStage={2} />
        </div>

        {/* Top Studio Header & Step Indicator */}
        <div className="flex flex-wrap items-start justify-between gap-4 border-b border-stone-200 pb-5 dark:border-zinc-800">
          <div className="flex items-center gap-3.5">
            <HelpyMascot
              mood={provisioning ? "thinking" : step === 2 ? "happy" : "waving"}
              size="md"
              showGlow
            />
            <div>
              <div className="flex flex-wrap items-center gap-2">
                <h2 className="text-lg font-bold tracking-tight">
                  {t("onboarding.title")}
                </h2>
                <span className="rounded-full bg-[#0A66FF]/15 px-2.5 py-0.5 text-[11px] font-semibold text-[#0A66FF] dark:text-sky-300">
                  {t("onboarding.stepOf", { step })}
                </span>
              </div>
              <p className="mt-0.5 text-xs text-stone-500 dark:text-zinc-400">
                {t("onboarding.subtitle")}
              </p>
            </div>
          </div>

          <div className="flex items-center gap-2.5">
            <div className="inline-flex items-center gap-1 rounded-full border border-stone-200 bg-stone-50 p-0.5 dark:border-zinc-700 dark:bg-zinc-950">
              {(["en", "es"] as const).map((lang) => (
                <button
                  key={lang}
                  type="button"
                  aria-pressed={language === lang}
                  onClick={() => setLanguage(lang)}
                  className={`rounded-full px-2 py-0.5 text-[10px] font-semibold uppercase transition ${
                    language === lang
                      ? "bg-indigo-600 text-white"
                      : "text-stone-600 hover:text-stone-900 dark:text-zinc-400 dark:hover:text-zinc-100"
                  }`}
                >
                  {lang.toUpperCase()}
                </button>
              ))}
            </div>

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
              aria-label={t("onboarding.closeLabel")}
              onClick={onClose}
              className="rounded-lg p-1.5 text-stone-500 hover:bg-stone-100 dark:text-zinc-400 dark:hover:bg-zinc-800"
            >
              <X className="h-4 w-4" aria-hidden="true" />
            </button>
          </div>
        </div>

        <div className="mt-4 rounded-2xl border border-[#0A66FF]/20 bg-[#0A66FF]/8 px-4 py-2.5 text-xs text-stone-700 dark:text-zinc-300">
          {t("onboarding.welcomeGreeting")}
        </div>

        {step === 1 ? (
          <div key="step-1" className="helpy-animate-fade-up mt-5 space-y-3">
            <p className="text-xs font-semibold tracking-wide text-stone-500 uppercase dark:text-zinc-400">
              {t("onboarding.step1Heading")}
            </p>

            {/* Option 1 (Default for local): Bundled Private Local Engine (EU / ZDR) */}
            <button
              type="button"
              onClick={() => setSelectedChoice("bundled")}
              className={`flex w-full items-start gap-4 rounded-2xl border p-4 text-left transition ${
                selectedChoice === "bundled"
                  ? "border-teal-500 bg-teal-500/10 ring-1 ring-teal-500"
                  : "border-stone-200 bg-stone-50 hover:border-stone-300 dark:border-zinc-800 dark:bg-zinc-950/60 dark:hover:border-zinc-700"
              }`}
            >
              <div className="mt-0.5 flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-teal-500/15 text-teal-500">
                <Cpu className="h-4.5 w-4.5" aria-hidden="true" />
              </div>
              <div className="flex-1">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="text-sm font-semibold">
                    {t("onboarding.bundledTitle")}
                  </span>
                  <span className="rounded-full bg-teal-500/15 px-2.5 py-0.5 text-[11px] font-semibold text-teal-700 dark:text-teal-300">
                    {t("onboarding.bundledBadge")}
                  </span>
                </div>
                <p className="mt-1 text-xs leading-relaxed text-stone-600 dark:text-zinc-400">
                  {t("onboarding.bundledDesc", {
                    cores: hwCores,
                    ram: hwRamGb,
                    threads: guardThreads,
                  })}
                </p>
                <p className="mt-1 font-mono text-[11px] text-teal-700 dark:text-teal-300">
                  {t("onboarding.bundledMeta", { pack: packName })}
                </p>
              </div>
            </button>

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
                    {t("onboarding.sandboxTitle")}
                  </span>
                  <span className="rounded-full bg-emerald-500/15 px-2.5 py-0.5 text-[11px] font-semibold text-emerald-600 dark:text-emerald-300">
                    {t("onboarding.sandboxBadge")}
                  </span>
                </div>
                <p className="mt-1 text-xs leading-relaxed text-stone-600 dark:text-zinc-400">
                  {t("onboarding.sandboxDesc")}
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
                    {t("onboarding.cloudTitle")}
                  </span>
                  <span className="rounded-full bg-indigo-500/15 px-2.5 py-0.5 text-[11px] font-semibold text-indigo-600 dark:text-indigo-300">
                    {t("onboarding.cloudBadge")}
                  </span>
                </div>
                <p className="mt-1 text-xs leading-relaxed text-stone-600 dark:text-zinc-400">
                  {t("onboarding.cloudDesc")}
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
              <div className="mt-0.5 flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-stone-500/15 text-stone-500 dark:text-zinc-300">
                <ShieldCheck className="h-4.5 w-4.5" aria-hidden="true" />
              </div>
              <div className="flex-1">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="text-sm font-semibold">
                    {t("onboarding.localTitle")}
                  </span>
                  <span className="rounded-full bg-stone-500/15 px-2.5 py-0.5 text-[11px] font-semibold text-stone-600 dark:text-zinc-300">
                    {t("onboarding.localBadge")}
                  </span>
                </div>
                <p className="mt-1 text-xs leading-relaxed text-stone-600 dark:text-zinc-400">
                  {t("onboarding.localDesc")}
                </p>
              </div>
            </button>

            <div className="mt-6 flex items-center justify-end gap-2.5 pt-2">
              <button
                type="button"
                onClick={onClose}
                className="rounded-xl border border-stone-300 px-4 py-2 text-xs font-medium text-stone-700 hover:bg-stone-100 dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-zinc-800"
              >
                {t("onboarding.skipForNow")}
              </button>
              <button
                type="button"
                onClick={() => setStep(2)}
                className="rounded-xl bg-indigo-600 px-5 py-2 text-xs font-semibold text-white shadow-sm hover:bg-indigo-500"
              >
                {t("onboarding.continue")}
              </button>
            </div>
          </div>
        ) : (
          <div key="step-2" className="helpy-animate-fade-up mt-5 space-y-5">
            <p className="text-xs font-semibold tracking-wide text-stone-500 uppercase dark:text-zinc-400">
              {step2Heading}
            </p>

            {selectedChoice === "bundled" ? (
              <div className="space-y-4 rounded-2xl border border-teal-500/30 bg-teal-500/8 p-5">
                <div className="flex flex-wrap items-start justify-between gap-3">
                  <div>
                    <h3 className="text-sm font-semibold text-stone-900 dark:text-zinc-100">
                      {t("onboarding.bundledStep2Title", { pack: packName })}
                    </h3>
                    <p className="mt-1 font-mono text-[11px] text-stone-600 dark:text-zinc-300">
                      {t("onboarding.bundledStep2Meta", {
                        cores: hwCores,
                        ram: hwRamGb,
                        threads: guardThreads,
                      })}
                    </p>
                  </div>
                  {activeRuntime?.bundle_ready && (
                    <span
                      data-testid="onboarding-bundle-ready"
                      className="rounded-full bg-emerald-500/15 px-2.5 py-1 text-[11px] font-semibold text-emerald-700 dark:text-emerald-300"
                    >
                      {t("onboarding.bundleReadyBadge", {
                        mode: activeRuntime.runtime_mode,
                      })}
                    </span>
                  )}
                </div>

                <div>
                  <label
                    htmlFor="onboarding-pack-select"
                    className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    {t("onboarding.packSelectorLabel")}
                  </label>
                  <select
                    id="onboarding-pack-select"
                    value={selectedPackId}
                    onChange={(e) => setSelectedPackId(e.target.value)}
                    className="mt-1 w-full rounded-xl border border-stone-200 bg-white px-3 py-2 text-xs text-stone-900 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  >
                    <option value="auto">{t("history.packAuto")}</option>
                    {(activeRuntime?.available_packs ?? []).map((pack) => (
                      <option key={pack.id} value={pack.id}>
                        {pack.name} ({pack.stt_component} + {pack.llm_component})
                      </option>
                    ))}
                  </select>
                </div>

                <div className="flex flex-wrap items-center justify-between gap-3">
                  <div className="flex flex-wrap items-center gap-2">
                    <button
                      type="button"
                      disabled={provisioning}
                      onClick={() => void handlePrepareBundle()}
                      className="inline-flex items-center gap-1.5 rounded-xl bg-teal-600 px-4 py-2 text-xs font-semibold text-white shadow-xs hover:bg-teal-500 disabled:opacity-50"
                    >
                      <Cpu className="h-3.5 w-3.5" aria-hidden="true" />
                      {provisioning
                        ? t("onboarding.preparingLocalBundle")
                        : t("onboarding.prepareLocalBundle")}
                    </button>
                    {onTestAudio && (
                      <button
                        type="button"
                        disabled={audioCheckBusy}
                        onClick={() => void handleTestAudio()}
                        className="inline-flex items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-3.5 py-2 text-xs font-semibold text-stone-800 hover:bg-stone-50 disabled:opacity-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-200 dark:hover:bg-zinc-800"
                      >
                        <Mic className="h-3.5 w-3.5 text-[#0A66FF]" aria-hidden="true" />
                        {audioCheckBusy
                          ? t("onboarding.testingMicAudio")
                          : t("onboarding.testMicAudio")}
                      </button>
                    )}
                  </div>
                  {activeRuntime?.status_message && (
                    <p className="text-[11px] text-stone-600 dark:text-zinc-300">
                      {activeRuntime.status_message}
                    </p>
                  )}
                </div>

                {(provisioning || provisionPercent > 0) && (
                  <div className="space-y-1.5">
                    <div className="flex items-center justify-between text-[11px] font-medium text-stone-600 dark:text-zinc-300">
                      <span>
                        {runtimeProgress?.detail ??
                          (activeRuntime?.bundle_ready
                            ? activeRuntime.status_message
                            : t("onboarding.preparingLocalBundle"))}
                      </span>
                      <span className="font-mono">
                        {activeRuntime?.bundle_ready
                          ? "100%"
                          : `${runtimeProgress?.percent ?? provisionPercent}%`}
                      </span>
                    </div>
                    <div className="h-2 w-full overflow-hidden rounded-full bg-stone-200 dark:bg-zinc-800">
                      <div
                        className="h-full bg-gradient-to-r from-[#0A66FF] to-teal-500 transition-all duration-300"
                        style={{
                          width: `${
                            activeRuntime?.bundle_ready
                              ? 100
                              : Math.max(provisionPercent, runtimeProgress?.percent ?? 0)
                          }%`,
                        }}
                      />
                    </div>
                  </div>
                )}

                <div
                  data-testid="onboarding-llm-readiness"
                  className="grid gap-2 sm:grid-cols-4"
                >
                  <div className="rounded-xl border border-stone-200/80 bg-white/80 px-3 py-2 text-[11px] dark:border-zinc-800 dark:bg-zinc-950/70">
                    <p className="text-[10px] text-stone-500 uppercase dark:text-zinc-400">
                      {t("onboarding.chipSttLabel")}
                    </p>
                    <p className="mt-0.5 font-semibold text-stone-900 dark:text-zinc-100">
                      {activeRuntime?.stt_model_ready
                        ? t("onboarding.statusWhisperMetal")
                        : activeRuntime?.stt_engine_ready
                          ? t("onboarding.statusAppleSpeech")
                          : t("onboarding.statusAutoInstall")}
                    </p>
                  </div>
                  <div className="rounded-xl border border-stone-200/80 bg-white/80 px-3 py-2 text-[11px] dark:border-zinc-800 dark:bg-zinc-950/70">
                    <p className="text-[10px] text-stone-500 uppercase dark:text-zinc-400">
                      {t("onboarding.chipEngineLabel")}
                    </p>
                    <p className="mt-0.5 font-semibold text-stone-900 dark:text-zinc-100">
                      {activeRuntime?.llm_engine_ready
                        ? t("onboarding.statusReady")
                        : t("onboarding.statusAutoInstall")}
                    </p>
                  </div>
                  <div className="rounded-xl border border-stone-200/80 bg-white/80 px-3 py-2 text-[11px] dark:border-zinc-800 dark:bg-zinc-950/70">
                    <p className="text-[10px] text-stone-500 uppercase dark:text-zinc-400">
                      {t("onboarding.chipModelLabel")}
                    </p>
                    <p className="mt-0.5 truncate font-semibold text-stone-900 dark:text-zinc-100">
                      {activeRuntime?.llm_model_ready
                        ? activeRuntime.selected_pack.llm_component
                        : `~${activeRuntime?.llm_model_size_mb ?? 1930} MB GGUF`}
                    </p>
                  </div>
                  <div className="rounded-xl border border-stone-200/80 bg-white/80 px-3 py-2 text-[11px] dark:border-zinc-800 dark:bg-zinc-950/70">
                    <p className="text-[10px] text-stone-500 uppercase dark:text-zinc-400">
                      {t("onboarding.chipServerLabel")}
                    </p>
                    <p className="mt-0.5 font-semibold text-stone-900 dark:text-zinc-100">
                      {activeRuntime?.llm_server_running
                        ? t("onboarding.statusLive")
                        : t("onboarding.statusLazyStart")}
                    </p>
                  </div>
                </div>

                {audioCheckResult && (
                  <p className="rounded-xl border border-emerald-500/30 bg-emerald-500/10 px-3 py-2 text-[11px] text-emerald-700 dark:text-emerald-300">
                    {audioCheckResult.mic_device_name
                      ? t("onboarding.micAudioReady", {
                          device: audioCheckResult.mic_device_name,
                        })
                      : audioCheckResult.message}
                  </p>
                )}
              </div>
            ) : selectedChoice === "sandbox" ? (
              <div className="rounded-2xl border border-emerald-500/30 bg-emerald-500/10 p-5">
                <div className="flex items-start gap-3">
                  <CheckCircle2
                    className="mt-0.5 h-5 w-5 shrink-0 text-emerald-500"
                    aria-hidden="true"
                  />
                  <div className="space-y-2 text-xs leading-relaxed text-stone-700 dark:text-zinc-300">
                    <p className="text-sm font-semibold text-stone-900 dark:text-zinc-100">
                      {t("onboarding.sandboxReadyTitle")}
                    </p>
                    <p>{t("onboarding.sandboxReadyBody1")}</p>
                    <p className="text-stone-500 dark:text-zinc-400">
                      {t("onboarding.sandboxReadyBody2")}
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
                    {t("onboarding.openRouterKey")}
                  </label>
                  <input
                    id="onboarding-openrouter-key"
                    type="password"
                    value={openRouterKey}
                    onChange={(e) => setOpenRouterKey(e.target.value)}
                    placeholder={t("onboarding.openRouterPlaceholder")}
                    className="mt-1 w-full rounded-xl border border-stone-200 bg-stone-50 px-3 py-2 text-xs text-stone-900 focus:border-indigo-500 focus:outline-none dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  />
                </div>
                <div>
                  <label
                    htmlFor="onboarding-groq-key"
                    className="flex items-center gap-1.5 text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    <KeyRound className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
                    {t("onboarding.groqKey")}
                  </label>
                  <input
                    id="onboarding-groq-key"
                    type="password"
                    value={groqKey}
                    onChange={(e) => setGroqKey(e.target.value)}
                    placeholder={t("onboarding.groqPlaceholder")}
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
                    {t("onboarding.ollamaUrl")}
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
                    {t("onboarding.ollamaModel")}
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
                    {t("onboarding.whisperModelPath")}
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
                    {t("onboarding.vadModelPath")}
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
                {t("onboarding.back")}
              </button>

              <div className="flex flex-wrap items-center gap-2">
                {selectedChoice !== "sandbox" && onRunDemoCall && (
                  <button
                    type="button"
                    disabled={isSaving}
                    onClick={() => void handleComplete(true)}
                    className="rounded-xl border border-emerald-500/40 bg-emerald-500/10 px-3.5 py-2 text-xs font-semibold text-emerald-700 hover:bg-emerald-500/20 disabled:opacity-50 dark:text-emerald-300"
                  >
                    {t("onboarding.runDemoFirst")}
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
                    {isSaving
                      ? t("onboarding.launching")
                      : t("onboarding.completeAndRunDemo")}
                  </button>
                ) : (
                  <button
                    type="button"
                    disabled={isSaving}
                    onClick={() => void handleComplete(false)}
                    className="rounded-xl bg-indigo-600 px-5 py-2 text-xs font-semibold text-white shadow-sm hover:bg-indigo-500 disabled:opacity-50"
                  >
                    {isSaving
                      ? t("onboarding.saving")
                      : t("onboarding.completeSetup")}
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
