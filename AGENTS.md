# Agent Instructions — Helpy (MVP v0.1)

This repository implements **Helpy (MVP v0.1)**, a local-first, privacy-by-default desktop meeting assistant built with Tauri v2, Rust, SQLite (FTS5), React 19, TypeScript, and Tailwind CSS.

## Autonomous Software Factory (ASF) Governance

This project is governed by ASF v0.4.0 installed at `/Users/valentin/Code/autonomous-software-factory`:

1. Persistent workflow state lives under `.workflow/` (`state.json`, `tasks.json`, `acceptance.json`, `gates.json`, `config.json`, `execution/`, `evidence/`).
2. The Gate Runner is deterministic (`scripts/run_gate.py` in ASF). Never invoke ad-hoc shell commands as gate substitutes; register all gates in `.workflow/gates.json` and execute them by `gate_id`:
   `python3 /Users/valentin/Code/autonomous-software-factory/scripts/run_gate.py --root . <GATE_ID>`
3. Asynchronous workers are recorded 1-to-1 in ASF `ExecutionLedger` and `FileBridge` (`scripts/t3_bridge_cli.py`). Maximum 2 concurrent workers, maximum 3 remediation attempts per issue.
4. Prohibited actions: deleting tests to achieve green gates, weakening assertions, hiding errors, ignoring failing gates, or declaring `COMPLETE` without human approval and verified JSONL evidence.
5. Never modify `main`, never push to remotes, never configure remotes, never deploy, and never store secrets, tokens, or passwords in SQLite, `config_json`, git files, or logs.

## Language and Security Policy

- All code, UI strings, comments, tests, documentation, and `README.md` in this repository MUST be in English.
- All credentials (Telegram bot tokens, Teams webhooks, SMTP app passwords, generic webhook HMAC secrets, WhatsApp/BYOK API keys) MUST be stored via the OS Keychain (`SecretStore` / `keyring`) and never persisted in SQLite or printed in logs.
