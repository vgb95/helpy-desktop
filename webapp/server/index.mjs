import crypto from "node:crypto";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const REPO_ROOT = path.resolve(__dirname, "..", "..");
const DEFAULT_DIST_DIR = path.resolve(REPO_ROOT, "webapp", "dist");
const DEFAULT_DATA_DIR = path.resolve(REPO_ROOT, "webapp", ".data");

const PRIVACY_TIER_LABEL =
  "Tier 1 · Edge Metrics Only (No Raw Audio/Transcripts Synced)";

const FORBIDDEN_PRIVACY_KEYS = new Set([
  "transcript",
  "transcript_segments",
  "manual_notes",
  "raw_audio",
]);

const MIME_TYPES = {
  ".html": "text/html; charset=utf-8",
  ".js": "application/javascript; charset=utf-8",
  ".mjs": "application/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".jpeg": "image/jpeg",
  ".ico": "image/x-icon",
  ".woff2": "font/woff2",
  ".txt": "text/plain; charset=utf-8",
};

const PRICING_CATALOG = {
  currency: "USD",
  trial_days: 14,
  zero_free_tier: true,
  eu_zdr_bundled_local: true,
  plans: [
    {
      id: "pro",
      name: "Pro",
      price_monthly: 24,
      billing_unit: "month",
      trial_days: 14,
      bundled_local_engine: true,
      eu_zdr_compliant: true,
      highlights: [
        "Bundled EU/ZDR local whisper.cpp + llama-server runtime (zero Ollama setup)",
        "Unlimited dual-channel call capture without bots",
        "Structured summaries, EN/ES localization, and action checklists",
        "14-day full commercial trial included",
      ],
    },
    {
      id: "team",
      name: "Team",
      price_monthly_per_seat: 49,
      price_monthly: 49,
      min_seats: 3,
      billing_unit: "seat/month",
      trial_days: 14,
      bundled_local_engine: true,
      eu_zdr_compliant: true,
      highlights: [
        "Everything in Pro plus shared CRM, Slack, Notion, and Linear connectors",
        "Tier 1 Edge Telemetry sync to the Team Manager Dashboard",
        "Shared client recap links (/s/:id) without raw audio or transcripts",
        "Priority workspace onboarding and tracker keyword rollups",
      ],
    },
    {
      id: "enterprise",
      name: "Enterprise",
      price_monthly_per_seat: 89,
      price_monthly: 89,
      annual_platform_fee: true,
      billing_unit: "seat/month",
      trial_days: 14,
      bundled_local_engine: true,
      eu_zdr_compliant: true,
      highlights: [
        "EU Zero-Data-Retention compliance guarantees with on-device audio isolation",
        "SAML SSO, SCIM provisioning, and dedicated multi-seat governance",
        "Executive Edge Telemetry console with follow-up SLA monitoring",
        "Dedicated solutions engineering and annual platform SLA",
      ],
    },
  ],
};

