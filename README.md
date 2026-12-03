# Helpy (MVP v0.1)

**Helpy** is a local-first, privacy-by-default desktop meeting assistant built with **Tauri v2**, **Rust**, **SQLite (FTS5)**, **React 19**, **TypeScript**, and **Tailwind CSS v4**.

Helpy captures dual-channel audio (microphone and system audio) directly on your machine without joining calls as a bot. During a meeting, only voice activity detection and chunked speech-to-text run alongside a distraction-free Markdown notes editor. Once you stop the recording, Helpy unloads the STT model, lazily invokes a local LLM (such as Ollama) to extract structured insights with your manual notes prioritized at the top, immediately releases LLM memory (`keep_alive: "0"`), and lets you review, edit, preview, and idempotently dispatch summaries to your configured connectors.

---

## Core Design Principles

1. **Local-First Privacy by Default**: Audio capture, Silero VAD, Whisper transcription, and SQLite FTS5 indexing stay on your device. Nothing leaves the machine unless you explicitly trigger a connector dispatch or opt into a BYOK remote LLM endpoint.
2. **Sequential Memory Budget (~1.5 GB Ceiling)**:
   - During `RECORDING`: Only `AudioCapturer`, `SileroOnnxVad`, `SpeechChunker` (15-30s bursts), and `SttEngine` run. The LLM is never loaded during a call.
   - On `Stop`: Remaining voiced buffers flush to SQLite (`FINALIZING_TRANSCRIPT`), `SttEngine::unload()` frees STT memory, and only then does `InsightsEngine` invoke the LLM (`GENERATING_INSIGHTS`) with `"keep_alive": "0"` for Ollama.
3. **Human-in-the-Loop Hybrid Notes**: Manual Markdown notes edited during or after a meeting receive explicit `HIGHEST PRIORITY` precedence over raw transcript text in LLM prompt construction.
4. **Keychain-Isolated Secrets**: Bot tokens, SMTP app passwords, Teams/generic webhook secrets, WhatsApp API keys, and BYOK LLM keys are stored strictly in the OS Keychain via `SecretStore` (`OsKeychainStore` / `keyring` service `ai.helpy.desktop`) and never written to SQLite or application logs.
5. **Deterministic Idempotent Dispatch**: Every delivery generates a SHA-256 `idempotency_key` over `{meeting_id}:{connector_id}:{payload_hash}`. Re-sending the same payload is safely skipped unless `force` is explicitly enabled, and every connector supports `dry_run` previewing and `rendered_override`.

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

### Level 1 (MVP)
- **Telegram Bot API (`telegram`)**: `MarkdownV2` escaped summaries via `sendMessage` with Keychain-stored bot token.
- **Microsoft Teams (`teams_webhook`)**: Adaptive Card v1.4 JSON delivery to a Keychain-stored Incoming/Workflows Webhook URL.
- **Universal Email (`smtp`, `email_draft`)**: Direct SMTP (`lettre` STARTTLS/TLS/Plain with Keychain App Password) or zero-credential `.eml` / `mailto:` draft generation.
- **Local Markdown / Obsidian (`markdown`)**: Writes YAML-frontmatter `.md` notes with GitHub-flavored `- [ ]` action item checkboxes to a configured vault folder.
- **Generic Webhook (`webhook`)**: JSON payload signed with `X-Helpy-Signature: sha256=<hex>` using a Keychain HMAC-SHA256 secret.

### Level 2 (V1 Scaffolds & Drivers)
- **WhatsApp (`whatsapp`)**: Decoupled drivers for zero-credential `https://wa.me/?text=` deep links, self-hosted Evolution API / WAHA bridges, and Meta WhatsApp Cloud API.
- **OAuth2 PKCE Scaffolds (`gmail_oauth`, `graph_oauth`)**: PKCE configuration and token-store contracts for Gmail API and Microsoft Graph Mail.

---

## Minimalist 4-View Desktop UI & System Tray

- **System Tray (`src-tauri/src/tray.rs`)**: `Start Meeting`, `Stop Meeting`, `Open Helpy`, and `Quit` menu items.
- **View 1 — Menu Bar / Quick Status Header (`MenuHeader.tsx`)**: Pulsing recording indicator, live lifecycle status pill, `Start Meeting` / `Stop Meeting` button, and view tabs.
- **View 2 — Active Meeting View (`ActiveMeetingView.tsx`)**: `MM:SS` timer, dual `Mic (Me)` / `System (Others)` RMS level meters, VAD/STT badge, auto-saved Markdown notes editor, and collapsible live transcript panel.
- **View 3 — Post-Meeting Insights & Dispatch View (`PostMeetingView.tsx`)**: Executive summary editor, key decisions, interactive action items (checkboxes, owner & priority controls), follow-up suggestion cards with 1-click `Draft Dispatch`, `FAILED` recovery banner with `Retry`, and an editable dispatch preview modal (`Dry Run`, `Force Resend`, `Send Now`).
- **View 4 — History & Settings View (`HistorySettingsView.tsx`)**: Instant SQLite FTS5 search bar across all meetings, STT (`large-v3-turbo-q5` / `small-q5`, `whisper_cpp` / `mlx_whisper` / `mock`) and LLM (`ollama` / `llama_server` / `remote`) settings, BYOK secret entry routed to `save_secret`, connector setup + `Test Connection`, and `Test Audio` diagnostics.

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
python3 /Users/valentin/Code/autonomous-software-factory/scripts/run_gate.py --root . G0
python3 /Users/valentin/Code/autonomous-software-factory/scripts/run_gate.py --root . G3
python3 /Users/valentin/Code/autonomous-software-factory/scripts/run_gate.py --root . G4
python3 /Users/valentin/Code/autonomous-software-factory/scripts/run_gate.py --root . P5
```

See [docs/02-architecture-and-verification.md](docs/02-architecture-and-verification.md) for detailed module boundaries and verification criteria.
