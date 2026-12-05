# Helpy (MVP v0.1) — ASF Delivery Report

## 1. Summary

Helpy (MVP v0.1) was built in `/Users/valentin/Code/Helpy` on branch `feat/mvp-v0.1` under the governance of Autonomous Software Factory (ASF v0.4.0) installed at `/Users/valentin/Code/autonomous-software-factory` (left unmodified).

## 2. Phased Architecture & Commits

- `c229b8b` — **Bootstrap**: ASF workflow state, acceptance criteria (`AC1`–`AC6`), task DAG (`TASK-P1` through `TASK-REV`), English-only & secret-hygiene integrity check (`scripts/check_ci.py`), and `AGENTS.md`.
- `7474960` — **Phase 1 (`TASK-P1`)**: Tauri v2 skeleton, bundled SQLite + FTS5 schema (`meetings`, `transcript_segments`, `connectors`, `dispatch_logs`, `app_settings`, `meetings_fts`), crash recovery, and strict `MeetingStateMachine`.
- `1a91fe7` — **Phase 2 (`TASK-P2`)**: Dual-channel 16 kHz mono `AudioCapturer` (`MacOsAudioCapturer` with ScreenCaptureKit Objective-C shim `sck_audio.m` + `cpal` mic, Windows/Linux trait stubs, deterministic `WavFileAudioCapturer`), `SileroOnnxVad` + `SpeechChunker` (15–30s bursts, silence rejection), and local `WhisperLocalStt` + `DeterministicMockStt` with explicit `unload()` on Stop.
- `d77de24` — **Phase 3 (`TASK-P3`)**: `SecretStore` (`OsKeychainStore` via `keyring` + `InMemorySecretStore` + `redact_secret`), strict Section 4 `MeetingInsights` JSON schema (`#[serde(deny_unknown_fields)]`), manual-notes-priority prompt builder, and lazy `OpenAiCompatibleLlmClient` injecting `"keep_alive": "0"` for Ollama with automatic schema-repair retries.
- `5798932` — **Phase 4 (`TASK-P4`)**: `DeliveryConnector` trait, `DispatchManager` (`idempotency_key = sha256(meeting_id:connector_id:payload_hash)`, `dry_run`, forced resend, transient retries), Level 1 connectors (Telegram `MarkdownV2`, Teams Adaptive Card, Universal Email SMTP `lettre` + `.eml`/`mailto:`, Local Markdown/Obsidian YAML frontmatter, Generic HMAC-SHA256 Webhook), and Level 2 drivers/scaffolds (WhatsApp `WaMeLink`/`SelfHostedApi`/`MetaCloudApi` + OAuth2 PKCE Gmail/Graph).
- `38ddf75` — **Phase 5 (`TASK-P5`)**: Tauri v2 system tray (`tray.rs`), 17 IPC commands + real-time events (`commands.rs`), minimalist 4-view React 19 + TypeScript + Tailwind CSS v4 UI (`MenuHeader`, `ActiveMeetingView`, `PostMeetingView`, `HistorySettingsView`), Vitest UI tests, Rust E2E `.wav` pipeline test, and 30-minute dual-stream bounded memory simulation.

## 3. Worker Delegations Recorded in ASF Ledger

- `TASK-P1` (`c0a21b1a-4eb6-4bb4-906b-227374f23ada`) — Implementation
- `TASK-P2` (`5b03de1c-17e8-47bb-bc87-00fd92cb454a`) — Implementation
- `TASK-P3` (`86c21f6a-ddfb-45ad-bd82-ec2fcd24f825`) — Implementation
- `TASK-P4` (`3b276b37-066b-47b2-bfba-0fba08f479aa`) — Implementation
- `TASK-P5` (`407455c3-8f4c-42f3-b059-82780ffc3887`) — Implementation
- `TASK-REV` (`a27b580f-c0f2-451d-ab3f-971febb167f0`) — Independent QA Review (`PASS` on `AC1`–`AC6` and repository hygiene)

## 4. Known Runtime & Verification Notes

- Subagent orchestration ran via Antigravity `invoke_subagent` and was persisted 1-to-1 into ASF `ExecutionLedger` and `FileBridge` (`t3_requests.jsonl`, `t3_responses.jsonl`).
- Offline builds use crates vendored in `.toolchain/vendor` because `cmake`, `pkg-config`, and `protoc` are not installed on the host.
- Gates executing Rust tests with real `127.0.0.1` loopback TCP mock HTTP servers (`P3`, `P4`, `P5`, `V2_1`, `G4`) require unsandboxed execution (`BypassSandbox: true`) on macOS because Seatbelt blocks loopback TCP connections inside the sandbox.
- Workflow status reaches `ACCEPTANCE` upon technical verification; `COMPLETE` remains reserved for human sign-off (`role = "human"`).

---