function createSeedStore() {
  const nowSec = Math.floor(Date.now() / 1000);
  return {
    schema_version: 1,
    organization: "Acme Corp",
    plan: "enterprise",
    hmac_secret: crypto.randomBytes(32).toString("hex"),
    updated_at: nowSec,
    members: [
      {
        seat_id: "seat-01",
        user_email: "morgan.vance@acme-corp.io",
        display_name: "Morgan Vance",
        role_label: "VP Revenue Ops · Seat 1",
        plan: "enterprise",
        total_meetings: 14,
        total_call_minutes: 418.5,
        avg_talk_to_listen_ratio: 0.42,
        action_completion_rate: 0.89,
        avg_speed_to_follow_up_seconds: 145,
        total_dispatches_sent: 12,
        tracker_keyword_counts: [
          { keyword: "pricing", match_count: 6 },
          { keyword: "security", match_count: 5 },
          { keyword: "competitor", match_count: 3 },
          { keyword: "timeline", match_count: 7 },
        ],
        last_synced_at: nowSec - 1800,
      },
      {
        seat_id: "seat-02",
        user_email: "elena.rostova@acme-corp.io",
        display_name: "Elena Rostova",
        role_label: "Enterprise AE · Seat 2",
        plan: "enterprise",
        total_meetings: 11,
        total_call_minutes: 334.0,
        avg_talk_to_listen_ratio: 0.46,
        action_completion_rate: 0.84,
        avg_speed_to_follow_up_seconds: 188,
        total_dispatches_sent: 9,
        tracker_keyword_counts: [
          { keyword: "pricing", match_count: 5 },
          { keyword: "security", match_count: 4 },
          { keyword: "competitor", match_count: 2 },
          { keyword: "timeline", match_count: 4 },
        ],
        last_synced_at: nowSec - 3600,
      },
      {
        seat_id: "seat-03",
        user_email: "marcus.chen@acme-corp.io",
        display_name: "Marcus Chen",
        role_label: "Solutions Lead · Seat 3",
        plan: "enterprise",
        total_meetings: 9,
        total_call_minutes: 289.5,
        avg_talk_to_listen_ratio: 0.39,
        action_completion_rate: 0.92,
        avg_speed_to_follow_up_seconds: 112,
        total_dispatches_sent: 9,
        tracker_keyword_counts: [
          { keyword: "pricing", match_count: 3 },
          { keyword: "security", match_count: 8 },
          { keyword: "competitor", match_count: 1 },
          { keyword: "timeline", match_count: 5 },
        ],
        last_synced_at: nowSec - 5400,
      },
    ],
    shares: {
      "shr-acme-pilot": {
        share_id: "shr-acme-pilot",
        title: "Acme Corp Enterprise Pilot & Security Review",
        language: "en",
        executive_summary:
          "Reviewed Acme Corp's 40-seat Enterprise rollout. Security confirmed that Helpy keeps raw audio and transcripts strictly on-device while syncing only Tier 1 aggregate telemetry.",
        key_decisions: [
          "Adopt bundled EU/ZDR local runtime across 40 macOS revenue seats",
          "Enable Tier 1 Edge Telemetry for manager SLA visibility without cloud transcripts",
          "Target pilot sign-off ahead of Q2 security audit",
        ],
        action_items: [
          {
            task: "Deliver Enterprise DPA and EU/ZDR architecture brief to CISO",
            owner: "me",
            due_hint: "Thursday",
            priority: "high",
          },
          {
            task: "Provision 40 Enterprise seats with SSO domain verification",
            owner: "other",
            due_hint: "Next Tuesday",
            priority: "medium",
          },
        ],
        open_questions: [
          "Confirm preferred CRM webhook region for automated post-call dispatch",
        ],
        shared_by: "Morgan Vance",
        organization: "Acme Corp",
        created_at: nowSec - 7200,
      },
    },
  };
}

export function findForbiddenPrivacyKey(value) {
  if (Array.isArray(value)) {
    for (const item of value) {
      const match = findForbiddenPrivacyKey(item);
      if (match) return match;
    }
    return null;
  }
  if (value && typeof value === "object") {
    for (const [key, nested] of Object.entries(value)) {
      if (FORBIDDEN_PRIVACY_KEYS.has(key.toLowerCase())) {
        return key;
      }
      const nestedMatch = findForbiddenPrivacyKey(nested);
      if (nestedMatch) return nestedMatch;
    }
  }
  return null;
}

function roundTo(val, digits = 2) {
  const factor = 10 ** digits;
  return Math.round(val * factor) / factor;
}

function normalizeTrackerList(rawList) {
  if (!Array.isArray(rawList)) return [];
  const counts = new Map();
  for (const item of rawList) {
    if (!item || typeof item !== "object") continue;
    const keyword = String(item.keyword ?? "").trim();
    if (!keyword) continue;
    const count = Number(item.match_count ?? item.count ?? 0);
    if (!Number.isFinite(count) || count < 0) continue;
    counts.set(keyword, (counts.get(keyword) ?? 0) + Math.round(count));
  }
  return Array.from(counts.entries()).map(([keyword, match_count]) => ({
    keyword,
    match_count,
  }));
}

