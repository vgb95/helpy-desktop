# Helpy Release Engineering Plan (v0.4.0)

## Release Scope & Artifacts
- **Desktop Client (`Helpy.app` / `.dmg`)**: Tauri v2 macOS desktop bundle (`ai.helpy.desktop`, version `0.4.0`) incorporating the zero-setup Local Runtime Manager (`helpy-compact-local` / `helpy-pro-local` pack architecture), SQLite WAL persistence, Keychain secret isolation, and bilingual (`en` / `es`) UI v4.
- **Enterprise Offline Runtime Pack (`scripts/bundle_local_runtime.py`)**: Deterministic local model staging & SHA-256 manifest verification so EU and ZDR-strict organizations deploy without external Ollama installation or terminal setup.
- **Companion Web App (`helpy-webapp`)**: Maintained in its own repository (`/Users/valentin/Code/Helpy-WebApp`) serving `/health`, paid pricing catalog, EU/ZDR Tier-1 Edge Telemetry ingest (`422` PII guard), team overview aggregation, and `/s/:id` shareable recaps.

## Pre-Release Verification Checklist
1. **Static & Integrity**: `python3 scripts/check_ci.py integrity` and `python3 scripts/check_ci.py compile` pass with zero secrets in code, logs, or SQLite.
2. **Full Rust & UI Suites**: `python3 scripts/check_ci.py test_all` (all Rust unit/integration tests and React Vitest suites) plus `npm run lint` and `npm run build` pass without relaxed assertions.
3. **Companion Web Runtime Acceptance**: Verified independently in `helpy-webapp` via `npm run test:acceptance`.
4. **Release Artifacts & Bundle**: `VERSION` (`0.4.0`), `RELEASE.md`, `README.md`, and `npm run desktop:build -- --bundles app -- --offline` (`Helpy.app`) are verified up to date.

## Rollback Strategy
- Desktop installations preserve SQLite `helpy.db` backward compatibility via additive `#[serde(default)]` settings fields and idempotent WAL configuration.
- Previous release artifacts can be restored by checking out the prior release tag (`feat/v0.3-commercial-ux` at `af79a36`) and rebuilding `Helpy.app`.
