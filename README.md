# Helpy (v0.3)

**Helpy** is a privacy-first commercial desktop meeting intelligence application built with **Tauri v2**, **Rust**, **SQLite (FTS5)**, **React 19**, **TypeScript**, and **Tailwind CSS v4**.

Helpy captures dual-channel audio (microphone and system audio) directly on your machine without joining calls as a bot. Building on v0.2's **Dual Local/Cloud AI Modes** (**OpenRouter Free**, **Groq Whisper Turbo**, **Ollama**, and **whisper.cpp**), **Background Call Detection**, **macOS EventKit Pre-Meeting Calendar Briefs**, and **Local Conversation & Management Analytics**, **Helpy v0.3** introduces a commercial SaaS desktop shell with **AuthGate**, a full-screen **First-Run Onboarding Studio**, an interactive **2-Minute Zero-Key Meeting Simulator**, and the **Team Admin Console**.

---

## Core Design Principles

1. **Dual Local & Free Cloud Execution Modes**:
   - **100% Private Local (`local`)**: Audio capture, Silero VAD, `whisper.cpp` / `mlx_whisper` transcription, SQLite FTS5 indexing, and post-Stop Ollama inference stay completely offline on your machine.
   - **Cloud Fast Start (`cloud`)**: Zero local RAM overhead using **Groq Whisper Large v3 Turbo** (`groq_whisper`) for fast speech-to-text and **OpenRouter Free** (`openrouter/free`) with automatic JSON Schema fallback for structured insights.
   - **Hybrid (`hybrid`)**: Mix local STT with cloud LLM (or vice versa) with instant presets in Settings and the Setup Studio.
2. **Sequential Memory Budget (~1.5 GB Ceiling in Local Mode)**:
   - During `RECORDING`: Only `AudioCapturer`, `SileroOnnxVad`, `SpeechChunker` (15-30s bursts), and `SttEngine` run. The LLM is never loaded during a call.
   - On `Stop`: Remaining voiced buffers flush to SQLite (`FINALIZING_TRANSCRIPT`), `SttEngine::unload()` frees STT memory, and only then does `InsightsEngine` invoke the LLM (`GENERATING_INSIGHTS`) with `"keep_alive": "0"` for Ollama.
3. **Human-in-the-Loop Hybrid Notes**: Manual Markdown notes edited during or after a meeting receive explicit `HIGHEST PRIORITY` precedence over raw transcript text in LLM prompt construction.
4. **Keychain-Isolated Secrets**: Auth session tokens (`helpy_auth_session_token`), license keys (`helpy_license_key`), OpenRouter keys (`openrouter_api_key`), Groq keys (`groq_api_key`), BYOK LLM keys (`byok_api_key`), bot tokens, SMTP app passwords, webhook secrets, and WhatsApp API keys are stored strictly in the OS Keychain via `SecretStore` (`OsKeychainStore` / `keyring` service `ai.helpy.desktop`) and never written to SQLite or application logs.
5. **Deterministic Idempotent Dispatch**: Every delivery generates a SHA-256 `idempotency_key` over `{meeting_id}:{connector_id}:{payload_hash}`. Re-sending the same payload is safely skipped unless `force` is explicitly enabled, and every connector supports `dry_run` previewing and `rendered_override`.

---

## v0.3 Commercial Studio Capabilities

### Commercial AuthGate & Local-First Account Tiers (`src-tauri/src/auth/mod.rs`, `src/components/AuthGate.tsx`)
- **Authentication Gate**: Launches on unauthenticated startup with Email/Password, License Key (`HLP-ENT-...`, `HLP-TEAM-...`, `HLP-PRO-...`), and Enterprise SSO Domain sign-in tabs, plus 1-click instant demo personas (**Try as Pro User**, **Try as Team Admin**, **Continue Free (Local)**).
- **Tier & Role Modeling**: Supports `starter`, `pro`, `team`, and `enterprise` plans alongside `member`, `manager`, and `admin` roles while keeping all credentials isolated in `SecretStore`.

### Full-Screen First-Run Onboarding Studio (`src/components/OnboardingModal.tsx`)
- Automatically launches immediately after first sign-in whenever `onboarding_completed` is `false` (regardless of whether sample meetings exist).
- Offers 3 modes: **Interactive Demo Sandbox (No Keys Needed)**, **Cloud Fast Start (OpenRouter Free + Groq Whisper)**, and **100% Private Local (Ollama + Whisper)**.

### Interactive 2-Minute Zero-Key Meeting Simulator (`src-tauri/src/simulator/mod.rs`)
- Runs realistic `enterprise_sales` (124s) and `product_sprint` (120s) dual-channel (`Me` & `Others`) meetings either via accelerated live replay (~5.5s in desktop runtime) or instant mode, with zero API keys or Ollama required.
- Automatically seeds a **Local Demo Markdown Vault** (`conn-demo-markdown`) connector if no connectors exist so users can preview or export recaps immediately.

### Commercial Sidebar Shell & Team Admin Console (`src/components/Sidebar.tsx`, `src/components/AdminConsoleView.tsx`)
- **240px Sidebar Navigation**: Unifies `Meeting`, `Insights` (with open action item badge), `Analytics`, `Admin Console`, and `History & Settings`, alongside primary `Start Meeting` / `Stop Meeting` and `Simulate 2-Min Call` actions and user profile/sign-out controls.
- **Team Admin Console**: Displays organization Tier 1 Edge Telemetry (`Tier 1 · Edge Metrics Only (No Raw Audio/Transcripts Synced)`), team KPIs, a Per-Rep Conversation Dynamics & Execution Leaderboard combining live Seat 1 metrics with peer benchmarks, keyword tracker hit matrix, and Enterprise Governance Policy status.

