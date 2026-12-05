# Helpy (v0.4)

**Helpy** is a paid commercial, privacy-first EU Zero-Data-Retention (EU/ZDR) desktop meeting intelligence application built with **Tauri v2**, **Rust**, **SQLite (FTS5 + WAL)**, **React 19**, **TypeScript**, and **Tailwind CSS v4**. The companion Web Portal & Sync API lives in the separate `helpy-webapp` repository.

Helpy captures dual-channel audio (microphone and system audio) directly on your macOS desktop without joining calls as a bot. **Helpy v0.4** upgrades the product into a bilingual (**EN / ES**) commercial platform featuring a **Bundled Zero-Setup EU/ZDR Local Engine**, **Low-Impact ResourceGuard** CPU/RAM isolation, **Paid Commercial Licensing with a 14-Day Trial** (zero free tier), **Tier 1 Edge Telemetry Sync** to the Web Manager Portal, and **Bot-Free Shareable Client Recaps** (`/s/:id`).

---

## Commercial Pricing & Licensing (Paid Only, Zero Free Tier)

All plans include the bundled EU/ZDR local runtime, bilingual EN/ES UI, and a full **14-Day Commercial Trial** (`trial_pro` / portal checkout):

- **Pro (`$24/mo`)**: Individual commercial seat with bundled `whisper.cpp` + `llama-server` local engine, dual-channel bot-free capture, priority Markdown notes, and structured JSON insights.
- **Team (`$49/seat/mo`, min 3 seats)**: Everything in Pro plus shared CRM/Slack/Markdown/webhook connectors, Tier 1 Edge Telemetry sync to the Team Manager Dashboard, and `/s/:id` client recap links.
- **Enterprise (`$89/seat/mo` + annual platform SLA)**: EU Zero-Data-Retention compliance guarantees, SAML SSO, MDM local-only lock, executive SLA monitoring, and multi-seat governance.

---

## Core v0.4 Architecture

1. **Bundled Zero-Setup EU/ZDR Local Engine (`src-tauri/src/runtime/mod.rs`)**:
   - Auto-detects host CPU cores, physical RAM, and Apple Silicon architecture without requiring terminal setup or external Ollama installation.
   - Curates two deterministic packs: `helpy-compact-local` (8-11 GB RAM: Silero VAD v5 ONNX + Whisper Small Q5 + Gemma 3 4B Q4) and `helpy-pro-local` (12+ GB RAM: Silero VAD v5 ONNX + Whisper Large v3 Turbo Q5 + Qwen 2.5 7B Instruct Q4_K_M), with SHA-256 manifest verification (`runtime_manifest.json`).
   - **ResourceGuard**: Caps active call threads (`recommended_threads`), enforces background QoS (`low_impact_mode`), and guarantees `0 MB` idle LLM RAM during active calls (`llm_idle_shutdown_seconds: 0`).
2. **Bilingual EN / ES Localization (`src/i18n/`, `webapp/src/i18n/`)**:
   - Live `EN / ES` language switching across AuthGate, Onboarding Studio, Sidebar, Header, Active Meeting Studio, Post-Meeting Insights, Analytics, Team Admin Console, History & Settings, Command Palette, and Web Portal.
   - Persists `ui_language` (`"en"` | `"es"`) in SQLite `app_settings`.
3. **Zero-Rerender Live Audio Meters (`src/components/AudioMeters.tsx`)**:
   - Subscribes directly to `audio:levels` events inside an isolated leaf component so high-frequency meter updates never re-render `<App />` or interrupt typing in Manual Notes.
4. **Tier 1 Edge Telemetry Sync & Shareable Recaps (`webapp/server/index.mjs`)**:
   - **Desktop `Helpy.app` <-> Web Portal (`http://127.0.0.1:8787`)**: Syncs strictly aggregate KPIs, follow-up SLAs, and tracker keyword counts (`POST /api/v1/telemetry/ingest`). Raw audio, transcripts, and manual notes are rejected (`422`) if ever included.
   - **Bot-Free Client Recaps (`POST /api/v1/shares` -> `/s/:id`)**: Publishes structured executive summaries, key decisions, and action items with zero raw audio or transcript lines.
5. **Keychain-Isolated Secrets (`src-tauri/src/secrets/mod.rs`)**:
   - Session tokens (`helpy_auth_session_token`), license keys (`helpy_license_key`), OpenRouter keys, Groq keys, BYOK LLM keys, and connector credentials live strictly in the OS Keychain (`SecretStore`) and are never written to SQLite or logs.

---

## Installation

### Prerequisites
- macOS (Apple Silicon or Intel) with Xcode Command Line Tools
- Node.js 20+ and npm
- Rust toolchain (`cargo`, `rustc`)

### Install Dependencies

```bash
cd /Users/valentin/Code/Helpy
npm install
```

### Build Native macOS Desktop App (`Helpy.app`)

```bash
npm run desktop:build -- --bundles app -- --offline
# Output bundle: src-tauri/target/release/bundle/macos/Helpy.app
```

---

## Usage

### 1. Desktop Application (`Helpy.app` / Dev Mode)

```bash
# Run frontend in browser fallback mode on http://localhost:1420
npm run dev

# Or launch the native Tauri desktop app with system tray
npm run desktop:dev
```

- **Sign In**: Launch `Helpy.app`, switch language anytime via the top-right `EN / ES` toggle, and click **Start 14-Day Pro Trial**, **Try as Pro User**, **Try as Team Admin**, or authenticate with Email / License Key / Enterprise SSO.
- **Zero-Setup Onboarding**: In Step 1, choose **Bundled Private Local Engine (EU / ZDR)** and click **Prepare Local Bundle** for 1-click SHA-256 staging, or run the **Interactive Demo Sandbox** (2-minute dual-channel call simulator).
- **During a Call**: Click **Start Meeting**, capture priority **Manual Notes (Markdown)** with live mic/system meters, and click **Stop Meeting** to run post-call insight extraction.
- **Share & Sync**: In **Insights**, click **Create Share Link** to generate a `/s/:id` recap URL. In **Admin Console**, click **Sync to Web Portal** to push Tier 1 aggregate metrics to `sync_api_url`.

### 2. Companion Web App & Sync API (`helpy-webapp`)

Run the standalone `helpy-webapp` repository (`/Users/valentin/Code/Helpy-WebApp`) on `http://127.0.0.1:8787`:

```bash
cd /Users/valentin/Code/Helpy-WebApp
npm install && npm run build && npm run start
```

---

## Release Plan

### Verification & Quality Gates

```bash
# Integrity & secret/ASCII governance scan
python3 scripts/check_ci.py integrity

# Frontend strict checks, Vitest suite, and code-split production build
npm run typecheck
npm run lint
npm run test
npm run build

# Rust offline test suite
cargo test --manifest-path src-tauri/Cargo.toml --offline
```

### v0.4 Release Artifacts
- **Desktop Bundle**: `src-tauri/target/release/bundle/macos/Helpy.app` (`CFBundleShortVersionString`: `0.4.0`)
- **Frontend Chunks**: `dist/assets/` with vendor chunk splitting (`react-vendor`, `lucide-icons`) and lazy-loaded `AdminConsoleView`, `AnalyticsPanel`, and `CommandPalette`
- **Companion Web App**: Maintained separately in `helpy-webapp` (`http://127.0.0.1:8787`)