## 5. Helpy v0.2 ("Daily Driver + Addys Killer + Analytics Core") Cycle (`feat/v0.2-daily-driver`)

### v0.2 Commits & Scope
- `0cdac0a` — **Roadmap & ASF Cycle Reopen**: Saved [docs/04-product-roadmap-v0.2-to-enterprise.md](04-product-roadmap-v0.2-to-enterprise.md), added `v02_p1`/`v02_p2`/`v02_p3` checks to `scripts/check_ci.py`, registered `SPEC-HELPY-V0.2`, `AC7`–`AC10`, gates `V2_1`–`V2_3`, and tasks `TASK-V2-1`..`TASK-V2-REV`.
- `3d6abf6` — **v0.2 Phase 1 (`TASK-V2-1`)**: Dual Local/Cloud AI (`LlmBackend::OpenRouter` with `openrouter/free`, `HTTP-Referer`/`X-Title`, and automatic `json_schema` fallback on HTTP 400/422; `CloudWhisperStt` for Groq/OpenAI multipart WAV uploads; backward-compatible v0.2 `AppSettings`).
- `497bb7a` — **v0.2 Phase 2 (`TASK-V2-2`)**: macOS `CallDetector` (`src-tauri/src/detector/mod.rs`), native Objective-C `EventKit` calendar shim (`src-tauri/macos/eventkit_calendar.m`) + FTS5-backed `PreMeetingBrief` (`src-tauri/src/calendar/mod.rs`), and Conversation & Management Analytics (`src-tauri/src/analytics/mod.rs`) with PII-free Level 1 Edge Telemetry JSON export.
- `0920d02` — **v0.2 Phase 3 (`TASK-V2-3`)**: Modern Dark/Light UI v2 (`OnboardingModal`, `CommandPalette` `Cmd+K`, `AnalyticsPanel`, upgraded `MenuHeader`, `ActiveMeetingView`, `PostMeetingView`, `HistorySettingsView`), 25 registered Tauri IPC commands, 10s background Call Detector poller, `V02Features.test.tsx`, updated `README.md`, and rebuilt `Helpy.app`.

### v0.2 Worker Delegations
- `TASK-V2-1` (`862c0530-b79b-4354-871d-4d9ec16e2a9e`) — Implementation
- `TASK-V2-2` (`30c561bd-59ff-486b-883b-99f1de1001c4`) — Implementation
- `TASK-V2-3` (`df3f9b24-288d-4564-8408-8c36f2368fea`) — Implementation
- `TASK-V2-REV` (`f0a55852-39c1-4f41-8368-55fffd13d514`) — Independent QA Review (`PASS` on `AC7`–`AC10`, `AC1`–`AC6` regression check, Keychain isolation, and repository hygiene)

---

## 6. Helpy v0.3 ("Commercial SaaS UX, AuthGate, 2-Min Simulator & Team Admin Console") Cycle (`feat/v0.3-commercial-ux`)

### v0.3 Commits & Scope
- `4e7a13b` — **ASF Cycle Bootstrap**: Reopened from `ACCEPTANCE` onto `feat/v0.3-commercial-ux`, added `v03_p1`/`v03_p2` checks to `scripts/check_ci.py`, registered `SPEC-HELPY-V0.3`, requirements `R11`–`R14`, criteria `AC11`–`AC14`, gates `V3_1`–`V3_2`, and tasks `TASK-V3-1`..`TASK-V3-REV`.
- `4388287` — **v0.3 Phase 1 (`TASK-V3-1`)**: Keychain-backed commercial authentication (`src-tauri/src/auth/mod.rs` supporting `demo_pro`, `demo_admin`, `guest`, `email`, `sso`, and `license` modes with zero secrets in SQLite), dual-channel 2-minute Meeting Simulator + live accelerated replay & PII-free `TeamAdminOverview` (`src-tauri/src/simulator/mod.rs`), `conn-demo-markdown` auto-seeding, and 5 new Tauri IPC commands (30 registered in `src-tauri/src/lib.rs`).
- `8e9811d` — **v0.3 Phase 2 (`TASK-V3-2`)**: Commercial Desktop UI v3 (`AuthGate.tsx`, 240px `Sidebar.tsx`, `AdminConsoleView.tsx`, full-screen first-run `OnboardingModal.tsx` with Interactive Demo Sandbox, split-pane `ActiveMeetingView.tsx`, upgraded `App.tsx`, `MenuHeader.tsx`, `CommandPalette.tsx`), `V03Features.test.tsx`, `README.md` v0.3 update, and rebuilt native `Helpy.app` (v0.3.0).

### v0.3 Worker Delegations
- `TASK-V3-1` (`0b2f3c04-d1f2-4a60-b04c-1bcfccd18968`) — Implementation
- `TASK-V3-2` (`81a25b00-a9ef-4361-ae50-eda8e584a8c8`) — Implementation
- `TASK-V3-REV` (`7aa175b3-033c-4c72-afe1-5f18970a36a5`) — Independent QA Review (`PASS` on `AC11`–`AC14`, `AC1`–`AC10` regression check, Keychain isolation, first-run AuthGate + Onboarding precedence, and repository hygiene)