---

## v0.2 Capabilities

### Background Call Detector & macOS EventKit Pre-Meeting Briefs
- **Call Detector (`src-tauri/src/detector/mod.rs`)**: Polls active OS processes every 10 seconds when enabled and idle (`!is_recording`) to detect Zoom, Microsoft Teams, Cisco Webex, FaceTime, Discord, Slack, Around, or Tuple. Emits `"call:detected"` to surface an inline `Start Recording` / `Dismiss` banner with a 300-second per-app cooldown.
- **Native Calendar Sync & Pre-Meeting Briefs (`src-tauri/src/calendar/mod.rs`, `src-tauri/macos/eventkit_calendar.m`)**: Queries upcoming macOS EventKit calendar events and cross-references local SQLite FTS5 meeting history to surface past executive summaries, related meetings, and open action items with a 1-click `Start with Brief` button.

### Conversation & Management Analytics + Edge Telemetry
- **Workspace Analytics (`src-tauri/src/analytics/mod.rs`, `src/components/AnalyticsPanel.tsx`)**: Computes total meetings, total call minutes, talk-to-listen ratio, longest monologue duration, action item completion rate, follow-up delivery speed, 14-day call volume trends, and configurable keyword trackers (`pricing`, `competitor`, `timeline`).
- **Level 1 Privacy-Safe Edge Telemetry (`helpy.edge_telemetry.v1`)**: Exports strictly aggregate, PII-free JSON metrics (no meeting titles, attendee names, notes, transcript quotes, or meeting IDs).

### Global Command Palette (`src/components/CommandPalette.tsx`)
- Press `Cmd+K` (`⌘K` / `Ctrl+K`) anywhere when signed in for instant FTS5 meeting search, recording/simulation triggers, Admin Console / Analytics navigation, Setup Wizard launch, or Sign Out.

---

## Meeting Lifecycle State Machine

```text
IDLE
  └─> RECORDING
        └─> FINALIZING_TRANSCRIPT
              └─> GENERATING_INSIGHTS
                    └─> READY_FOR_REVIEW
                          └─> DISPATCHING ──> COMPLETED
                                 ▲                 │
                                 └─────────────────┘ (manual re-dispatch)
```

Any active state (`RECORDING`, `FINALIZING_TRANSCRIPT`, `GENERATING_INSIGHTS`, `READY_FOR_REVIEW`, `DISPATCHING`) can transition to `FAILED`, preserving `last_valid_status` and `last_error`. On startup, `recover_interrupted_meetings` automatically moves interrupted sessions to `FAILED` so the user can recover via `retry_meeting`.

---

## Supported Delivery Connectors

- **Telegram Bot API (`telegram`)**: `MarkdownV2` escaped summaries via `sendMessage` with Keychain-stored bot token.
- **Microsoft Teams (`teams_webhook`)**: Adaptive Card v1.4 JSON delivery to a Keychain-stored Incoming/Workflows Webhook URL.
- **Universal Email (`smtp`, `email_draft`)**: Direct SMTP (`lettre` STARTTLS/TLS/Plain with Keychain App Password) or zero-credential `.eml` / `mailto:` draft generation.
- **Local Markdown / Obsidian (`markdown`)**: Writes YAML-frontmatter `.md` notes with GitHub-flavored `- [ ]` action item checkboxes to a configured vault folder.
- **Generic Webhook (`webhook`)**: JSON payload signed with `X-Helpy-Signature: sha256=<hex>` using a Keychain HMAC-SHA256 secret.
- **WhatsApp (`whatsapp`)**: Decoupled drivers for zero-credential `https://wa.me/?text=` deep links, self-hosted Evolution API / WAHA bridges, and Meta WhatsApp Cloud API.
- **OAuth2 PKCE Scaffolds (`gmail_oauth`, `graph_oauth`)**: PKCE configuration and token-store contracts for Gmail API and Microsoft Graph Mail.

---

## Development & Build Commands

### Frontend (React 19 + Vite + Tailwind CSS v4)

```bash
npm install
npm run dev         # Start Vite dev server on http://localhost:1420 (browser bridge fallback)
npm run typecheck   # TypeScript strict check (tsc --noEmit)
npm run lint        # ESLint 9 check
npm run test        # Vitest + React Testing Library UI suite
npm run build       # Production frontend bundle to dist/
```

### Rust Backend & Tauri Desktop App

```bash
cargo check --manifest-path src-tauri/Cargo.toml --tests --offline
cargo test --manifest-path src-tauri/Cargo.toml --offline
npm run desktop:dev   # Launch desktop window + system tray in dev mode
npm run desktop:build # Build native macOS .app and .dmg bundles
```

---

## Deterministic Gate Verification

This project is verified through the Autonomous Software Factory (ASF) deterministic Gate Runner (`scripts/run_gate.py`):

```bash
python3 /Users/valentin/Code/autonomous-software-factory/scripts/run_gate.py --root /Users/valentin/Code/Helpy G0
python3 /Users/valentin/Code/Helpy/scripts/check_ci.py v03_p2
```

See [docs/02-architecture-and-verification.md](docs/02-architecture-and-verification.md) for detailed module boundaries and verification criteria.
