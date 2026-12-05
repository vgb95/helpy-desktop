# Helpy Release Engineering Plan (v0.4.0)

## Release Scope & Artifacts
- **Desktop Client (`Helpy.app` / `.dmg`)**: Tauri v2 macOS desktop bundle (`ai.helpy.desktop`, version `0.4.0`) incorporating the zero-setup Local Runtime Manager (`helpy-compact-local` / `helpy-pro-local` pack architecture), SQLite WAL persistence, Keychain secret isolation, and bilingual (`en` / `es`) UI v4.
- **Enterprise Offline Runtime Pack (`scripts/bundle_local_runtime.py`)**: Deterministic local model staging & SHA-256 manifest verification so EU and ZDR-strict organizations deploy without external Ollama installation or terminal setup.
- **Helpy Web App & Multi-Tenant Sync API (`webapp/`)**: Live SPA + HTTP API (`/health`, paid pricing catalog, EU/ZDR Tier-1 Edge Telemetry ingest rejecting raw transcripts with `422`, team overview aggregation, and shareable recap links).

## Pre-Release Verification Checklist
1. **Static & Integrity (`G0`, `G1`, `G2`, `G3`)**: Clean Python, Rust, TypeScript, and ESLint checks; zero secrets in code, logs, or SQLite.
2. **Core & UI Suites (`P1`–`P5`, `V2_1`–`V2_3`, `V3_1`–`V3_2`, `V4_1`–`V4_3`, `G4`)**: Full Rust unit + E2E tests and React UI test suites pass without relaxed assertions.
3. **Runtime Acceptance (`V4_2`)**: Live boot of `webapp/server/index.mjs`, `/health` HTTP 200 verification, Tier-1 telemetry ingest & PII rejection check, and SPA delivery check.
4. **Solid Product Readiness (`G12` + `asf.product.product_readiness`)**: `VERSION`, `RELEASE.md`, `SPEC-CRITIQUE`, `AC-PROD` / `AC-ADE` / `AC-GATES`, and `README.md` sections verified.

## Rollback Strategy
- Desktop installations preserve SQLite `helpy.db` backward compatibility via additive `#[serde(default)]` settings fields and idempotent WAL configuration.
- Previous release artifacts can be restored by checking out the prior release tag (`feat/v0.3-commercial-ux` at `af79a36`) and rebuilding `Helpy.app`.
