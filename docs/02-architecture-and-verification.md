# Helpy Architecture and Verification Matrix

This document summarizes the module boundaries, security invariants, and verification checks for **Helpy**.

---

## 1. Backend Module Architecture (`src-tauri/src/`)

| Module | Responsibility | Key Contracts |
| --- | --- | --- |
| `domain/` | Core data types and lifecycle state machine | `Meeting`, `TranscriptSegment`, `Connector`, `DispatchLog`, `MeetingStateMachine`, `MeetingStatus`, `Speaker`, `DispatchStatus` |
| `db/` | SQLite persistence, WAL mode, FTS5 search, migrations | `Database`, `MeetingRepository`, `meetings_fts` virtual table, startup `recover_interrupted_meetings`, v0.2 `sqlite-vec` hook |
| `audio/` | Dual-channel 16 kHz mono 30 ms PCM capture | `AudioCapturer`, `PlatformAudioCapturer` (macOS `cpal` + ScreenCaptureKit FFI in `macos/sck_audio.m`; Windows/Linux stubs), `WavFileAudioCapturer` |
| `inference/` | Real-time VAD, burst chunking, and local STT lifecycle | `AudioInferencePipeline`, `VadEngine` (`SileroOnnxVad` via `tract-onnx` + `AdaptiveFrameVad` fallback), `SpeechChunker` (15-30s bursts), `SttEngine` (`WhisperLocalStt`, `DeterministicMockStt`) |
| `llm/` | Lazy post-Stop structured insight generation | `InsightsEngine`, `LlmProvider` (`OpenAiCompatibleLlmClient` with Ollama `keep_alive: "0"`), strict Section 4 `MeetingInsights` JSON schema, repair retries |
| `secrets/` | OS Keychain storage and log/error scrubbing | `SecretStore`, `OsKeychainStore` (`keyring` service `ai.helpy.desktop`), `InMemorySecretStore`, `redact_secret`, `redact_known_secrets` |
| `connectors/` | Extensible delivery drivers and idempotency | `DeliveryConnector`, `ConnectorFactory`, `DispatchManager`, Level 1 (`telegram`, `teams_webhook`, `smtp`, `email_draft`, `markdown`, `webhook`), Level 2 (`whatsapp`, `gmail_oauth`, `graph_oauth`) |
| `commands.rs` | Tauri IPC handlers and `AppState` orchestration | `AppState`, `AppSettings`, 17 `#[tauri::command]` handlers, live event emission (`meeting:state_changed`, `audio:levels`, `transcript:segment`, `dispatch:updated`) |
| `tray.rs` | System tray icon and quick actions | `TrayIconBuilder` (`Start Meeting`, `Stop Meeting`, `Open Helpy`, `Quit`) |
| `lib.rs` | Application bootstrap and crash recovery | Opens SQLite DB, executes `recover_interrupted_meetings`, registers `AppState`, tray, and IPC handler |

---

## 2. Frontend Architecture (`src/`)

| File | Responsibility |
| --- | --- |
| `types.ts` | TypeScript interfaces mirroring Rust domain models, `AppSettings`, and `MeetingInsights` schema |
| `api.ts` | Tauri `invoke` / `listen` client (`TauriHelpyClient`) with automatic in-memory browser bridge fallback (`createInMemoryHelpyClient`) for Vite dev and Vitest |
| `App.tsx` | Top-level state container, Tauri event subscriptions, and 4-view layout orchestration |
| `components/MenuHeader.tsx` | View 1: Quick status header, pulsing recording dot, status pill, Start/Stop button, navigation tabs |
| `components/ActiveMeetingView.tsx` | View 2: Live `MM:SS` timer, dual `Mic (Me)` / `System (Others)` level meters, VAD/STT badge, auto-saved Markdown notes, collapsible transcript |
| `components/PostMeetingView.tsx` | View 3: `FAILED` recovery banner (`Retry`), executive summary, key decisions, editable action items, follow-up suggestion cards, editable dispatch preview modal (`Dry Run`, `Force Resend`, `Send Now`) |
| `components/HistorySettingsView.tsx` | View 4: FTS5 search bar, meeting history list, local STT/LLM settings, Keychain-isolated BYOK secret input, connector setup + `Test Connection`, `Test Audio` diagnostics |

---

## 3. Security and Memory Invariants

1. **Zero Secrets in SQLite or Logs**:
   - UI Settings and Connector forms transmit secret tokens exclusively via `save_secret` (`SecretStore::set_secret`).
   - `connectors.config_json` and `app_settings` store only Keychain key identifiers (for example `byok_secret_key`, `secret_key`, `signing_secret_key`, `password_secret_key`).
   - All HTTP and SMTP error paths pass through `redact_known_secrets` before persisting `last_error` or emitting logs.
2. **Sequential STT / LLM Execution**:
   - `AudioInferencePipeline::stop()` unloads the STT engine before returning.
   - `InsightsEngine::generate_for_meeting` rejects execution if `stt_is_loaded == true`.
   - `OpenAiCompatibleLlmClient` injects `"keep_alive": "0"` on Ollama requests so RAM is released right after completion.
3. **Bounded Streaming Buffers**:
   - `SpeechChunker` drops silence frames outside active speech and caps voiced bursts at `max_burst_ms = 30_000` (`480_000` samples per channel at 16 kHz), ensuring bounded RAM across 30-minute+ dual-channel sessions.

---

## 4. Verification Matrix

| Check | Scope | Backing Command |
| --- | --- | --- |
| Integrity | Repository integrity, secret-pattern scan, English-only code/docs check | `python3 scripts/check_ci.py integrity` |
| Static Compile | Python bytecode, Rust offline compilation, TypeScript check | `python3 scripts/check_ci.py compile` |
| Full Suite | Full Rust test suite + Vitest UI suite | `python3 scripts/check_ci.py test_all` |
| Phase 1 | SQLite FTS5 schema, crash recovery, state machine transitions | `cargo test --offline phase1_` |
| Phase 2 | Dual-channel `.wav` capture, Silero VAD, 15-30s chunking, STT unload | `cargo test --offline phase2_` |
| Phase 3 | Strict Section 4 JSON schema, repair retries, `keep_alive: "0"`, BYOK redaction | `cargo test --offline phase3_` |
| Phase 4 | Keychain `SecretStore`, Level 1/2 connectors, idempotency, retries | `cargo test --offline phase4_` |
| Phase 5 | Frontend `typecheck`/`lint`/`test`/`build` + `commands.rs` + `tests/e2e_pipeline.rs` (`phase5_`) | `python3 scripts/check_ci.py phase5` |
| Runtime Acceptance | Live Web App & Sync API `/health`, 422 PII guard, telemetry ingest, `/s/:id`, SPA HTML | `python3 scripts/verify_runtime_acceptance.py` |
