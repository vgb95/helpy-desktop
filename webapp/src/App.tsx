import { useCallback, useEffect, useMemo, useState, type FormEvent } from "react";
import {
  Activity,
  ArrowRight,
  Building2,
  CheckCircle2,
  Clock,
  Cpu,
  ExternalLink,
  FileText,
  Globe,
  HelpCircle,
  Lock,
  LogOut,
  Moon,
  PhoneCall,
  RefreshCw,
  Share2,
  ShieldCheck,
  Sparkles,
  Sun,
  Tag,
  UserCheck,
  Users,
} from "lucide-react";
import enDict from "./i18n/en.json";
import esDict from "./i18n/es.json";

type Lang = "en" | "es";
type TabId = "pricing" | "dashboard" | "recaps" | "account";

interface PricingPlan {
  id: "pro" | "team" | "enterprise";
  name: string;
  price_monthly?: number;
  price_monthly_per_seat?: number;
  min_seats?: number;
  annual_platform_fee?: boolean;
  billing_unit: string;
  trial_days: number;
  bundled_local_engine: boolean;
  eu_zdr_compliant: boolean;
  highlights: string[];
}

interface PricingCatalog {
  currency: string;
  trial_days: number;
  zero_free_tier: boolean;
  eu_zdr_bundled_local: boolean;
  plans: PricingPlan[];
}

interface TrackerHit {
  keyword: string;
  match_count: number;
}

interface TeamMember {
  seat_id: string;
  user_email: string;
  display_name: string;
  role_label: string;
  plan: string;
  total_meetings: number;
  total_call_minutes: number;
  avg_talk_to_listen_ratio: number;
  action_completion_rate: number;
  avg_speed_to_follow_up_seconds: number | null;
  total_dispatches_sent: number;
  tracker_keyword_counts: TrackerHit[];
  last_synced_at?: number;
}

interface TeamOverview {
  organization: string;
  plan: string;
  privacy_tier: string;
  total_meetings: number;
  total_call_minutes: number;
  avg_talk_to_listen_ratio: number;
  action_completion_rate: number;
  avg_speed_to_follow_up_seconds: number | null;
  members: TeamMember[];
  tracker_hits: TrackerHit[];
  updated_at: number;
}

interface ShareActionItem {
  task: string;
  owner?: string;
  due_hint?: string | null;
  priority?: string;
}

interface SharedRecap {
  share_id: string;
  share_url?: string;
  title: string;
  language: string;
  executive_summary: string;
  key_decisions: string[];
  action_items: ShareActionItem[];
  open_questions: string[];
  shared_by?: string;
  organization?: string;
  created_at: number;
}

interface PortalSession {
  user_id: string;
  email: string;
  display_name: string;
  organization: string;
  plan: "pro" | "team" | "enterprise";
  role: string;
  subscription_status: "trialing" | "active";
  trial_days_remaining: number | null;
  seats_licensed: number;
  issued_at: number;
}

function parseRoute(pathname: string): { tab: TabId; shareId: string | null } {
  if (pathname.startsWith("/s/")) {
    const id = decodeURIComponent(pathname.slice(3)).replace(/\/+$/, "");
    return { tab: "recaps", shareId: id || null };
  }
  if (pathname.startsWith("/share/")) {
    const id = decodeURIComponent(pathname.slice(7)).replace(/\/+$/, "");
    return { tab: "recaps", shareId: id || null };
  }
  if (pathname.startsWith("/dashboard")) {
    return { tab: "dashboard", shareId: null };
  }
  if (pathname.startsWith("/account") || pathname.startsWith("/login")) {
    return { tab: "account", shareId: null };
  }
  return { tab: "pricing", shareId: null };
}

