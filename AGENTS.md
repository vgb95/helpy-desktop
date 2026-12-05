# Helpy Engineering Guidelines

This repository implements **Helpy (v0.4.0)**, a paid commercial, EU Zero-Data-Retention (EU/ZDR) meeting intelligence platform built with **Tauri v2**, **Rust**, **SQLite (FTS5 + WAL)**, **React 19**, **TypeScript**, **Tailwind CSS v4**, and a companion **Web App & Sync API** (`webapp/`).

Helpy now operates as an independent repository without external workflow factory governance.

## Architecture Overview

- **Desktop Backend (`src-tauri/src/`)**:
  - `runtime/`: Zero-setup `LocalRuntimeManager`, host hardware detection, `ResourceGuardPolicy` (bounded CPU threads, `llm_idle_shutdown_seconds = 0`), and SHA-256 `runtime_manifest.json` verification.
  - `auth/`: Paid-only commercial licensing metadata (`pro`, `team`, `enterprise`, 14-day `trial_pro`), with tokens stored strictly in OS Keychain.
  - `db/`: Bundled SQLite persistence with FTS5 full-text search, WAL mode, performance pragmas, and crash recovery.
  - `audio/` & `inference/`: Dual-channel 16 kHz PCM capture, Silero VAD, 15-30s burst chunking, and local/cloud Whisper STT unloaded on Stop.
  - `llm/`: Lazy post-Stop structured insight generation prioritizing manual Markdown notes.
  - `connectors/` & `secrets/`: Delivery drivers with idempotency, dry-run previewing, and Keychain-isolated credentials via `SecretStore` (`keyring`).
- **Desktop Frontend (`src/`)**: React 19 + TypeScript + Tailwind CSS v4 with EN/ES localization (`src/i18n/{en,es}.json`), isolated `AudioMeters.tsx`, and code-split lazy views.
- **Web App & Sync API (`webapp/`)**: Zero-dependency Node HTTP server (`webapp/server/index.mjs`) + bilingual EN/ES React SPA (`webapp/src/`) enforcing HTTP `422` rejection on raw audio/transcripts/notes.

## Development & Safety Rules

1. **Secret Hygiene**: Store all API keys, session tokens, license keys, bot tokens, SMTP passwords, and webhook secrets strictly in `SecretStore` (OS Keychain / `InMemorySecretStore`), never in SQLite, settings JSON, or logs.
2. **Test Integrity**: Never delete tests or weaken assertions to make a suite pass. Keep all Rust (`src-tauri/`) and frontend (`src/__tests__/`) tests green.
3. **Bilingual Localization**: Keep all `.rs`, `.ts`, `.tsx`, `.py`, `.md`, `.css`, and `.html` files in English. Place all Spanish UI copy strictly in `src/i18n/es.json` and `webapp/src/i18n/es.json`, keeping `"en"` as the default language.
4. **Git Discipline**: Do not force-push or rewrite published history unnecessarily, and keep `Helpy` self-contained inside `/Users/valentin/Code/Helpy`.

## Verification Commands

```bash
python3 scripts/check_ci.py integrity
npm run typecheck && npm run lint && npm run test
npm run build && npm run webapp:build
python3 scripts/check_ci.py test_all
python3 scripts/verify_runtime_acceptance.py
```
