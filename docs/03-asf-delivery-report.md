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
- Gates executing Rust tests with real `127.0.0.1` loopback TCP mock HTTP servers (`P3`, `P4`, `P5`, `G4`) require unsandboxed execution (`BypassSandbox: true`) on macOS because Seatbelt blocks loopback TCP connections inside the sandbox.
- Workflow status reaches `ACCEPTANCE` upon technical verification; `COMPLETE` remains reserved for human sign-off (`role = "human"`).
