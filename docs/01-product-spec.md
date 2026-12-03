# Helpy (MVP v0.1) — Product & Technical Specification

## 1. Vision and Design Principles

Helpy is a lightweight desktop application (menu bar + minimalist window) that captures system audio and microphone input during meetings and conversations without joining calls as a bot. When a meeting stops, Helpy combines the local transcript with the user's manual notes to generate structured insights, actionable follow-up suggestions, and deterministic deliveries to external connectors.

Design principles:
- **Local-first and privacy by default**: Audio, transcripts, and inference run locally. Nothing leaves the machine unless explicitly dispatched via a user-configured connector.
- **Zero wasted resources during calls**: Only audio capture, Silero VAD, and chunked STT run during `RECORDING`. The LLM is never loaded into RAM during a call (lazy loading on Stop and explicit unloading afterward).
- **Human-in-the-loop (Hybrid notes)**: Manual Markdown notes written by the user take top priority over raw transcript text when generating insights.
- **Extensible connector architecture**: All integrations implement `DeliveryConnector` with retries, idempotency, and dry-run support.

## 2. Technology Stack

- **Core Desktop**: Tauri v2 (Rust backend + React 19 + TypeScript + Tailwind CSS).
- **Local Database**: SQLite (`rusqlite` bundled) with FTS5 full-text search (schema prepared for `sqlite-vec` in v0.2).
- **Audio Capture (`AudioCapturer` trait)**:
  - macOS (Priority 1): ScreenCaptureKit (`channel: "others"`) + AVFoundation/`cpal` (`channel: "me"`).
  - Windows / Linux: Trait abstraction ready for WASAPI Loopback / PipeWire without altering business logic.
  - Deterministic `.wav` mock capturer for CI and offline tests.
- **Local AI Pipeline (`InferenceProvider`)**:
  - VAD: Silero VAD (ONNX on CPU) to discard silence before transcription.
  - STT: Local `whisper.cpp` / `mlx-whisper` (configurable `large-v3-turbo` Q5 or `small` Q5) processing 15-30s voice bursts and unloading on Stop.
  - LLM: OpenAI-compatible HTTP client targeting local Ollama / `llama-server` (`qwen2.5:7b-instruct-q4_K_M` or `gemma3:4b`), with optional BYOK remote API support in settings.
- **Secrets Management**: OS native Keychain (`keyring`) for tokens, passwords, and webhook secrets; never stored in plaintext in SQLite or logs.

## 3. Meeting State Machine

`IDLE -> RECORDING -> FINALIZING_TRANSCRIPT -> GENERATING_INSIGHTS -> READY_FOR_REVIEW -> DISPATCHING -> COMPLETED` (or `FAILED` with retry from `last_valid_status`).

## 4. Strict LLM Output JSON Schema

Fields: `title`, `language` (`es | en | auto`), `executive_summary`, `key_decisions`, `action_items` (`task`, `owner: me | other | unassigned`, `due_hint`, `priority: high | medium | low`), `follow_up_suggestions` (`type: email_draft | chat_message | question_unresolved | risk_alert`, `title`, `suggested_content`), `open_questions`.

## 5. Delivery Connectors

- **Level 1 (MVP)**: Telegram Bot API (`MarkdownV2`), Microsoft Teams Incoming/Workflows Webhook (Adaptive Card), Universal Email (SMTP via `lettre` + zero-credential `.eml` / `mailto:` draft), Local Markdown / Obsidian folder with YAML frontmatter, Generic HMAC-SHA256 Webhook.
- **Level 2 (V1 Scaffolds/Drivers)**: WhatsApp decoupled drivers (Meta Cloud API + Personal/Local Evolution API / WAHA + `https://wa.me/?text=` 1-click link), Gmail API & Microsoft Graph OAuth2 PKCE config traits.

## 6. MVP Acceptance Criteria

1. Records dual-channel mic + system audio for 30 minutes within ~1.5 GB RAM and bounded CPU.
2. LLM loads only after Stop and unloads (`keep_alive: "0"`) immediately after generating insights.
3. Manual user notes are explicitly prioritized and reflected in the generated executive summary.
4. Dispatching the same meeting twice to the same connector is idempotent (`meeting_id + connector_id + payload_hash`) unless manually forced.
5. Zero tokens, passwords, or secrets appear in logs or SQLite `.db` files.
6. Entire codebase, UI, comments, and `README.md` are in English.
