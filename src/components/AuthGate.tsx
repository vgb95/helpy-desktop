import { useState } from "react";
import { ArrowUpRight, KeyRound, Lock, Mail, Moon, Sun } from "lucide-react";
import { useI18n } from "../i18n";
import type { SignInRequest, ThemeOption } from "../types";
import { HelpyMascot } from "./HelpyMascot";

interface AuthGateProps {
  isBusy: boolean;
  errorMessage: string | null;
  theme?: ThemeOption;
  onToggleTheme?: () => void;
  onSignIn: (request: SignInRequest) => Promise<void>;
}

type AuthTab = "email" | "license";

const WEB_PORTAL_BUY_URL = "http://127.0.0.1:8787/#pricing";

export function AuthGate({
  isBusy,
  errorMessage,
  theme = "dark",
  onToggleTheme,
  onSignIn,
}: AuthGateProps) {
  const { language, setLanguage, t } = useI18n();
  const isDarkActive =
    theme === "dark" ||
    (theme === "system" &&
      typeof window !== "undefined" &&
      typeof window.matchMedia === "function" &&
      window.matchMedia("(prefers-color-scheme: dark)").matches);
  const [activeTab, setActiveTab] = useState<AuthTab>("license");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [licenseKey, setLicenseKey] = useState("");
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
      } else {
        await onSignIn({
          mode: "license",
          license_key: licenseKey,
          email: email.trim() || null,
        });
        setLicenseKey("");
      }
    } catch (err) {
      setLocalError(err instanceof Error ? err.message : String(err));
    }
  };

  const displayError = localError ?? errorMessage;

  return (
    <main
      aria-label={t("auth.ariaLabel")}
      className="helpy-workspace-glow relative flex min-h-screen flex-col items-center justify-center bg-[#FAF9F6] px-4 pt-10 pb-8 text-[#181613] dark:bg-zinc-950 dark:text-zinc-100"
    >
      {/* Seamless macOS overlay titlebar drag strip */}
      <div
        data-tauri-drag-region
        className="fixed inset-x-0 top-0 h-10"
        aria-hidden="true"
      />

      {/* Top-right Theme + EN / ES switchers */}
      <div className="fixed top-3.5 right-4 z-10 flex items-center gap-2">
        {onToggleTheme && (
          <button
            type="button"
            data-testid="auth-theme-toggle"
            aria-label={
              isDarkActive ? t("auth.switchLight") : t("auth.switchDark")
            }
            onClick={onToggleTheme}
            className="inline-flex h-7 w-7 items-center justify-center rounded-full border border-[#E8E6E1] bg-white/90 text-stone-700 shadow-2xs backdrop-blur transition hover:bg-stone-100 dark:border-zinc-800 dark:bg-zinc-900/90 dark:text-zinc-200 dark:hover:bg-zinc-800"
          >
            {isDarkActive ? (
              <Sun className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
            ) : (
              <Moon className="h-3.5 w-3.5 text-indigo-500" aria-hidden="true" />
            )}
          </button>
        )}

        <div
          data-testid="language-switcher"
          className="inline-flex items-center gap-0.5 rounded-full border border-[#E8E6E1] bg-white/90 p-0.5 shadow-2xs backdrop-blur dark:border-zinc-800 dark:bg-zinc-900/90"
        >
          {(["en", "es"] as const).map((lang) => (
            <button
              key={lang}
              type="button"
              aria-pressed={language === lang}
              onClick={() => setLanguage(lang)}
              className={`rounded-full px-2.5 py-1 text-[11px] font-semibold uppercase transition ${
                language === lang
                  ? "bg-[#181613] text-white dark:bg-indigo-600"
                  : "text-stone-600 hover:text-stone-900 dark:text-zinc-400 dark:hover:text-zinc-100"
              }`}
            >
              {lang.toUpperCase()}
            </button>
          ))}
        </div>
      </div>

      <div className="helpy-animate-fade-up w-full max-w-[400px] space-y-5">
        <section className="rounded-3xl border border-[#E8E6E1] bg-white p-7 shadow-sm dark:border-zinc-800 dark:bg-zinc-900/90">
          <div className="flex flex-col items-center text-center">
            <HelpyMascot mood="waving" size="lg" showGlow />
            <h1 className="mt-4 text-xl font-bold tracking-tight text-[#181613] dark:text-zinc-100">
              {t("auth.signInTitle")}
            </h1>
            <p className="mt-1 text-xs leading-relaxed text-[#6f6c66] dark:text-zinc-400">
              {t("auth.signInSubtitle")}
            </p>
          </div>

          <div
            role="tablist"
            aria-label={t("auth.tabsLabel")}
            className="mt-6 grid grid-cols-2 gap-1 rounded-full border border-[#E8E6E1] bg-[#FAF9F6] p-1 dark:border-zinc-800 dark:bg-zinc-950"
          >
            {(
              [
                ["license", t("auth.tabLicense")],
                ["email", t("auth.tabEmail")],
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
                className={`rounded-full px-3 py-1.5 text-xs font-semibold transition ${
                  activeTab === tabId
                    ? "bg-white text-[#181613] shadow-2xs dark:bg-zinc-800 dark:text-zinc-100"
                    : "text-[#6f6c66] hover:text-[#181613] dark:text-zinc-400 dark:hover:text-zinc-100"
                }`}
              >
                {label}
              </button>
            ))}
          </div>

          <form onSubmit={(e) => void handleFormSubmit(e)} className="mt-5 space-y-3.5">
            {activeTab === "email" ? (
              <>
                <div>
                  <label
                    htmlFor="auth-email"
                    className="flex items-center gap-1.5 text-xs font-medium text-[#37352f] dark:text-zinc-300"
                  >
                    <Mail className="h-3.5 w-3.5 text-[#0A66FF]" aria-hidden="true" />
                    {t("auth.emailOrUsername")}
                  </label>
                  <input
                    id="auth-email"
                    type="text"
                    autoComplete="username"
                    value={email}
                    onChange={(e) => setEmail(e.target.value)}
                    placeholder={t("auth.emailOrUsernamePlaceholder")}
                    className="mt-1.5 w-full rounded-xl border border-[#E8E6E1] bg-[#FAF9F6] px-3.5 py-2.5 text-xs text-[#181613] placeholder:text-stone-400 focus:border-[#0A66FF] focus:bg-white focus:outline-none dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100 dark:focus:bg-zinc-950"
                  />
                </div>
                <div>
                  <label
                    htmlFor="auth-password"
                    className="flex items-center gap-1.5 text-xs font-medium text-[#37352f] dark:text-zinc-300"
                  >
                    <Lock className="h-3.5 w-3.5 text-[#0A66FF]" aria-hidden="true" />
                    {t("auth.password")}
                  </label>
                  <input
                    id="auth-password"
                    type="password"
                    autoComplete="current-password"
                    value={password}
                    onChange={(e) => setPassword(e.target.value)}
                    placeholder={t("auth.passwordPlaceholder")}
                    className="mt-1.5 w-full rounded-xl border border-[#E8E6E1] bg-[#FAF9F6] px-3.5 py-2.5 text-xs text-[#181613] placeholder:text-stone-400 focus:border-[#0A66FF] focus:bg-white focus:outline-none dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100 dark:focus:bg-zinc-950"
                  />
                </div>
              </>
            ) : (
              <>
                <div>
                  <label
                    htmlFor="auth-license-key"
                    className="flex items-center gap-1.5 text-xs font-medium text-[#37352f] dark:text-zinc-300"
                  >
                    <KeyRound className="h-3.5 w-3.5 text-amber-500" aria-hidden="true" />
                    {t("auth.licenseKey")}
                  </label>
                  <input
                    id="auth-license-key"
                    type="text"
                    value={licenseKey}
                    onChange={(e) => setLicenseKey(e.target.value)}
                    placeholder={t("auth.licensePlaceholder")}
                    className="mt-1.5 w-full rounded-xl border border-[#E8E6E1] bg-[#FAF9F6] px-3.5 py-2.5 font-mono text-xs text-[#181613] placeholder:text-stone-400 focus:border-[#0A66FF] focus:bg-white focus:outline-none dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100 dark:focus:bg-zinc-950"
                  />
                </div>
                <div>
                  <label
                    htmlFor="auth-license-email"
                    className="block text-xs font-medium text-[#37352f] dark:text-zinc-300"
                  >
                    {t("auth.accountEmailOptional")}
                  </label>
                  <input
                    id="auth-license-email"
                    type="email"
                    value={email}
                    onChange={(e) => setEmail(e.target.value)}
                    placeholder={t("auth.ownerEmailPlaceholder")}
                    className="mt-1.5 w-full rounded-xl border border-[#E8E6E1] bg-[#FAF9F6] px-3.5 py-2.5 text-xs text-[#181613] placeholder:text-stone-400 focus:border-[#0A66FF] focus:bg-white focus:outline-none dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100 dark:focus:bg-zinc-950"
                  />
                </div>
              </>
            )}

            {displayError && (
              <p
                role="alert"
                className="rounded-xl border border-red-200 bg-red-50 px-3 py-2 text-xs text-red-700 dark:border-red-500/40 dark:bg-red-500/10 dark:text-red-300"
              >
                {displayError}
              </p>
            )}

            <button
              type="submit"
              disabled={isBusy}
              className="w-full rounded-xl bg-[#181613] px-4 py-2.5 text-xs font-semibold text-white shadow-xs transition hover:bg-stone-800 disabled:opacity-50 dark:bg-indigo-600 dark:hover:bg-indigo-500"
            >
              {isBusy
                ? t("auth.signingIn")
                : activeTab === "license"
                  ? t("auth.unlockButton")
                  : t("auth.signInButton")}
            </button>
          </form>
        </section>

        <p className="text-center text-xs text-[#6f6c66] dark:text-zinc-400">
          {t("auth.signupPrompt")}{" "}
          <a
            href={WEB_PORTAL_BUY_URL}
            target="_blank"
            rel="noreferrer"
            className="inline-flex items-center gap-0.5 font-semibold text-[#0A66FF] hover:underline dark:text-sky-400"
          >
            <span>{t("auth.signupLink")}</span>
            <ArrowUpRight className="h-3 w-3" aria-hidden="true" />
          </a>
        </p>
      </div>
    </main>
  );
}