export function computeTeamOverview(store) {
  const members = Array.isArray(store.members) ? store.members : [];
  let totalMeetings = 0;
  let totalCallMinutes = 0;
  let weightedTalkSum = 0;
  let weightedActionSum = 0;
  let meetingWeightSum = 0;
  let followUpSum = 0;
  let followUpCount = 0;
  const trackerTotals = new Map();

  for (const member of members) {
    const meetings = Math.max(0, Number(member.total_meetings ?? 0));
    const minutes = Math.max(0, Number(member.total_call_minutes ?? 0));
    const ratio = Number(member.avg_talk_to_listen_ratio ?? 0);
    const completion = Number(member.action_completion_rate ?? 0);

    totalMeetings += meetings;
    totalCallMinutes += minutes;

    const weight = meetings > 0 ? meetings : 1;
    if (meetings > 0 || ratio > 0 || completion > 0) {
      weightedTalkSum += ratio * weight;
      weightedActionSum += completion * weight;
      meetingWeightSum += weight;
    }

    if (
      member.avg_speed_to_follow_up_seconds !== null &&
      member.avg_speed_to_follow_up_seconds !== undefined &&
      Number.isFinite(Number(member.avg_speed_to_follow_up_seconds))
    ) {
      followUpSum += Number(member.avg_speed_to_follow_up_seconds);
      followUpCount += 1;
    }

    for (const hit of normalizeTrackerList(member.tracker_keyword_counts)) {
      trackerTotals.set(
        hit.keyword,
        (trackerTotals.get(hit.keyword) ?? 0) + hit.match_count
      );
    }
  }

  const trackerHits = Array.from(trackerTotals.entries())
    .map(([keyword, match_count]) => ({ keyword, match_count }))
    .sort((a, b) => b.match_count - a.match_count || a.keyword.localeCompare(b.keyword));

  return {
    organization: store.organization || "Acme Corp",
    plan: store.plan || "enterprise",
    privacy_tier: PRIVACY_TIER_LABEL,
    total_meetings: totalMeetings,
    total_call_minutes: roundTo(totalCallMinutes, 1),
    avg_talk_to_listen_ratio:
      meetingWeightSum > 0 ? roundTo(weightedTalkSum / meetingWeightSum, 3) : 0,
    action_completion_rate:
      meetingWeightSum > 0 ? roundTo(weightedActionSum / meetingWeightSum, 3) : 0,
    avg_speed_to_follow_up_seconds:
      followUpCount > 0 ? roundTo(followUpSum / followUpCount, 1) : null,
    members: members.map((m) => ({
      seat_id: m.seat_id,
      user_email: m.user_email,
      display_name: m.display_name,
      role_label: m.role_label,
      plan: m.plan,
      total_meetings: m.total_meetings,
      total_call_minutes: roundTo(Number(m.total_call_minutes ?? 0), 1),
      avg_talk_to_listen_ratio: roundTo(Number(m.avg_talk_to_listen_ratio ?? 0), 3),
      action_completion_rate: roundTo(Number(m.action_completion_rate ?? 0), 3),
      avg_speed_to_follow_up_seconds:
        m.avg_speed_to_follow_up_seconds ?? null,
      total_dispatches_sent: Number(m.total_dispatches_sent ?? 0),
      tracker_keyword_counts: normalizeTrackerList(m.tracker_keyword_counts),
      last_synced_at: m.last_synced_at,
    })),
    tracker_hits: trackerHits,
    updated_at: store.updated_at || Math.floor(Date.now() / 1000),
  };
}

function loadOrInitStore(storePath) {
  fs.mkdirSync(path.dirname(storePath), { recursive: true });
  if (fs.existsSync(storePath)) {
    try {
      const raw = fs.readFileSync(storePath, "utf8");
      const parsed = JSON.parse(raw);
      if (parsed && typeof parsed === "object" && Array.isArray(parsed.members)) {
        if (!parsed.hmac_secret) {
          parsed.hmac_secret = crypto.randomBytes(32).toString("hex");
        }
        if (!parsed.shares || typeof parsed.shares !== "object") {
          parsed.shares = {};
        }
        return parsed;
      }
    } catch {
      // Fall back to fresh seed store if corrupted
    }
  }
  const seeded = createSeedStore();
  persistStore(storePath, seeded);
  return seeded;
}

function persistStore(storePath, store) {
  fs.mkdirSync(path.dirname(storePath), { recursive: true });
  const tmpPath = `${storePath}.${process.pid}.tmp`;
  fs.writeFileSync(tmpPath, JSON.stringify(store, null, 2), "utf8");
  fs.renameSync(tmpPath, storePath);
}