---

## 7. Helpy v0.4 ("EU/ZDR Bundled Local Engine, Paid Commercial Tiers, Bilingual EN/ES UI, Web App & Sync API") Cycle (`feat/v0.4-commercial-platform`)

### v0.4 Commits & Scope
- `2b364c8` — **ASF v0.7.0 Cycle Bootstrap**: Reopened from `ACCEPTANCE` onto `feat/v0.4-commercial-platform`, added `VERSION` (`0.4.0`) and `RELEASE.md`, extended `scripts/check_ci.py`, `.workflow/gates.json`, and `.workflow/config.json` with `V4_1`–`V4_3`, recorded `SPEC-CRITIQUE`, and registered `SPEC-HELPY-V0.4`, requirements `R15`–`R19`, criteria `AC15`–`AC19`, `AC-PROD`, `AC-ADE`, `AC-GATES`, and tasks `TASK-V4-1`..`TASK-V4-REV`.
- `2d29229` — **v0.4 Phase 1 (`TASK-V4-1`)**: Zero-setup `LocalRuntimeManager` with host CPU/RAM/Apple Silicon detection, `ResourceGuardPolicy` thread caps & `0 MB` idle LLM RAM (`src-tauri/src/runtime/mod.rs`), deterministic offline staging (`scripts/bundle_local_runtime.py`), SQLite WAL & performance pragmas (`src-tauri/src/db/mod.rs`), paid `trial_pro` subscription metadata (`src-tauri/src/auth/mod.rs`), `UiLanguage` (`En` | `Es`), and 4 new runtime/sync/share Tauri IPC commands (34 total registered in `src-tauri/src/lib.rs`).
- `badfa61` — **v0.4 Phase 2 (`TASK-V4-2`)**: Companion Web App & zero-dep Node Sync API (`webapp/server/index.mjs`: `/health`, `/api/v1/pricing` paid-only 3 plans, `/api/v1/auth/login`, HTTP `422` Tier-1 privacy guard on `/api/v1/telemetry/ingest`, live Team Overview, `/api/v1/shares` & `/s/:id` recaps), bilingual EN/ES Web App SPA (`webapp/src/`, `vite.config.webapp.ts`), and live HTTP acceptance probe (`scripts/verify_runtime_acceptance.py`).
- `8e45279` — **v0.4 Phase 3 (`TASK-V4-3`)**: Bilingual EN/ES Desktop UI v4 (`src/i18n/`), zero-rerender `AudioMeters.tsx` leaf subscription, Vite `react-vendor`/`lucide-icons` chunk splitting + `React.lazy` routes, paid-only `AuthGate` (`Start 14-Day Pro Trial`, no Free tier), EU/ZDR Bundled Local Engine `OnboardingModal`, Web Sync & Recap Share UI, `V04Features.test.tsx` (14/14 Vitest green), `v04_p3_` Rust test (54/54 Cargo tests green), `README.md` solid-product documentation, and rebuilt native `Helpy.app` (v0.4.0).

### v0.4 Worker Delegations
- `TASK-V4-1` (`bbba635a-ca98-485b-8739-1b3fbbc91d74`) — Implementation (`v0.4 Local Runtime and Core Engineer`)
- `TASK-V4-2` (`f8138c58-9793-41ea-85f5-f9fd48741d2f`) — Implementation (`v0.4 Web App and Sync API Engineer`)
- `TASK-V4-3` (`99de6eae-584c-4ffe-8f68-8d712b205f38`) — Implementation (`v0.4 Bilingual Commercial UI and Performance Engineer`)
- `TASK-V4-REV` (`95044fe6-80e0-45de-84f7-a54a4c8e86c5`) — Independent Read-Only QA & Security Audit (`PASS` across `AC1`–`AC19`, `AC-PROD`, `AC-ADE`, `AC-GATES`, `product_readiness`, Keychain isolation, HTTP `422` Tier-1 privacy guard, EN/ES i18n parity, `AudioMeters`, code splitting, and `Helpy.app` 0.4.0)

### Live Runtime & Product Readiness Notes
- `asf.product.product_readiness("/Users/valentin/Code/Helpy", store)` passes with `ok: True` and `blockers: []`.
- Live HTTP acceptance (`scripts/verify_runtime_acceptance.py`) boots `webapp/server/index.mjs` on an ephemeral `127.0.0.1` port and verifies `/health`, 3 paid-only plans (`zero_free_tier: true`), commercial login tokens, HTTP `422` rejection of `transcript_segments`, live telemetry ingestion incrementing team totals, share link round-trip, and built SPA routes `/` and `/s/:id`.
