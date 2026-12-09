import { useState } from "react";
import {
  Building2,
  Cpu,
  KeyRound,
  Lock,
  Mail,
  Play,
  Sparkles,
  UserCheck,
} from "lucide-react";
import { useI18n } from "../i18n";
import type { SignInRequest } from "../types";
import { HelpyMascot } from "./HelpyMascot";
import { OnboardingStepper } from "./OnboardingStepper";

interface AuthGateProps {
  isBusy: boolean;
  errorMessage: string | null;
  onSignIn: (request: SignInRequest) => Promise<void>;
}

type AuthTab = "email" | "license" | "sso";

export function AuthGate({ isBusy, errorMessage, onSignIn }: AuthGateProps) {
  const { language, setLanguage, t } = useI18n();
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

  const handleQuickAccess = async (
    mode: "demo_pro" | "demo_admin" | "trial_pro"
  ) => {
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
      aria-label={t("auth.ariaLabel")}
      className="helpy-workspace-glow relative flex min-h-screen items-center justify-center bg-[#FAF9F6] px-4 py-8 text-[#181613] dark:bg-zinc-950 dark:text-zinc-100"
    >
      {/* Top-right EN / ES language switcher */}
      <div
        data-testid="language-switcher"
        className="absolute top-4 right-4 inline-flex items-center gap-1 rounded-full border border-stone-200 bg-white/90 p-1 shadow-xs backdrop-blur dark:border-zinc-800 dark:bg-zinc-900/90"
      >
        {(["en", "es"] as const).map((lang) => (
          <button
            key={lang}
            type="button"
            aria-pressed={language === lang}
            onClick={() => setLanguage(lang)}
            className={`rounded-full px-2.5 py-1 text-[11px] font-semibold uppercase transition ${
              language === lang
                ? "bg-indigo-600 text-white"
                : "text-stone-600 hover:text-stone-900 dark:text-zinc-400 dark:hover:text-zinc-100"
            }`}
          >
            {lang.toUpperCase()}
          </button>
        ))}
      </div>

      <div className="w-full max-w-6xl space-y-6">
        <OnboardingStepper currentStage={1} />

        <div className="grid w-full items-center gap-8 lg:grid-cols-12">
        {/* Left commercial showcase column */}
        <section className="space-y-6 lg:col-span-7 lg:pr-6">
          <div className="inline-flex items-center gap-2 rounded-full border border-indigo-500/30 bg-indigo-500/10 px-3 py-1 text-xs font-semibold text-indigo-600 dark:text-indigo-300">
            <Sparkles className="h-3.5 w-3.5" aria-hidden="true" />
            <span>{t("auth.versionBadge")}</span>
          </div>

          <div className="flex items-center gap-5">
            <HelpyMascot mood="waving" size="xl" showGlow />
            <div>
              <h1 className="text-3xl font-extrabold tracking-tight text-[#181613] sm:text-5xl dark:text-zinc-100">
                {t("auth.headline")}
              </h1>
              <p className="mt-1.5 inline-flex items-center gap-1.5 rounded-full border border-[#0A66FF]/25 bg-[#0A66FF]/10 px-2.5 py-0.5 text-[11px] font-medium text-[#0A66FF] dark:text-sky-300">
                {t("auth.welcomeBubble")}
              </p>
            </div>
          </div>

          <p className="max-w-2xl text-sm leading-relaxed text-stone-600 sm:text-base dark:text-zinc-400">
            {t("auth.subheadline")}
          </p>

          {/* Compact paid-only commercial pricing strip */}
          <div className="rounded-2xl border border-indigo-500/30 bg-indigo-500/8 px-4 py-3 dark:bg-indigo-500/10">
            <p className="text-xs font-semibold text-indigo-700 dark:text-indigo-200">
              {t("auth.pricingStrip")}
            </p>
            <p className="mt-1 text-[11px] text-stone-600 dark:text-zinc-400">
              {t("auth.noFreeTierNote")}
            </p>
          </div>

          <div className="grid gap-4 sm:grid-cols-3">
            <div className="rounded-3xl border border-[#E8E6E1] bg-white p-5 shadow-xs transition hover:-translate-y-0.5 dark:border-zinc-800 dark:bg-zinc-900/70">
              <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-emerald-500/15 text-emerald-500">
                <Play className="h-4 w-4" aria-hidden="true" />
              </div>
              <h2 className="mt-3 text-xs font-semibold text-stone-900 dark:text-zinc-100">
                {t("auth.card1Title")}
              </h2>
              <p className="mt-1 text-xs leading-relaxed text-stone-500 dark:text-zinc-400">
                {t("auth.card1Body")}
              </p>
            </div>

            <div className="rounded-3xl border border-[#E8E6E1] bg-white p-5 shadow-xs transition hover:-translate-y-0.5 dark:border-zinc-800 dark:bg-zinc-900/70">
              <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-indigo-500/15 text-indigo-500">
                <Cpu className="h-4 w-4" aria-hidden="true" />
              </div>
              <h2 className="mt-3 text-xs font-semibold text-stone-900 dark:text-zinc-100">
                {t("auth.card2Title")}
              </h2>
              <p className="mt-1 text-xs leading-relaxed text-stone-500 dark:text-zinc-400">
                {t("auth.card2Body")}
              </p>
            </div>

            <div className="rounded-3xl border border-[#E8E6E1] bg-white p-5 shadow-xs transition hover:-translate-y-0.5 dark:border-zinc-800 dark:bg-zinc-900/70">
              <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-amber-500/15 text-amber-500">
                <Lock className="h-4 w-4" aria-hidden="true" />
              </div>
              <h2 className="mt-3 text-xs font-semibold text-stone-900 dark:text-zinc-100">
                {t("auth.card3Title")}
              </h2>
              <p className="mt-1 text-xs leading-relaxed text-stone-500 dark:text-zinc-400">
                {t("auth.card3Body")}
              </p>
            </div>
          </div>
        </section>

        {/* Right glassmorphic Sign-In panel */}
        <section className="rounded-3xl border border-[#E8E6E1] bg-white p-6 shadow-xl sm:p-7 lg:col-span-5 dark:border-zinc-800 dark:bg-zinc-900/85">
          <div className="flex items-center justify-between">
            <div>
              <h2 className="text-lg font-semibold tracking-tight">{t("auth.signInTitle")}</h2>
              <p className="text-xs text-stone-500 dark:text-zinc-400">
                {t("auth.signInSubtitle")}
              </p>
            </div>
            <span className="rounded-full border border-emerald-500/30 bg-emerald-500/10 px-2.5 py-0.5 text-[11px] font-medium text-emerald-600 dark:text-emerald-300">
              {t("auth.desktopSecure")}
            </span>
          </div>

          <div
            role="tablist"
            aria-label={t("auth.tabsLabel")}
            className="mt-5 grid grid-cols-3 gap-1 rounded-xl border border-stone-200 bg-stone-100 p-1 dark:border-zinc-800 dark:bg-zinc-950"
          >
            {(
              [
                ["email", t("auth.tabEmail")],
                ["license", t("auth.tabLicense")],
                ["sso", t("auth.tabSso")],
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
                    {t("auth.emailAddress")}
                  </label>
                  <input
                    id="auth-email"
                    type="email"
                    value={email}
                    onChange={(e) => setEmail(e.target.value)}
                    placeholder={t("auth.emailPlaceholder")}
                    className="mt-1 w-full rounded-xl border border-stone-200 bg-stone-50 px-3 py-2 text-xs text-stone-900 placeholder:text-stone-400 focus:border-indigo-500 focus:bg-white focus:outline-none dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  />
                </div>
                <div>
                  <label
                    htmlFor="auth-password"
                    className="flex items-center gap-1.5 text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    <Lock className="h-3.5 w-3.5 text-indigo-400" aria-hidden="true" />
                    {t("auth.password")}
                  </label>
                  <input
                    id="auth-password"
                    type="password"
                    value={password}
                    onChange={(e) => setPassword(e.target.value)}
                    placeholder={t("auth.passwordPlaceholder")}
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
                    {t("auth.licenseKey")}
                  </label>
                  <input
                    id="auth-license-key"
                    type="text"
                    value={licenseKey}
                    onChange={(e) => setLicenseKey(e.target.value)}
                    placeholder={t("auth.licensePlaceholder")}
                    className="mt-1 w-full rounded-xl border border-stone-200 bg-stone-50 px-3 py-2 font-mono text-xs text-stone-900 placeholder:text-stone-400 focus:border-indigo-500 focus:bg-white focus:outline-none dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  />
                </div>
                <div>
                  <label
                    htmlFor="auth-license-email"
                    className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    {t("auth.accountEmailOptional")}
                  </label>
                  <input
                    id="auth-license-email"
                    type="email"
                    value={email}
                    onChange={(e) => setEmail(e.target.value)}
                    placeholder={t("auth.ownerEmailPlaceholder")}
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
                    {t("auth.ssoDomain")}
                  </label>
                  <input
                    id="auth-sso-domain"
                    type="text"
                    value={ssoDomain}
                    onChange={(e) => setSsoDomain(e.target.value)}
                    placeholder={t("auth.ssoDomainPlaceholder")}
                    className="mt-1 w-full rounded-xl border border-stone-200 bg-stone-50 px-3 py-2 text-xs text-stone-900 placeholder:text-stone-400 focus:border-indigo-500 focus:bg-white focus:outline-none dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                  />
                </div>
                <div>
                  <label
                    htmlFor="auth-sso-email"
                    className="block text-xs font-medium text-stone-700 dark:text-zinc-300"
                  >
                    {t("auth.workEmailOptional")}
                  </label>
                  <input
                    id="auth-sso-email"
                    type="email"
                    value={email}
                    onChange={(e) => setEmail(e.target.value)}
                    placeholder={t("auth.ssoEmailPlaceholder")}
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
              {isBusy ? t("auth.signingIn") : t("auth.signInButton")}
            </button>
          </form>

          <div className="my-5 flex items-center gap-3">
            <div className="h-px flex-1 bg-stone-200 dark:bg-zinc-800" />
            <span className="text-[11px] font-medium text-stone-500 uppercase dark:text-zinc-400">
              {t("auth.instantAccessDivider")}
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
                {t("auth.tryProUser")}
              </span>
              <span className="rounded-full bg-indigo-500/20 px-2 py-0.5 text-[10px] font-bold uppercase">
                {t("auth.proBadge")}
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
                {t("auth.tryTeamAdmin")}
              </span>
              <span className="rounded-full bg-emerald-500/20 px-2 py-0.5 text-[10px] font-bold uppercase">
                {t("auth.enterpriseBadge")}
              </span>
            </button>

            <button
              type="button"
              disabled={isBusy}
              onClick={() => void handleQuickAccess("trial_pro")}
              className="flex w-full items-center justify-between rounded-xl border border-amber-500/35 bg-amber-500/10 px-3.5 py-2.5 text-left text-xs font-semibold text-amber-700 transition hover:bg-amber-500/20 disabled:opacity-50 dark:text-amber-200"
            >
              <span>{t("auth.startProTrial")}</span>
              <span className="rounded-full bg-amber-500/20 px-2 py-0.5 text-[10px] font-bold uppercase">
                {t("auth.trialBadge")}
              </span>
            </button>
          </div>
        </section>
      </div>
      </div>
    </main>
  );
}