function validateEmail(raw) {
  if (typeof raw !== "string") return null;
  const trimmed = raw.trim().toLowerCase();
  if (!trimmed || trimmed.length > 254 || /\s/.test(trimmed)) return null;
  const parts = trimmed.split("@");
  if (parts.length !== 2) return null;
  const [local, domain] = parts;
  if (!local || !domain || !domain.includes(".") || domain.startsWith(".") || domain.endsWith(".")) {
    return null;
  }
  return trimmed;
}

function deriveNameFromEmail(email) {
  const local = email.split("@")[0] || "member";
  return local
    .split(/[._-]+/)
    .filter(Boolean)
    .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
    .join(" ") || "Helpy Member";
}

function deriveOrgFromEmail(email) {
  const domain = (email.split("@")[1] || "workspace.local").split(".")[0] || "Workspace";
  return `${domain.charAt(0).toUpperCase() + domain.slice(1)} Workspace`;
}

function signSessionToken(secret, sessionPayload) {
  const header = Buffer.from(JSON.stringify({ alg: "HS256", typ: "JWT" })).toString("base64url");
  const body = Buffer.from(JSON.stringify(sessionPayload)).toString("base64url");
  const signature = crypto
    .createHmac("sha256", secret)
    .update(`${header}.${body}`)
    .digest("base64url");
  return `${header}.${body}.${signature}`;
}

function readJsonBody(req, maxBytes = 1024 * 1024) {
  return new Promise((resolve, reject) => {
    const chunks = [];
    let total = 0;
    req.on("data", (chunk) => {
      total += chunk.length;
      if (total > maxBytes) {
        reject(Object.assign(new Error("Request payload too large"), { statusCode: 413 }));
        req.destroy();
        return;
      }
      chunks.push(chunk);
    });
    req.on("end", () => {
      const raw = Buffer.concat(chunks).toString("utf8").trim();
      if (!raw) {
        resolve({});
        return;
      }
      try {
        resolve(JSON.parse(raw));
      } catch {
        reject(Object.assign(new Error("Malformed JSON payload"), { statusCode: 400 }));
      }
    });
    req.on("error", (err) => reject(err));
  });
}

function setCorsHeaders(res) {
  res.setHeader("Access-Control-Allow-Origin", "*");
  res.setHeader("Access-Control-Allow-Methods", "GET, POST, OPTIONS");
  res.setHeader("Access-Control-Allow-Headers", "Content-Type, Authorization");
}

function sendJson(res, statusCode, data) {
  setCorsHeaders(res);
  const body = JSON.stringify(data);
  res.writeHead(statusCode, {
    "Content-Type": "application/json; charset=utf-8",
    "Cache-Control": "no-store",
  });
  res.end(body);
}

function getBaseOrigin(req, fallbackPort) {
  const host = typeof req.headers.host === "string" && req.headers.host.trim()
    ? req.headers.host.trim()
    : `127.0.0.1:${fallbackPort}`;
  const proto = req.headers["x-forwarded-proto"] === "https" ? "https" : "http";
  return `${proto}://${host}`;
}

function serveStaticSpa(req, res, pathname, distDir) {
  setCorsHeaders(res);
  if (!fs.existsSync(distDir)) {
    sendJson(res, 503, {
      ok: false,
      error: "Web app bundle not built yet. Run npm run webapp:build first.",
    });
    return;
  }

  const normalizedPath = pathname === "/" ? "/index.html" : pathname;
  const candidate = path.resolve(distDir, `.${normalizedPath}`);
  if (candidate.startsWith(distDir + path.sep) && fs.existsSync(candidate) && fs.statSync(candidate).isFile()) {
    const ext = path.extname(candidate).toLowerCase();
    const mime = MIME_TYPES[ext] || "application/octet-stream";
    res.writeHead(200, { "Content-Type": mime });
    fs.createReadStream(candidate).pipe(res);
    return;
  }

  const indexPath = path.join(distDir, "index.html");
  if (fs.existsSync(indexPath)) {
    res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
    fs.createReadStream(indexPath).pipe(res);
    return;
  }

  sendJson(res, 404, { ok: false, error: "SPA index.html not found" });
}