function formatDate(unixSeconds: number, lang: Lang): string {
  const date = new Date(unixSeconds * 1000);
  return date.toLocaleString(lang === "es" ? "es-ES" : "en-US", {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export default function App() {
  const initialRoute = useMemo(() => parseRoute(window.location.pathname), []);

  const [lang, setLang] = useState<Lang>("en");
  const [darkMode, setDarkMode] = useState<boolean>(true);
  const [activeTab, setActiveTab] = useState<TabId>(initialRoute.tab);
  const [selectedShareId, setSelectedShareId] = useState<string | null>(initialRoute.shareId);

  const [pricing, setPricing] = useState<PricingCatalog | null>(null);
  const [overview, setOverview] = useState<TeamOverview | null>(null);
  const [shares, setShares] = useState<SharedRecap[]>([]);
  const [activeRecap, setActiveRecap] = useState<SharedRecap | null>(null);
  const [recapMissing, setRecapMissing] = useState<boolean>(false);

  const [session, setSession] = useState<PortalSession | null>(null);
  const [isSyncingOverview, setIsSyncingOverview] = useState<boolean>(false);
  const [loginEmail, setLoginEmail] = useState<string>("");
  const [loginName, setLoginName] = useState<string>("");
  const [loginPlan, setLoginPlan] = useState<"pro" | "team" | "enterprise">("pro");
  const [loginTrial, setLoginTrial] = useState<boolean>(true);
  const [loginError, setLoginError] = useState<string | null>(null);
  const [isLoggingIn, setIsLoggingIn] = useState<boolean>(false);

  const t = lang === "es" ? esDict : enDict;

  useEffect(() => {
    const root = document.documentElement;
    if (darkMode) {
      root.classList.add("dark");
    } else {
      root.classList.remove("dark");
    }
  }, [darkMode]);

  const navigate = useCallback((tab: TabId, shareId: string | null = null) => {
    setActiveTab(tab);
    if (shareId !== undefined) {
      setSelectedShareId(shareId);
    }
    const targetPath =
      tab === "recaps" && shareId
        ? `/s/${encodeURIComponent(shareId)}`
        : tab === "dashboard"
          ? "/dashboard"
          : tab === "account"
            ? "/account"
            : "/";
    if (window.location.pathname !== targetPath) {
      window.history.pushState({}, "", targetPath);
    }
  }, []);

  useEffect(() => {
    const onPopState = () => {
      const parsed = parseRoute(window.location.pathname);
      setActiveTab(parsed.tab);
      setSelectedShareId(parsed.shareId);
    };
    window.addEventListener("popstate", onPopState);
    return () => window.removeEventListener("popstate", onPopState);
  }, []);

  const loadPricing = useCallback(async () => {
    try {
      const resp = await fetch("/api/v1/pricing");
      if (resp.ok) {
        const data = (await resp.json()) as PricingCatalog;
        setPricing(data);
      }
    } catch {
      // Keep graceful UI state if server is temporarily unavailable
    }
  }, []);

  const loadOverview = useCallback(async () => {
    setIsSyncingOverview(true);
    try {
      const resp = await fetch("/api/v1/team/overview");
      if (resp.ok) {
        const data = (await resp.json()) as TeamOverview;
        setOverview(data);
      }
    } finally {
      setIsSyncingOverview(false);
    }
  }, []);

  const loadShares = useCallback(async () => {
    try {
      const resp = await fetch("/api/v1/shares");
      if (resp.ok) {
        const data = (await resp.json()) as { shares: SharedRecap[] };
        setShares(data.shares || []);
        if (!selectedShareId && data.shares && data.shares.length > 0) {
          setActiveRecap(data.shares[0]);
          setRecapMissing(false);
        }
      }
    } catch {
      // Ignore transient network errors
    }
  }, [selectedShareId]);

  const loadSingleShare = useCallback(async (shareId: string) => {
    try {
      const resp = await fetch(`/api/v1/shares/${encodeURIComponent(shareId)}`);
      if (resp.ok) {
        const data = (await resp.json()) as SharedRecap;
        setActiveRecap(data);
        setRecapMissing(false);
      } else {
        setActiveRecap(null);
        setRecapMissing(true);
      }
    } catch {
      setActiveRecap(null);
      setRecapMissing(true);
    }
  }, []);

  useEffect(() => {
    void loadPricing();
    void loadOverview();
    void loadShares();
  }, [loadPricing, loadOverview, loadShares]);

  useEffect(() => {
    if (selectedShareId) {
      void loadSingleShare(selectedShareId);
    }
  }, [selectedShareId, loadSingleShare]);

  const performLogin = useCallback(
    async (payload: {
      email: string;
      display_name?: string;
      plan: "pro" | "team" | "enterprise";
      trial: boolean;
      organization?: string;
    }) => {
      setIsLoggingIn(true);
      setLoginError(null);
      try {
        const resp = await fetch("/api/v1/auth/login", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(payload),
        });
        const data = (await resp.json()) as {
          ok?: boolean;
          error?: string;
          session?: PortalSession;
        };
        if (!resp.ok || !data.session) {
          setLoginError(data.error || "Sign-in failed.");
          return;
        }
        setSession(data.session);
        if (data.session.plan === "enterprise") {
          void loadOverview();
        }
      } catch {
        setLoginError("Unable to reach Helpy authentication endpoint.");
      } finally {
        setIsLoggingIn(false);
      }
    },
    [loadOverview]
  );

  const handleCustomLoginSubmit = (e: FormEvent) => {
    e.preventDefault();
    void performLogin({
      email: loginEmail,
      display_name: loginName.trim() || undefined,
      plan: loginPlan,
      trial: loginTrial,
    });
  };

  const handleStartPlanTrial = (planId: "pro" | "team" | "enterprise") => {
    setLoginPlan(planId);
    setLoginTrial(planId !== "enterprise");
    navigate("account", null);
  };

  const talkPct = Math.round((overview?.avg_talk_to_listen_ratio ?? 0) * 100);
  const actionPct = Math.round((overview?.action_completion_rate ?? 0) * 100);
  const followUpLabel =
    overview?.avg_speed_to_follow_up_seconds != null
      ? `${Math.round(overview.avg_speed_to_follow_up_seconds)}s`
      : "N/A";
  const maxTrackerHits = Math.max(
    1,
    ...(overview?.tracker_hits ?? []).map((h) => h.match_count)
  );

  return (
    <div className="helpy-portal-glow min-h-screen bg-stone-50 text-zinc-900 transition-colors dark:bg-zinc-950 dark:text-zinc-100">
      {/* Top Navigation Shell */}
      <header className="sticky top-0 z-30 border-b border-stone-200/80 bg-white/85 backdrop-blur-md dark:border-zinc-800/80 dark:bg-zinc-950/85">
        <div className="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-3 px-4 py-3 sm:px-6">
          <div className="flex items-center gap-3">
            <button
              type="button"
              onClick={() => navigate("pricing", null)}
              className="flex items-center gap-2.5 text-left"
            >
              <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-indigo-600 text-sm font-bold text-white shadow-sm shadow-indigo-500/25">
                H
              </div>
              <div>
                <div className="flex items-center gap-2">
                  <span className="text-sm font-semibold tracking-tight">{t.brand}</span>
                  <span className="rounded-full border border-emerald-500/30 bg-emerald-500/10 px-2 py-0.5 text-[10px] font-semibold uppercase tracking-wide text-emerald-700 dark:text-emerald-300">
                    v0.4 EU/ZDR
                  </span>
                </div>
                <p className="text-[11px] text-zinc-500 dark:text-zinc-400">
                  {t.brandTagline}
                </p>
              </div>
            </button>
          </div>

          {/* Primary 4-View Tabs */}
          <nav className="flex flex-wrap items-center gap-1 rounded-xl border border-stone-200 bg-stone-100/80 p-1 dark:border-zinc-800 dark:bg-zinc-900/90">
            {(
              [
                ["pricing", t.nav.pricing],
                ["dashboard", t.nav.dashboard],
                ["recaps", t.nav.recaps],
                ["account", t.nav.account],
              ] as const
            ).map(([tabKey, label]) => {
              const isActive = activeTab === tabKey;
              return (
                <button
                  key={tabKey}
                  type="button"
                  onClick={() =>
                    navigate(
                      tabKey,
                      tabKey === "recaps" ? selectedShareId || shares[0]?.share_id || null : null
                    )
                  }
                  className={`rounded-lg px-3 py-1.5 text-xs font-medium transition ${
                    isActive
                      ? "bg-white text-zinc-950 shadow-xs dark:bg-zinc-800 dark:text-zinc-100"
                      : "text-zinc-600 hover:text-zinc-900 dark:text-zinc-400 dark:hover:text-zinc-200"
                  }`}
                >
                  {label}
                </button>
              );
            })}
          </nav>

          {/* Language Switcher, Theme Toggle & Session Pill */}
          <div className="flex items-center gap-2">
            <div
              className="inline-flex items-center rounded-lg border border-stone-200 bg-white p-0.5 dark:border-zinc-800 dark:bg-zinc-900"
              role="group"
              aria-label={t.controls.language}
            >
              <button
                type="button"
                onClick={() => setLang("en")}
                className={`rounded-md px-2 py-1 text-[11px] font-semibold transition ${
                  lang === "en"
                    ? "bg-indigo-600 text-white"
                    : "text-zinc-500 hover:text-zinc-900 dark:text-zinc-400 dark:hover:text-zinc-100"
                }`}
              >
                EN
              </button>
              <button
                type="button"
                onClick={() => setLang("es")}
                className={`rounded-md px-2 py-1 text-[11px] font-semibold transition ${
                  lang === "es"
                    ? "bg-indigo-600 text-white"
                    : "text-zinc-500 hover:text-zinc-900 dark:text-zinc-400 dark:hover:text-zinc-100"
                }`}
              >
                ES
              </button>
            </div>

            <button
              type="button"
              onClick={() => setDarkMode((prev) => !prev)}
              aria-label={darkMode ? t.controls.themeLight : t.controls.themeDark}
              className="inline-flex h-8 w-8 items-center justify-center rounded-lg border border-stone-200 bg-white text-zinc-700 hover:bg-stone-100 dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800"
            >
              {darkMode ? <Sun className="h-4 w-4" /> : <Moon className="h-4 w-4" />}
            </button>

            <button
              type="button"
              onClick={() => navigate("account", null)}
              className="inline-flex items-center gap-1.5 rounded-lg border border-stone-200 bg-white px-2.5 py-1.5 text-xs font-medium text-zinc-700 hover:bg-stone-50 dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-200 dark:hover:bg-zinc-800"
            >
              <UserCheck className="h-3.5 w-3.5 text-indigo-400" />
              <span>{session ? session.display_name : t.controls.signedOut}</span>
              {session && (
                <span className="rounded bg-indigo-500/15 px-1.5 py-0.5 text-[10px] font-bold uppercase text-indigo-500 dark:text-indigo-300">
                  {session.plan}
                </span>
              )}
            </button>
          </div>
        </div>
      </header>

      <main className="mx-auto max-w-6xl px-4 py-8 sm:px-6">
        {/* VIEW 1: COMMERCIAL PLATFORM & PAID PRICING */}
        {activeTab === "pricing" && (
          <div className="space-y-8">
            <section className="rounded-3xl border border-stone-200 bg-white/90 p-7 shadow-sm dark:border-zinc-800 dark:bg-zinc-900/75 sm:p-10">
              <div className="max-w-3xl space-y-4">
                <div className="inline-flex items-center gap-2 rounded-full border border-indigo-500/30 bg-indigo-500/10 px-3 py-1 text-xs font-semibold text-indigo-600 dark:text-indigo-300">
                  <Sparkles className="h-3.5 w-3.5" />
                  <span>{t.pricing.eyebrow}</span>
                </div>
                <h1 className="text-3xl font-bold tracking-tight text-zinc-950 dark:text-zinc-50 sm:text-4xl">
                  {t.pricing.headline}
                </h1>
                <p className="text-base leading-relaxed text-zinc-600 dark:text-zinc-300">
                  {t.pricing.subheadline}
                </p>

                <div className="flex flex-wrap gap-2.5 pt-2">
                  <span className="inline-flex items-center gap-1.5 rounded-full border border-emerald-500/30 bg-emerald-500/10 px-3 py-1 text-xs font-medium text-emerald-700 dark:text-emerald-300">
                    <Cpu className="h-3.5 w-3.5" />
                    {t.pricing.badgeLocal}
                  </span>
                  <span className="inline-flex items-center gap-1.5 rounded-full border border-stone-200 bg-stone-100 px-3 py-1 text-xs font-medium text-zinc-700 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-200">
                    <Lock className="h-3.5 w-3.5 text-indigo-400" />
                    {t.pricing.badgeZeroBot}
                  </span>
                  <span className="inline-flex items-center gap-1.5 rounded-full border border-stone-200 bg-stone-100 px-3 py-1 text-xs font-medium text-zinc-700 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-200">
                    <ShieldCheck className="h-3.5 w-3.5 text-emerald-400" />
                    {t.pricing.badgePrivacy}
                  </span>
                </div>

                <div className="flex flex-wrap items-center gap-3 pt-2">
                  <button
                    type="button"
                    onClick={() => handleStartPlanTrial("pro")}
                    className="inline-flex items-center gap-2 rounded-xl bg-indigo-600 px-4 py-2.5 text-sm font-semibold text-white shadow-sm shadow-indigo-500/25 hover:bg-indigo-500"
                  >
                    <span>{t.pricing.trialCta}</span>
                    <ArrowRight className="h-4 w-4" />
                  </button>
                  <button
                    type="button"
                    onClick={() => navigate("dashboard", null)}
                    className="inline-flex items-center gap-2 rounded-xl border border-stone-300 bg-white px-4 py-2.5 text-sm font-medium text-zinc-800 hover:bg-stone-50 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-200 dark:hover:bg-zinc-800"
                  >
                    <Activity className="h-4 w-4 text-emerald-400" />
                    <span>{t.nav.dashboard}</span>
                  </button>
                </div>
              </div>
            </section>

            {/* 3 Paid Pricing Cards */}
            <section className="grid gap-5 md:grid-cols-3">
              {(pricing?.plans ?? []).map((plan) => {
                const isTeam = plan.id === "team";
                const isEnterprise = plan.id === "enterprise";
                const priceValue = plan.price_monthly_per_seat ?? plan.price_monthly ?? 0;
                const priceSuffix =
                  plan.id === "pro" ? t.pricing.perMonth : t.pricing.perSeatMonth;

                return (
                  <div
                    key={plan.id}
                    className={`flex flex-col justify-between rounded-2xl border p-6 shadow-xs transition ${
                      isTeam
                        ? "border-indigo-500/60 bg-white ring-1 ring-indigo-500/20 dark:border-indigo-500/50 dark:bg-zinc-900/95"
                        : "border-stone-200 bg-white dark:border-zinc-800 dark:bg-zinc-900/80"
                    }`}
                  >
                    <div>
                      <div className="flex items-center justify-between gap-2">
                        <h2 className="text-lg font-semibold text-zinc-950 dark:text-zinc-50">
                          {t.pricing.planNames[plan.id] || plan.name}
                        </h2>
                        <span className="rounded-full border border-emerald-500/30 bg-emerald-500/10 px-2.5 py-0.5 text-[11px] font-semibold text-emerald-700 dark:text-emerald-300">
                          {t.controls.trialBadge}
                        </span>
                      </div>

                      <div className="mt-4 flex items-baseline gap-1">
                        <span className="font-mono text-3xl font-bold tracking-tight text-zinc-950 dark:text-zinc-50">
                          ${priceValue}
                        </span>
                        <span className="text-xs font-medium text-zinc-500 dark:text-zinc-400">
                          {priceSuffix}
                        </span>
                      </div>

                      <div className="mt-1 min-h-5 text-xs text-zinc-500 dark:text-zinc-400">
                        {plan.min_seats ? t.pricing.minSeats : null}
                        {plan.annual_platform_fee ? t.pricing.annualPlatform : null}
                      </div>

                      <ul className="mt-5 space-y-2.5">
                        {plan.highlights.map((item) => (
                          <li
                            key={item}
                            className="flex items-start gap-2 text-xs leading-relaxed text-zinc-700 dark:text-zinc-300"
                          >
                            <CheckCircle2 className="mt-0.5 h-3.5 w-3.5 shrink-0 text-emerald-500" />
                            <span>{item}</span>
                          </li>
                        ))}
                      </ul>
                    </div>

                    <button
                      type="button"
                      onClick={() => handleStartPlanTrial(plan.id)}
                      className={`mt-6 w-full rounded-xl px-4 py-2.5 text-xs font-semibold transition ${
                        isTeam
                          ? "bg-indigo-600 text-white hover:bg-indigo-500"
                          : isEnterprise
                            ? "border border-emerald-500/40 bg-emerald-500/15 text-emerald-700 hover:bg-emerald-500/25 dark:text-emerald-300"
                            : "border border-stone-300 bg-stone-100 text-zinc-900 hover:bg-stone-200 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100 dark:hover:bg-zinc-700"
                      }`}
                    >
                      {isEnterprise ? t.pricing.enterpriseCta : t.pricing.selectPlan}
                    </button>
                  </div>
                );
              })}
            </section>

            <p className="text-center text-xs text-zinc-500 dark:text-zinc-400">
              {t.pricing.currencyNote}
            </p>
          </div>
        )}

        {/* VIEW 2: LIVE ENTERPRISE MANAGER DASHBOARD */}
        {activeTab === "dashboard" && (
          <div className="space-y-6">
            <section className="rounded-2xl border border-stone-200 bg-white p-5 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
              <div className="flex flex-wrap items-start justify-between gap-4">
                <div className="flex items-start gap-3.5">
                  <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl bg-emerald-500/15 text-emerald-500">
                    <Building2 className="h-5 w-5" />
                  </div>
                  <div>
                    <div className="flex flex-wrap items-center gap-2">
                      <h1 className="text-lg font-semibold tracking-tight">
                        {overview?.organization ?? "Acme Corp"} · {t.dashboard.title}
                      </h1>
                      <span className="rounded-full border border-indigo-500/30 bg-indigo-500/10 px-2.5 py-0.5 text-[11px] font-bold uppercase text-indigo-600 dark:text-indigo-300">
                        {(overview?.plan ?? "enterprise").toUpperCase()}
                      </span>
                    </div>
                    <div className="mt-2 inline-flex items-center gap-1.5 rounded-full border border-emerald-500/30 bg-emerald-500/10 px-3 py-1 text-xs font-medium text-emerald-700 dark:text-emerald-300">
                      <ShieldCheck className="h-3.5 w-3.5 shrink-0" />
                      <span>{overview?.privacy_tier ?? t.dashboard.privacyBanner}</span>
                    </div>
                  </div>
                </div>

                <button
                  type="button"
                  disabled={isSyncingOverview}
                  onClick={() => void loadOverview()}
                  className="inline-flex items-center gap-1.5 rounded-xl border border-stone-300 bg-white px-3.5 py-2 text-xs font-medium text-zinc-800 hover:bg-stone-50 disabled:opacity-50 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-200 dark:hover:bg-zinc-800"
                >
                  <RefreshCw
                    className={`h-3.5 w-3.5 ${isSyncingOverview ? "animate-spin" : ""}`}
                  />
                  <span>{isSyncingOverview ? t.dashboard.refreshing : t.dashboard.refresh}</span>
                </button>
              </div>
            </section>

            {/* 4 Manager KPI Cards */}
            <section className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
              <div className="rounded-2xl border border-stone-200 bg-white p-4 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
                <div className="flex items-center justify-between">
                  <span className="text-xs font-medium text-zinc-500 dark:text-zinc-400">
                    {t.dashboard.totalCalls}
                  </span>
                  <PhoneCall className="h-4 w-4 text-indigo-400" />
                </div>
                <p className="mt-2 font-mono text-2xl font-bold">
                  {overview?.total_meetings ?? 0}
                </p>
              </div>

              <div className="rounded-2xl border border-stone-200 bg-white p-4 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
                <div className="flex items-center justify-between">
                  <span className="text-xs font-medium text-zinc-500 dark:text-zinc-400">
                    {t.dashboard.totalMinutes}
                  </span>
                  <Clock className="h-4 w-4 text-emerald-400" />
                </div>
                <p className="mt-2 font-mono text-2xl font-bold">
                  {Math.round(overview?.total_call_minutes ?? 0)}m
                </p>
              </div>

              <div className="rounded-2xl border border-stone-200 bg-white p-4 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
                <div className="flex items-center justify-between">
                  <span className="text-xs font-medium text-zinc-500 dark:text-zinc-400">
                    {t.dashboard.talkRatio}
                  </span>
                  <Activity className="h-4 w-4 text-amber-400" />
                </div>
                <p className="mt-2 font-mono text-2xl font-bold">{talkPct}%</p>
                <div className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-stone-200 dark:bg-zinc-800">
                  <div
                    className="h-full rounded-full bg-indigo-500 transition-all"
                    style={{ width: `${Math.min(100, Math.max(4, talkPct))}%` }}
                  />
                </div>
                <p className="mt-1.5 text-[11px] text-zinc-500 dark:text-zinc-400">
                  {t.dashboard.talkTargetHint}
                </p>
              </div>

              <div className="rounded-2xl border border-stone-200 bg-white p-4 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
                <div className="flex items-center justify-between">
                  <span className="text-xs font-medium text-zinc-500 dark:text-zinc-400">
                    {t.dashboard.followUpSla}
                  </span>
                  <CheckCircle2 className="h-4 w-4 text-emerald-400" />
                </div>
                <p className="mt-2 font-mono text-2xl font-bold">{followUpLabel}</p>
                <p className="mt-1.5 text-[11px] text-zinc-500 dark:text-zinc-400">
                  {t.dashboard.actionRate}: {actionPct}%
                </p>
              </div>
            </section>

            {/* Seat Roster & Tracker Hit Rollups */}
            <section className="grid gap-5 lg:grid-cols-3">
              <div className="rounded-2xl border border-stone-200 bg-white p-5 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85 lg:col-span-2">
                <div className="mb-4 flex items-center justify-between gap-2">
                  <div>
                    <h2 className="flex items-center gap-2 text-sm font-semibold">
                      <Users className="h-4 w-4 text-indigo-400" />
                      <span>{t.dashboard.seatRosterTitle}</span>
                    </h2>
                    <p className="mt-0.5 text-xs text-zinc-500 dark:text-zinc-400">
                      {t.dashboard.seatRosterSubtitle}
                    </p>
                  </div>
                </div>

                {overview && overview.members.length > 0 ? (
                  <div className="overflow-x-auto">
                    <table className="w-full text-left text-xs">
                      <thead>
                        <tr className="border-b border-stone-200 text-zinc-500 dark:border-zinc-800 dark:text-zinc-400">
                          <th className="pb-2.5 font-medium">{t.dashboard.colMember}</th>
                          <th className="pb-2.5 font-medium">{t.dashboard.colCalls}</th>
                          <th className="pb-2.5 font-medium">{t.dashboard.colMinutes}</th>
                          <th className="pb-2.5 font-medium">{t.dashboard.colTalk}</th>
                          <th className="pb-2.5 font-medium">{t.dashboard.colCompletion}</th>
                          <th className="pb-2.5 font-medium">{t.dashboard.colFollowUp}</th>
                          <th className="pb-2.5 font-medium">{t.dashboard.colDispatches}</th>
                        </tr>
                      </thead>
                      <tbody className="divide-y divide-stone-100 dark:divide-zinc-800/80">
                        {overview.members.map((member) => (
                          <tr key={member.seat_id}>
                            <td className="py-3 pr-3">
                              <div className="font-medium text-zinc-900 dark:text-zinc-100">
                                {member.display_name}
                              </div>
                              <div className="text-[11px] text-zinc-500 dark:text-zinc-400">
                                {member.role_label} · {member.user_email}
                              </div>
                            </td>
                            <td className="py-3 pr-3 font-mono">{member.total_meetings}</td>
                            <td className="py-3 pr-3 font-mono">
                              {Math.round(member.total_call_minutes)}m
                            </td>
                            <td className="py-3 pr-3 font-mono">
                              {Math.round(member.avg_talk_to_listen_ratio * 100)}%
                            </td>
                            <td className="py-3 pr-3 font-mono text-emerald-600 dark:text-emerald-400">
                              {Math.round(member.action_completion_rate * 100)}%
                            </td>
                            <td className="py-3 pr-3 font-mono">
                              {member.avg_speed_to_follow_up_seconds != null
                                ? `${Math.round(member.avg_speed_to_follow_up_seconds)}s`
                                : "N/A"}
                            </td>
                            <td className="py-3 font-mono">{member.total_dispatches_sent}</td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                ) : (
                  <p className="text-xs text-zinc-500 dark:text-zinc-400">
                    {t.dashboard.emptySeats}
                  </p>
                )}
              </div>

              <div className="rounded-2xl border border-stone-200 bg-white p-5 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
                <h2 className="flex items-center gap-2 text-sm font-semibold">
                  <Tag className="h-4 w-4 text-emerald-400" />
                  <span>{t.dashboard.trackerTitle}</span>
                </h2>
                <p className="mt-0.5 text-xs text-zinc-500 dark:text-zinc-400">
                  {t.dashboard.trackerSubtitle}
                </p>

                <div className="mt-4 space-y-3">
                  {overview && overview.tracker_hits.length > 0 ? (
                    overview.tracker_hits.map((hit) => {
                      const pct = Math.round((hit.match_count / maxTrackerHits) * 100);
                      return (
                        <div key={hit.keyword} className="space-y-1">
                          <div className="flex items-center justify-between text-xs">
                            <span className="rounded-md bg-stone-100 px-2 py-0.5 font-medium text-zinc-800 dark:bg-zinc-800 dark:text-zinc-200">
                              #{hit.keyword}
                            </span>
                            <span className="font-mono font-semibold">{hit.match_count}</span>
                          </div>
                          <div className="h-1.5 w-full overflow-hidden rounded-full bg-stone-100 dark:bg-zinc-800">
                            <div
                              className="h-full rounded-full bg-emerald-500"
                              style={{ width: `${Math.max(8, pct)}%` }}
                            />
                          </div>
                        </div>
                      );
                    })
                  ) : (
                    <p className="text-xs text-zinc-500 dark:text-zinc-400">
                      {t.dashboard.noTrackers}
                    </p>
                  )}
                </div>
              </div>
            </section>
          </div>
        )}

        {/* VIEW 3: SHARED CLIENT RECAPS (/s/:id) */}
        {activeTab === "recaps" && (
          <div className="grid gap-6 lg:grid-cols-4">
            <aside className="space-y-3 rounded-2xl border border-stone-200 bg-white p-4 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85 lg:col-span-1">
              <div className="flex items-center justify-between">
                <h2 className="text-xs font-semibold uppercase tracking-wider text-zinc-500 dark:text-zinc-400">
                  {t.recaps.selectorTitle}
                </h2>
                <button
                  type="button"
                  onClick={() => void loadShares()}
                  aria-label={t.dashboard.refresh}
                  className="rounded-lg p-1 text-zinc-500 hover:bg-stone-100 dark:text-zinc-400 dark:hover:bg-zinc-800"
                >
                  <RefreshCw className="h-3.5 w-3.5" />
                </button>
              </div>
              <div className="space-y-1.5">
                {shares.map((item) => {
                  const isCurrent = activeRecap?.share_id === item.share_id && !recapMissing;
                  return (
                    <button
                      key={item.share_id}
                      type="button"
                      onClick={() => navigate("recaps", item.share_id)}
                      className={`w-full rounded-xl border p-3 text-left transition ${
                        isCurrent
                          ? "border-indigo-500/50 bg-indigo-500/10"
                          : "border-stone-200 hover:bg-stone-50 dark:border-zinc-800 dark:hover:bg-zinc-800/60"
                      }`}
                    >
                      <div className="line-clamp-2 text-xs font-semibold">{item.title}</div>
                      <div className="mt-1 flex items-center justify-between text-[11px] text-zinc-500 dark:text-zinc-400">
                        <span className="font-mono">{item.share_id}</span>
                        <span>{item.organization}</span>
                      </div>
                    </button>
                  );
                })}
                {shares.length === 0 && (
                  <p className="text-xs text-zinc-500 dark:text-zinc-400">
                    {t.recaps.selectPrompt}
                  </p>
                )}
              </div>
            </aside>

            <div className="space-y-5 lg:col-span-3">
              {recapMissing ? (
                <div className="rounded-2xl border border-amber-500/30 bg-amber-500/10 p-6">
                  <h2 className="text-base font-semibold">{t.recaps.notFoundTitle}</h2>
                  <p className="mt-1 text-xs text-zinc-700 dark:text-zinc-300">
                    {t.recaps.notFoundBody}
                  </p>
                </div>
              ) : activeRecap ? (
                <article className="space-y-6 rounded-2xl border border-stone-200 bg-white p-6 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
                  <div className="flex flex-wrap items-start justify-between gap-3 border-b border-stone-200 pb-5 dark:border-zinc-800">
                    <div className="space-y-2">
                      <div className="inline-flex items-center gap-1.5 rounded-full border border-emerald-500/30 bg-emerald-500/10 px-3 py-1 text-xs font-medium text-emerald-700 dark:text-emerald-300">
                        <ShieldCheck className="h-3.5 w-3.5" />
                        <span>{t.recaps.badge}</span>
                      </div>
                      <h1 className="text-2xl font-bold tracking-tight">{activeRecap.title}</h1>
                      <div className="flex flex-wrap items-center gap-3 text-xs text-zinc-500 dark:text-zinc-400">
                        <span>
                          {t.recaps.sharedBy}:{" "}
                          <strong className="text-zinc-800 dark:text-zinc-200">
                            {activeRecap.shared_by || "Helpy User"}
                          </strong>
                        </span>
                        <span>·</span>
                        <span>
                          {t.recaps.organization}:{" "}
                          <strong className="text-zinc-800 dark:text-zinc-200">
                            {activeRecap.organization || "Acme Corp"}
                          </strong>
                        </span>
                        <span>·</span>
                        <span>{formatDate(activeRecap.created_at, lang)}</span>
                      </div>
                    </div>

                    <div className="inline-flex items-center gap-1.5 rounded-lg border border-stone-200 bg-stone-50 px-2.5 py-1 font-mono text-[11px] text-zinc-600 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-300">
                      <Share2 className="h-3.5 w-3.5 text-indigo-400" />
                      <span>/s/{activeRecap.share_id}</span>
                    </div>
                  </div>

                  <section className="space-y-2">
                    <h2 className="flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-zinc-500 dark:text-zinc-400">
                      <FileText className="h-3.5 w-3.5 text-indigo-400" />
                      <span>{t.recaps.executiveSummary}</span>
                    </h2>
                    <p className="text-sm leading-relaxed text-zinc-800 dark:text-zinc-200">
                      {activeRecap.executive_summary}
                    </p>
                  </section>

                  {activeRecap.key_decisions.length > 0 && (
                    <section className="space-y-2.5">
                      <h2 className="text-xs font-semibold uppercase tracking-wider text-zinc-500 dark:text-zinc-400">
                        {t.recaps.keyDecisions}
                      </h2>
                      <ul className="space-y-2">
                        {activeRecap.key_decisions.map((decision, idx) => (
                          <li
                            key={`${idx}-${decision}`}
                            className="flex items-start gap-2.5 rounded-xl border border-stone-200 bg-stone-50/70 px-3.5 py-2.5 text-xs dark:border-zinc-800 dark:bg-zinc-950/60"
                          >
                            <CheckCircle2 className="mt-0.5 h-3.5 w-3.5 shrink-0 text-emerald-500" />
                            <span>{decision}</span>
                          </li>
                        ))}
                      </ul>
                    </section>
                  )}

                  {activeRecap.action_items.length > 0 && (
                    <section className="space-y-2.5">
                      <h2 className="text-xs font-semibold uppercase tracking-wider text-zinc-500 dark:text-zinc-400">
                        {t.recaps.actionItems}
                      </h2>
                      <div className="space-y-2">
                        {activeRecap.action_items.map((item, idx) => (
                          <div
                            key={`${idx}-${item.task}`}
                            className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-stone-200 bg-stone-50/70 px-3.5 py-2.5 text-xs dark:border-zinc-800 dark:bg-zinc-950/60"
                          >
                            <span className="font-medium text-zinc-900 dark:text-zinc-100">
                              {item.task}
                            </span>
                            <div className="flex items-center gap-2 text-[11px] text-zinc-500 dark:text-zinc-400">
                              {item.owner && (
                                <span className="rounded bg-stone-200/80 px-2 py-0.5 capitalize dark:bg-zinc-800">
                                  {t.recaps.ownerLabel}: {item.owner}
                                </span>
                              )}
                              {item.due_hint && (
                                <span className="rounded bg-stone-200/80 px-2 py-0.5 dark:bg-zinc-800">
                                  {t.recaps.dueLabel}: {item.due_hint}
                                </span>
                              )}
                              {item.priority && (
                                <span className="rounded bg-indigo-500/15 px-2 py-0.5 font-semibold uppercase text-indigo-500 dark:text-indigo-300">
                                  {item.priority}
                                </span>
                              )}
                            </div>
                          </div>
                        ))}
                      </div>
                    </section>
                  )}

                  {activeRecap.open_questions.length > 0 && (
                    <section className="space-y-2.5">
                      <h2 className="flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-zinc-500 dark:text-zinc-400">
                        <HelpCircle className="h-3.5 w-3.5 text-amber-400" />
                        <span>{t.recaps.openQuestions}</span>
                      </h2>
                      <ul className="space-y-1.5">
                        {activeRecap.open_questions.map((q, idx) => (
                          <li
                            key={`${idx}-${q}`}
                            className="rounded-xl border border-stone-200 bg-stone-50/70 px-3.5 py-2 text-xs dark:border-zinc-800 dark:bg-zinc-950/60"
                          >
                            {q}
                          </li>
                        ))}
                      </ul>
                    </section>
                  )}
                </article>
              ) : null}

              {/* Trial CTA Footer */}
              <div className="flex flex-wrap items-center justify-between gap-4 rounded-2xl border border-indigo-500/30 bg-indigo-500/10 p-5">
                <div>
                  <h3 className="text-sm font-semibold text-zinc-950 dark:text-zinc-50">
                    {t.recaps.ctaTitle}
                  </h3>
                  <p className="mt-0.5 text-xs text-zinc-700 dark:text-zinc-300">
                    {t.recaps.ctaBody}
                  </p>
                </div>
                <button
                  type="button"
                  onClick={() => handleStartPlanTrial("pro")}
                  className="inline-flex items-center gap-1.5 rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500"
                >
                  <span>{t.recaps.ctaButton}</span>
                  <ExternalLink className="h-3.5 w-3.5" />
                </button>
              </div>
            </div>
          </div>
        )}

        {/* VIEW 4: PORTAL ACCOUNT / ROLE SWITCHER */}
        {activeTab === "account" && (
          <div className="space-y-6">
            <section className="rounded-2xl border border-stone-200 bg-white p-6 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
              <h1 className="text-xl font-bold tracking-tight">{t.account.title}</h1>
              <p className="mt-1 text-xs text-zinc-500 dark:text-zinc-400">
                {t.account.subtitle}
              </p>

              <div className="mt-5 grid gap-4 md:grid-cols-2">
                <div className="rounded-2xl border border-stone-200 bg-stone-50/70 p-4 dark:border-zinc-800 dark:bg-zinc-950/70">
                  <div className="flex items-center justify-between">
                    <h2 className="text-sm font-semibold">{t.account.proPersonaTitle}</h2>
                    <span className="rounded-full bg-indigo-500/15 px-2 py-0.5 text-[10px] font-bold uppercase text-indigo-500 dark:text-indigo-300">
                      PRO · $24
                    </span>
                  </div>
                  <p className="mt-1.5 text-xs text-zinc-600 dark:text-zinc-400">
                    {t.account.proPersonaDesc}
                  </p>
                  <button
                    type="button"
                    disabled={isLoggingIn}
                    onClick={() =>
                      void performLogin({
                        email: "pro@helpy.ai",
                        display_name: "Alex Rivera",
                        plan: "pro",
                        trial: true,
                        organization: "Helpy Pro Workspace",
                      })
                    }
                    className="mt-4 rounded-xl bg-indigo-600 px-3.5 py-2 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-50"
                  >
                    {t.account.switchPro}
                  </button>
                </div>

                <div className="rounded-2xl border border-stone-200 bg-stone-50/70 p-4 dark:border-zinc-800 dark:bg-zinc-950/70">
                  <div className="flex items-center justify-between">
                    <h2 className="text-sm font-semibold">{t.account.adminPersonaTitle}</h2>
                    <span className="rounded-full bg-emerald-500/15 px-2 py-0.5 text-[10px] font-bold uppercase text-emerald-600 dark:text-emerald-300">
                      ENTERPRISE · $89
                    </span>
                  </div>
                  <p className="mt-1.5 text-xs text-zinc-600 dark:text-zinc-400">
                    {t.account.adminPersonaDesc}
                  </p>
                  <button
                    type="button"
                    disabled={isLoggingIn}
                    onClick={() =>
                      void performLogin({
                        email: "admin@acme-corp.io",
                        display_name: "Morgan Vance",
                        plan: "enterprise",
                        trial: false,
                        organization: "Acme Corp",
                      })
                    }
                    className="mt-4 rounded-xl bg-emerald-600 px-3.5 py-2 text-xs font-semibold text-white hover:bg-emerald-500 disabled:opacity-50"
                  >
                    {t.account.switchAdmin}
                  </button>
                </div>
              </div>
            </section>

            <section className="grid gap-6 md:grid-cols-2">
              <form
                onSubmit={handleCustomLoginSubmit}
                className="space-y-4 rounded-2xl border border-stone-200 bg-white p-6 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85"
              >
                <h2 className="text-sm font-semibold">{t.account.customFormTitle}</h2>

                {loginError && (
                  <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-xs text-rose-600 dark:text-rose-300">
                    {loginError}
                  </div>
                )}

                <div>
                  <label className="mb-1 block text-xs font-medium text-zinc-600 dark:text-zinc-300">
                    {t.account.emailLabel}
                  </label>
                  <input
                    type="email"
                    required
                    value={loginEmail}
                    onChange={(e) => setLoginEmail(e.target.value)}
                    placeholder={t.account.emailPlaceholder}
                    className="w-full rounded-xl border border-stone-300 bg-white px-3 py-2 text-xs outline-none focus:border-indigo-500 dark:border-zinc-700 dark:bg-zinc-950"
                  />
                </div>

                <div>
                  <label className="mb-1 block text-xs font-medium text-zinc-600 dark:text-zinc-300">
                    {t.account.nameLabel}
                  </label>
                  <input
                    type="text"
                    value={loginName}
                    onChange={(e) => setLoginName(e.target.value)}
                    placeholder={t.account.namePlaceholder}
                    className="w-full rounded-xl border border-stone-300 bg-white px-3 py-2 text-xs outline-none focus:border-indigo-500 dark:border-zinc-700 dark:bg-zinc-950"
                  />
                </div>

                <div>
                  <label className="mb-1 block text-xs font-medium text-zinc-600 dark:text-zinc-300">
                    {t.account.planLabel}
                  </label>
                  <select
                    value={loginPlan}
                    onChange={(e) =>
                      setLoginPlan(e.target.value as "pro" | "team" | "enterprise")
                    }
                    className="w-full rounded-xl border border-stone-300 bg-white px-3 py-2 text-xs outline-none focus:border-indigo-500 dark:border-zinc-700 dark:bg-zinc-950"
                  >
                    <option value="pro">Pro ($24/mo)</option>
                    <option value="team">Team ($49/seat/mo)</option>
                    <option value="enterprise">Enterprise ($89/seat/mo)</option>
                  </select>
                </div>

                <label className="flex items-center gap-2 text-xs text-zinc-700 dark:text-zinc-300">
                  <input
                    type="checkbox"
                    checked={loginTrial}
                    onChange={(e) => setLoginTrial(e.target.checked)}
                    className="rounded border-stone-300 dark:border-zinc-700"
                  />
                  <span>{t.account.trialCheckbox}</span>
                </label>

                <button
                  type="submit"
                  disabled={isLoggingIn}
                  className="inline-flex items-center gap-2 rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-50"
                >
                  <Globe className="h-3.5 w-3.5" />
                  <span>{t.account.submitLogin}</span>
                </button>
              </form>

              <div className="flex flex-col justify-between rounded-2xl border border-stone-200 bg-white p-6 shadow-xs dark:border-zinc-800 dark:bg-zinc-900/85">
                <div>
                  <h2 className="text-sm font-semibold">{t.account.activeSessionTitle}</h2>
                  {session ? (
                    <dl className="mt-4 space-y-3 text-xs">
                      <div className="flex justify-between border-b border-stone-100 pb-2 dark:border-zinc-800">
                        <dt className="text-zinc-500 dark:text-zinc-400">{t.account.sessionUser}</dt>
                        <dd className="font-medium">
                          {session.display_name} ({session.email})
                        </dd>
                      </div>
                      <div className="flex justify-between border-b border-stone-100 pb-2 dark:border-zinc-800">
                        <dt className="text-zinc-500 dark:text-zinc-400">{t.account.sessionOrg}</dt>
                        <dd className="font-medium">{session.organization}</dd>
                      </div>
                      <div className="flex justify-between border-b border-stone-100 pb-2 dark:border-zinc-800">
                        <dt className="text-zinc-500 dark:text-zinc-400">{t.account.sessionPlan}</dt>
                        <dd className="font-semibold uppercase">
                          {session.plan} · {session.role}
                        </dd>
                      </div>
                      <div className="flex justify-between border-b border-stone-100 pb-2 dark:border-zinc-800">
                        <dt className="text-zinc-500 dark:text-zinc-400">
                          {t.account.sessionStatus}
                        </dt>
                        <dd className="font-medium text-emerald-600 dark:text-emerald-400">
                          {session.subscription_status === "trialing"
                            ? `${t.controls.trialBadge} (${session.trial_days_remaining ?? 14}d)`
                            : t.controls.activeBadge}
                        </dd>
                      </div>
                      <div className="flex justify-between">
                        <dt className="text-zinc-500 dark:text-zinc-400">
                          {t.account.sessionSeats}
                        </dt>
                        <dd className="font-mono">{session.seats_licensed}</dd>
                      </div>
                    </dl>
                  ) : (
                    <p className="mt-4 text-xs text-zinc-500 dark:text-zinc-400">
                      {t.account.noSession}
                    </p>
                  )}
                </div>

                {session && (
                  <button
                    type="button"
                    onClick={() => setSession(null)}
                    className="mt-6 inline-flex items-center justify-center gap-1.5 rounded-xl border border-stone-300 px-3.5 py-2 text-xs font-medium text-zinc-700 hover:bg-stone-50 dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-zinc-800"
                  >
                    <LogOut className="h-3.5 w-3.5" />
                    <span>{t.account.signOut}</span>
                  </button>
                )}
              </div>
            </section>
          </div>
        )}
      </main>
    </div>
  );
}
