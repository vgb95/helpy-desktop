import { useState } from "react";
import {
  Building2,
  Cpu,
  KeyRound,
  Lock,
  Mail,
  Play,
  ShieldCheck,
  Sparkles,
  UserCheck,
} from "lucide-react";
import type { SignInRequest } from "../types";

interface AuthGateProps {
  isBusy: boolean;
  errorMessage: string | null;
  onSignIn: (request: SignInRequest) => Promise<void>;
}

type AuthTab = "email" | "license" | "sso";

export function AuthGate({ isBusy, errorMessage, onSignIn }: AuthGateProps) {
  const [activeTab, setActiveTab] = useState<AuthTab>("email");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [licenseKey, setLicenseKey] = useState("");
  const [ssoDomain, setSsoDomain] = useState("");
  const [localError, setLocalError] = useState<string | null>(null);

  const handleFormSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setLocalError(null);
    try {
      if (activeTab === "email") {
        await onSignIn({
          mode: "email",
          email,
          password,
        });
        setPassword("");
      } else if (activeTab === "license") {
        await onSignIn({
          mode: "license",
          license_key: licenseKey,
          email: email.trim() || null,
        });
        setLicenseKey("");
      } else {
        await onSignIn({
          mode: "sso",
          sso_domain: ssoDomain,
          email: email.trim() || null,
        });
      }
    } catch (err) {
      setLocalError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleQuickAccess = async (mode: "demo_pro" | "demo_admin" | "guest") => {
    setLocalError(null);
    try {
      await onSignIn({ mode });
    } catch (err) {
      setLocalError(err instanceof Error ? err.message : String(err));
    }
  };

  const displayError = localError ?? errorMessage;

  return (
    <main
      aria-label="Sign in to Helpy"
      className="helpy-workspace-glow flex min-h-screen items-center justify-center bg-stone-50 px-4 py-8 text-stone-900 dark:bg-zinc-950 dark:text-zinc-100"
    >
      <div className="grid w-full max-w-6xl items-center gap-8 lg:grid-cols-12">
        {/* Left commercial showcase column */}
        <section className="space-y-6 lg:col-span-7 lg:pr-6">
          <div className="inline-flex items-center gap-2 rounded-full border border-indigo-500/30 bg-indigo-500/10 px-3 py-1 text-xs font-semibold text-indigo-600 dark:text-indigo-300">
            <Sparkles className="h-3.5 w-3.5" aria-hidden="true" />
            <span>v0.3 Commercial Studio</span>
          </div>

          <div className="flex items-center gap-3.5">
            <div className="flex h-12 w-12 items-center justify-center rounded-2xl bg-gradient-to-br from-indigo-500 to-indigo-700 text-white shadow-lg shadow-indigo-500/25">
              <ShieldCheck className="h-6 w-6" aria-hidden="true" />
            </div>
            <div>
              <h1 className="text-3xl font-bold tracking-tight sm:text-4xl">
                Meeting intelligence without the bot.
              </h1>
            </div>
          </div>

          <p className="max-w-2xl text-sm leading-relaxed text-stone-600 sm:text-base dark:text-zinc-400">
            Helpy captures dual-channel microphone and system audio locally on macOS, prioritizes
            your live Markdown notes, and generates structured executive insights after Stop—with
            zero meeting-bot intrusion.
          </p>

          <div className="grid gap-3.5 sm:grid-cols-3">
            <div className="rounded-2xl border border-stone-200 bg-white/80 p-4 shadow-xs backdrop-blur dark:border-zinc-800 dark:bg-zinc-900/70">
              <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-emerald-500/15 text-emerald-500">
                <Play className="h-4 w-4" aria-hidden="true" />
              </div>
              <h2 className="mt-3 text-xs font-semibold text-stone-900 dark:text-zinc-100">
                Zero-Key 2-Min Simulator
              </h2>
              <p className="mt-1 text-xs leading-relaxed text-stone-500 dark:text-zinc-400">
                Test full dual-speaker diarization, insights, and Markdown vault export immediately.
              </p>
            </div>

            <div className="rounded-2xl border border-stone-200 bg-white/80 p-4 shadow-xs backdrop-blur dark:border-zinc-800 dark:bg-zinc-900/70">
              <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-indigo-500/15 text-indigo-500">
                <Cpu className="h-4 w-4" aria-hidden="true" />
              </div>
              <h2 className="mt-3 text-xs font-semibold text-stone-900 dark:text-zinc-100">
                Dual Local / OpenRouter AI
              </h2>
              <p className="mt-1 text-xs leading-relaxed text-stone-500 dark:text-zinc-400">
                Run offline Ollama &amp; Whisper.cpp or connect OpenRouter Free and Groq Whisper.
              </p>
            </div>

            <div className="rounded-2xl border border-stone-200 bg-white/80 p-4 shadow-xs backdrop-blur dark:border-zinc-800 dark:bg-zinc-900/70">
              <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-amber-500/15 text-amber-500">
                <Lock className="h-4 w-4" aria-hidden="true" />
              </div>
              <h2 className="mt-3 text-xs font-semibold text-stone-900 dark:text-zinc-100">
                Tier-1 Edge Privacy &amp; Keychain
              </h2>
              <p className="mt-1 text-xs leading-relaxed text-stone-500 dark:text-zinc-400">
                Raw transcripts never leave your laptop. Secrets live strictly in macOS Keychain.
              </p>
            </div>
          </div>
        </section>

        {/* Right glassmorphic Sign-In panel */}
        <section className="rounded-3xl border border-stone-200 bg-white/90 p-6 shadow-2xl backdrop-blur-xl sm:p-7 lg:col-span-5 dark:border-zinc-800 dark:bg-zinc-900/85">
          <div className="flex items-center justify-between">
            <div>
              <h2 className="text-lg font-semibold tracking-tight">Sign in to Helpy</h2>
              <p className="text-xs text-stone-500 dark:text-zinc-400">
                Local-first session · Tokens stored only in OS Keychain
              </p>
            </div>
            <span className="rounded-full border border-emerald-500/30 bg-emerald-500/10 px-2.5 py-0.5 text-[11px] font-medium text-emerald-600 dark:text-emerald-300">
              Desktop Secure
            </span>
          </div>

          <div
            role="tablist"
            aria-label="Sign in methods"
            className="mt-5 grid grid-cols-3 gap-1 rounded-xl border border-stone-200 bg-stone-100 p-1 dark:border-zinc-800 dark:bg-zinc-950"
          >
            {(
              [
                ["email", "Email"],
                ["license", "License Key"],
                ["sso", "Enterprise SSO"],
              ] as Array<[AuthTab, string]>
            ).map(([tabId, label]) => (
              <button
                key={tabId}
                type="button"
                role="tab"
                aria-selected={activeTab === tabId}
                onClick={() => {
                  setActiveTab(tabId);
                  setLocalError(null);
                }}
                className={`rounded-lg px-2 py-1.5 text-xs font-medium transition ${
                  activeTab === tabId
                    ? "bg-white text-stone-900 shadow-xs dark:bg-zinc-800 dark:text-zinc-100"
                    : "text-stone-600 hover:text-stone-900 dark:text-zinc-400 dark:hover:text-zinc-100"
                }`}
              >
                {label}
              </button>
            ))}
          </div>

          <form onSubmit={(e) => void handleFormSubmit(e)} className="mt-4 space-y-3.5">
            {activeTab === "email" && (
              <>
                <div>
                  <label
                    htmlFor="auth-email"
                    className="flex items-center gap-1.5 text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    <Mail className="h-3.5 w-3.5 text-indigo-400" aria-hidden="true" />
                    Email address
                  </label>
                  <input
                    id="auth-email"
                    type="email"
                    value={email}
                    onChange={(e) => setEmail(e.target.value)}
                    placeholder="alex@company.com"
                    className="mt-1 w-full rounded-xl border border-stone-200 bg-stone-50 px-3 py-2 text-xs text-stone-900 placeholder:text-stone-400 focus:border-indigo-500 focus:bg-white focus:outline-none dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  />
                </div>
                <div>
                  <label
                    htmlFor="auth-password"
                    className="flex items-center gap-1.5 text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    <Lock className="h-3.5 w-3.5 text-indigo-400" aria-hidden="true" />
                    Password
                  </label>
                  <input
                    id="auth-password"
                    type="password"
                    value={password}
                    onChange={(e) => setPassword(e.target.value)}
                    placeholder="Enter workspace passphrase"
                    className="mt-1 w-full rounded-xl border border-stone-200 bg-stone-50 px-3 py-2 text-xs text-stone-900 placeholder:text-stone-400 focus:border-indigo-500 focus:bg-white focus:outline-none dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  />
                </div>
              </>
            )}

            {activeTab === "license" && (
              <>
                <div>
                  <label
                    htmlFor="auth-license-key"
                    className="flex items-center gap-1.5 text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    <KeyRound className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
                    License Key
                  </label>
                  <input
                    id="auth-license-key"
                    type="text"
                    value={licenseKey}
                    onChange={(e) => setLicenseKey(e.target.value)}
                    placeholder="HLP-ENT-..., HLP-TEAM-..., or HLP-PRO-..."
                    className="mt-1 w-full rounded-xl border border-stone-200 bg-stone-50 px-3 py-2 font-mono text-xs text-stone-900 placeholder:text-stone-400 focus:border-indigo-500 focus:bg-white focus:outline-none dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  />
                </div>
                <div>
                  <label
                    htmlFor="auth-license-email"
                    className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    Account Email (Optional)
                  </label>
                  <input
                    id="auth-license-email"
                    type="email"
                    value={email}
                    onChange={(e) => setEmail(e.target.value)}
                    placeholder="owner@company.com"
                    className="mt-1 w-full rounded-xl border border-stone-200 bg-stone-50 px-3 py-2 text-xs text-stone-900 placeholder:text-stone-400 focus:border-indigo-500 focus:bg-white focus:outline-none dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  />
                </div>
              </>
            )}

            {activeTab === "sso" && (
              <>
                <div>
                  <label
                    htmlFor="auth-sso-domain"
                    className="flex items-center gap-1.5 text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    <Building2 className="h-3.5 w-3.5 text-indigo-400" aria-hidden="true" />
                    Organization SSO Domain
                  </label>
                  <input
                    id="auth-sso-domain"
                    type="text"
                    value={ssoDomain}
                    onChange={(e) => setSsoDomain(e.target.value)}
                    placeholder="acme-corp.io"
                    className="mt-1 w-full rounded-xl border border-stone-200 bg-stone-50 px-3 py-2 text-xs text-stone-900 placeholder:text-stone-400 focus:border-indigo-500 focus:bg-white focus:outline-none dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  />
                </div>
                <div>
                  <label
                    htmlFor="auth-sso-email"
                    className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    Work Email (Optional)
                  </label>
                  <input
                    id="auth-sso-email"
                    type="email"
                    value={email}
                    onChange={(e) => setEmail(e.target.value)}
                    placeholder="admin@acme-corp.io"
                    className="mt-1 w-full rounded-xl border border-stone-200 bg-stone-50 px-3 py-2 text-xs text-stone-900 placeholder:text-stone-400 focus:border-indigo-500 focus:bg-white focus:outline-none dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  />
                </div>
              </>
            )}

            {displayError && (
              <p
                role="alert"
                className="rounded-xl border border-red-300 bg-red-50 px-3 py-2 text-xs text-red-700 dark:border-red-500/40 dark:bg-red-500/10 dark:text-red-300"
              >
                {displayError}
              </p>
            )}

            <button
              type="submit"
              disabled={isBusy}
              className="w-full rounded-xl bg-indigo-600 px-4 py-2.5 text-xs font-semibold text-white shadow-sm transition hover:bg-indigo-500 disabled:opacity-50"
            >
              {isBusy ? "Signing in..." : "Sign In"}
            </button>
          </form>

          <div className="my-5 flex items-center gap-3">
            <div className="h-px flex-1 bg-stone-200 dark:bg-zinc-800" />
            <span className="text-[11px] font-medium text-stone-500 uppercase dark:text-zinc-400">
              1-Click Instant Access
            </span>
            <div className="h-px flex-1 bg-stone-200 dark:bg-zinc-800" />
          </div>

          <div className="space-y-2">
            <button
              type="button"
              disabled={isBusy}
              onClick={() => void handleQuickAccess("demo_pro")}
              className="flex w-full items-center justify-between rounded-xl border border-indigo-500/30 bg-indigo-500/10 px-3.5 py-2.5 text-left text-xs font-semibold text-indigo-700 transition hover:bg-indigo-500/20 disabled:opacity-50 dark:text-indigo-200"
            >
              <span className="inline-flex items-center gap-2">
                <UserCheck className="h-4 w-4 text-indigo-500" aria-hidden="true" />
                Try as Pro User
              </span>
              <span className="rounded-full bg-indigo-500/20 px-2 py-0.5 text-[10px] font-bold uppercase">
                PRO
              </span>
            </button>

            <button
              type="button"
              disabled={isBusy}
              onClick={() => void handleQuickAccess("demo_admin")}
              className="flex w-full items-center justify-between rounded-xl border border-emerald-500/30 bg-emerald-500/10 px-3.5 py-2.5 text-left text-xs font-semibold text-emerald-700 transition hover:bg-emerald-500/20 disabled:opacity-50 dark:text-emerald-200"
            >
              <span className="inline-flex items-center gap-2">
                <Building2 className="h-4 w-4 text-emerald-500" aria-hidden="true" />
                Try as Team Admin
              </span>
              <span className="rounded-full bg-emerald-500/20 px-2 py-0.5 text-[10px] font-bold uppercase">
                ENTERPRISE
              </span>
            </button>

            <button
              type="button"
              disabled={isBusy}
              onClick={() => void handleQuickAccess("guest")}
              className="flex w-full items-center justify-between rounded-xl border border-stone-200 bg-stone-50 px-3.5 py-2 text-left text-xs font-medium text-stone-700 transition hover:bg-stone-100 disabled:opacity-50 dark:border-zinc-800 dark:bg-zinc-950 dark:text-zinc-300 dark:hover:bg-zinc-800"
            >
              <span>Continue Free (Local)</span>
              <span className="rounded-full bg-stone-200 px-2 py-0.5 text-[10px] font-semibold uppercase text-stone-700 dark:bg-zinc-800 dark:text-zinc-300">
                STARTER
              </span>
            </button>
          </div>
        </section>
      </div>
    </main>
  );
}