export function createAppHandler(options = {}) {
  const dataDir = path.resolve(
    options.dataDir || process.env.HELPY_WEBAPP_DATA_DIR || DEFAULT_DATA_DIR
  );
  const distDir = path.resolve(
    options.distDir || process.env.HELPY_WEBAPP_DIST_DIR || DEFAULT_DIST_DIR
  );
  const portHint = Number(options.port || process.env.PORT || 8787);
  const startedAtMs = Date.now();
  const storePath = path.join(dataDir, "store.json");
  const store = loadOrInitStore(storePath);

  return async function handleRequest(req, res) {
    const reqStart = Date.now();
    const method = (req.method || "GET").toUpperCase();
    const parsedUrl = new URL(req.url || "/", `http://127.0.0.1:${portHint}`);
    const pathname = parsedUrl.pathname;

    res.on("finish", () => {
      const logEntry = {
        ts: new Date().toISOString(),
        level: "info",
        method,
        path: pathname,
        status: res.statusCode,
        duration_ms: Date.now() - reqStart,
        auth: req.headers.authorization ? "[REDACTED]" : undefined,
      };
      process.stdout.write(`${JSON.stringify(logEntry)}\n`);
    });

    if (method === "OPTIONS") {
      setCorsHeaders(res);
      res.writeHead(204);
      res.end();
      return;
    }

    try {
      if (method === "GET" && pathname === "/health") {
        sendJson(res, 200, {
          ok: true,
          service: "helpy-webapp",
          version: "0.4.0",
          uptime_ms: Date.now() - startedAtMs,
        });
        return;
      }

      if (method === "GET" && pathname === "/api/v1/pricing") {
        sendJson(res, 200, PRICING_CATALOG);
        return;
      }

      if (method === "POST" && pathname === "/api/v1/auth/login") {
        const body = await readJsonBody(req);
        const email = validateEmail(body.email);
        if (!email) {
          sendJson(res, 400, {
            ok: false,
            error: "Valid commercial email address is required.",
          });
          return;
        }

        const rawPlan = String(body.plan ?? "pro").trim().toLowerCase();
        if (!["pro", "team", "enterprise"].includes(rawPlan)) {
          sendJson(res, 400, {
            ok: false,
            error: "Unsupported plan. Choose pro, team, or enterprise (no free tier).",
          });
          return;
        }

        const isTrial =
          body.trial !== undefined ? Boolean(body.trial) : rawPlan !== "enterprise";
        const role =
          rawPlan === "enterprise" || body.role === "admin"
            ? "admin"
            : rawPlan === "team" || body.role === "manager"
              ? "manager"
              : "member";
        const displayName =
          typeof body.display_name === "string" && body.display_name.trim()
            ? body.display_name.trim()
            : deriveNameFromEmail(email);
        const organization =
          typeof body.organization === "string" && body.organization.trim()
            ? body.organization.trim()
            : rawPlan === "enterprise"
              ? store.organization || "Acme Corp"
              : deriveOrgFromEmail(email);
        const nowSec = Math.floor(Date.now() / 1000);
        const seatsLicensed =
          rawPlan === "enterprise" ? 25 : rawPlan === "team" ? 5 : 1;

        const session = {
          user_id: `usr-${crypto.createHash("sha256").update(email).digest("hex").slice(0, 12)}`,
          email,
          display_name: displayName,
          organization,
          plan: rawPlan,
          role,
          subscription_status: isTrial ? "trialing" : "active",
          trial_days_remaining: isTrial ? 14 : null,
          seats_licensed: seatsLicensed,
          issued_at: nowSec,
        };

        const token = signSessionToken(store.hmac_secret, {
          sub: session.user_id,
          email: session.email,
          plan: session.plan,
          role: session.role,
          iat: nowSec,
          exp: nowSec + 86400 * 7,
        });

        sendJson(res, 200, { ok: true, token, session });
        return;
      }

      if (method === "POST" && pathname === "/api/v1/telemetry/ingest") {
        const body = await readJsonBody(req);
        if (!body || typeof body !== "object" || Array.isArray(body)) {
          sendJson(res, 400, {
            ok: false,
            error: "Telemetry payload must be a JSON object.",
          });
          return;
        }

        const forbiddenKey = findForbiddenPrivacyKey(body);
        if (forbiddenKey) {
          sendJson(res, 422, {
            ok: false,
            error: `Tier 1 Edge Telemetry rejected forbidden field '${forbiddenKey}'. Raw audio, transcripts, and manual notes must stay local.`,
            rejected_field: forbiddenKey,
          });
          return;
        }

        const telemetry =
          body.telemetry && typeof body.telemetry === "object" && !Array.isArray(body.telemetry)
            ? body.telemetry
            : body;

        const nowSec = Math.floor(Date.now() / 1000);
        const orgName = String(
          body.org_name ?? body.organization ?? store.organization ?? "Acme Corp"
        ).trim();
        if (orgName) {
          store.organization = orgName;
        }
        if (typeof body.plan === "string" && ["pro", "team", "enterprise"].includes(body.plan.toLowerCase())) {
          store.plan = body.plan.toLowerCase();
        }

        const rawEmail = String(
          body.user_email ?? body.email ?? "edge-seat@local"
        ).trim().toLowerCase();
        const displayName = String(
          body.user_display_name ?? body.display_name ?? deriveNameFromEmail(rawEmail)
        ).trim();
        const seatId = String(
          body.seat_id ??
            `seat-${crypto.createHash("sha256").update(rawEmail || displayName).digest("hex").slice(0, 8)}`
        ).trim();

        const totalMeetings = Math.max(0, Math.round(Number(telemetry.total_meetings ?? 0)));
        const totalCallMinutes = Math.max(0, Number(telemetry.total_call_minutes ?? 0));
        const talkRatio = Math.min(1, Math.max(0, Number(telemetry.avg_talk_to_listen_ratio ?? 0)));
        const actionRate = Math.min(1, Math.max(0, Number(telemetry.action_completion_rate ?? 0)));
        const followUpSeconds =
          telemetry.avg_speed_to_follow_up_seconds === null ||
          telemetry.avg_speed_to_follow_up_seconds === undefined
            ? null
            : Math.max(0, Number(telemetry.avg_speed_to_follow_up_seconds));
        const dispatchesSent = Math.max(0, Math.round(Number(telemetry.total_dispatches_sent ?? 0)));
        const trackerCounts = normalizeTrackerList(
          telemetry.tracker_keyword_counts ?? telemetry.tracker_hits
        );

        const nextSeat = {
          seat_id: seatId,
          user_email: rawEmail,
          display_name: displayName || "Desktop Seat",
          role_label: String(body.role_label ?? "Desktop Edge Sync"),
          plan: String(body.plan ?? store.plan ?? "enterprise").toLowerCase(),
          total_meetings: totalMeetings,
          total_call_minutes: roundTo(totalCallMinutes, 1),
          avg_talk_to_listen_ratio: roundTo(talkRatio, 3),
          action_completion_rate: roundTo(actionRate, 3),
          avg_speed_to_follow_up_seconds:
            followUpSeconds !== null ? roundTo(followUpSeconds, 1) : null,
          total_dispatches_sent: dispatchesSent,
          tracker_keyword_counts: trackerCounts,
          last_synced_at: Number(body.synced_at ?? nowSec),
        };

        const idx = store.members.findIndex(
          (m) =>
            m.user_email.toLowerCase() === rawEmail ||
            (body.seat_id && m.seat_id === body.seat_id)
        );
        if (idx >= 0) {
          store.members[idx] = { ...store.members[idx], ...nextSeat };
        } else {
          store.members.push(nextSeat);
        }

        store.updated_at = nowSec;
        persistStore(storePath, store);

        const overview = computeTeamOverview(store);
        sendJson(res, 200, {
          synced: true,
          endpoint: "/api/v1/telemetry/ingest",
          org_name: overview.organization,
          synced_at: nowSec,
          total_team_meetings: overview.total_meetings,
          message: "Tier 1 privacy-safe telemetry synced to workspace dashboard.",
        });
        return;
      }

      if (method === "GET" && pathname === "/api/v1/team/overview") {
        sendJson(res, 200, computeTeamOverview(store));
        return;
      }

      if (method === "GET" && pathname === "/api/v1/shares") {
        const origin = getBaseOrigin(req, portHint);
        const list = Object.values(store.shares)
          .sort((a, b) => Number(b.created_at ?? 0) - Number(a.created_at ?? 0))
          .map((item) => ({
            ...item,
            share_url: `${origin}/s/${item.share_id}`,
          }));
        sendJson(res, 200, { shares: list });
        return;
      }

      if (method === "POST" && pathname === "/api/v1/shares") {
        const body = await readJsonBody(req);
        if (!body || typeof body !== "object" || Array.isArray(body)) {
          sendJson(res, 400, { ok: false, error: "Share payload must be a JSON object." });
          return;
        }

        const forbiddenKey = findForbiddenPrivacyKey(body);
        if (forbiddenKey) {
          sendJson(res, 422, {
            ok: false,
            error: `Shareable recaps cannot contain '${forbiddenKey}'. Only structured summaries are allowed.`,
            rejected_field: forbiddenKey,
          });
          return;
        }

        const title = String(body.title ?? "").trim();
        const executiveSummary = String(body.executive_summary ?? "").trim();
        if (!title || !executiveSummary) {
          sendJson(res, 400, {
            ok: false,
            error: "Fields 'title' and 'executive_summary' are required.",
          });
          return;
        }

        const nowSec = Number(body.created_at ?? Math.floor(Date.now() / 1000));
        const shareId =
          typeof body.share_id === "string" && body.share_id.trim()
            ? body.share_id.trim()
            : `shr-${crypto.randomBytes(6).toString("hex")}`;

        const record = {
          share_id: shareId,
          title,
          language: String(body.language ?? "en").toLowerCase(),
          executive_summary: executiveSummary,
          key_decisions: Array.isArray(body.key_decisions)
            ? body.key_decisions.map((d) => String(d))
            : [],
          action_items: Array.isArray(body.action_items) ? body.action_items : [],
          open_questions: Array.isArray(body.open_questions)
            ? body.open_questions.map((q) => String(q))
            : [],
          shared_by: String(body.shared_by ?? "Helpy User"),
          organization: String(body.organization ?? store.organization ?? "Acme Corp"),
          created_at: nowSec,
        };

        store.shares[shareId] = record;
        store.updated_at = nowSec;
        persistStore(storePath, store);

        const origin = getBaseOrigin(req, portHint);
        sendJson(res, 200, {
          ...record,
          share_url: `${origin}/s/${shareId}`,
        });
        return;
      }

      if (method === "GET" && pathname.startsWith("/api/v1/shares/")) {
        const shareId = decodeURIComponent(pathname.slice("/api/v1/shares/".length)).trim();
        const found = shareId ? store.shares[shareId] : undefined;
        if (!found) {
          sendJson(res, 404, { ok: false, error: `Shared recap '${shareId}' not found.` });
          return;
        }
        const origin = getBaseOrigin(req, portHint);
        sendJson(res, 200, {
          ...found,
          share_url: `${origin}/s/${found.share_id}`,
        });
        return;
      }

      if (pathname.startsWith("/api/")) {
        sendJson(res, 404, { ok: false, error: `Unknown API route: ${method} ${pathname}` });
        return;
      }

      if (method === "GET" || method === "HEAD") {
        serveStaticSpa(req, res, pathname, distDir);
        return;
      }

      sendJson(res, 405, { ok: false, error: "Method not allowed" });
    } catch (err) {
      const status = Number(err?.statusCode || 500);
      sendJson(res, status, {
        ok: false,
        error: err instanceof Error ? err.message : "Internal server error",
      });
    }
  };
}

export function startServer(options = {}) {
  const port = Number(options.port ?? process.env.PORT ?? 8787);
  const host = String(options.host ?? process.env.HOST ?? "127.0.0.1");
  const handler = createAppHandler({ ...options, port });
  const server = http.createServer(handler);
  return new Promise((resolve) => {
    server.listen(port, host, () => {
      const addr = server.address();
      const boundPort = typeof addr === "object" && addr ? addr.port : port;
      process.stdout.write(
        `${JSON.stringify({
          ts: new Date().toISOString(),
          level: "info",
          event: "server_listening",
          url: `http://${host}:${boundPort}`,
        })}\n`
      );
      resolve(server);
    });
  });
}

if (process.argv[1] && path.resolve(process.argv[1]) === __filename) {
  startServer().catch((err) => {
    process.stderr.write(`${err instanceof Error ? err.stack : String(err)}\n`);
    process.exit(1);
  });
}
