<div align="center">

# Helpy

**The open-source AI meeting assistant that runs on your Mac.**

No bot joins your call. No account. No license key. No subscription.

[Download](https://github.com/vgb95/helpy-desktop/releases/latest) · [Build from source](#build-from-source) · [Follow @VG18_](https://x.com/VG18_)

![MIT license](https://img.shields.io/badge/license-MIT-blue) ![macOS 13+](https://img.shields.io/badge/macOS-13%2B-black) ![Apple Silicon](https://img.shields.io/badge/Apple_Silicon-arm64-black) ![Built with Tauri](https://img.shields.io/badge/Tauri_v2-Rust_%2B_React-orange)

<img src="docs/img/home.png" alt="Helpy showing meeting notes next to a transcript split into Me and Others" width="900">

<sub>UI shown with demo data.</sub>

</div>

## Why

Most meeting note takers send a bot into your call and your audio to someone else's servers. Helpy captures your microphone and your Mac's system audio directly, and can transcribe and summarize everything locally.

## Features

- **Bot-free capture.** Your mic and system audio are recorded as separate tracks, so the transcript knows what *you* said and what *others* said.
- **Local AI.** [whisper.cpp](https://github.com/ggml-org/whisper.cpp) for transcription and [llama.cpp](https://github.com/ggml-org/llama.cpp) running Qwen 2.5 for insights. No Ollama or terminal setup.
- **Cloud if you want it.** Bring your own API key for faster transcription or stronger summaries.
- **Structured insights.** Summary, decisions, action items and risks. Your own notes take priority over the transcript.
- **Searchable history.** SQLite full-text search and an "Ask Helpy" chat over past meetings.
- **Connectors.** Send follow-ups to Slack, Teams, Telegram, WhatsApp, email, Jira, Linear, Markdown or a webhook.
- **Secrets in the macOS Keychain**, never in the database or logs.
- English and Spanish UI.

## Install

1. Download the `.dmg` from the [latest release](https://github.com/vgb95/helpy-desktop/releases/latest) and drag Helpy to Applications.
2. The app is not notarized by Apple, so macOS will block the first launch. Open **System Settings > Privacy & Security** and choose **Open Anyway**.
3. Grant microphone and screen/system audio recording permissions when asked.

### Models

Models are **not** inside the installer. Helpy downloads them from Hugging Face the first time you set up Local AI, picking a pack for your Mac:

| Your Mac | Language model | Download |
| --- | --- | --- |
| Apple Silicon, 16 GB or more | Qwen 2.5 7B | about 4.7 GB |
| 12 to 15 GB | Qwen 2.5 3B | about 2 GB |
| Less than 12 GB | Qwen 2.5 1.5B | about 1.1 GB |

A Whisper model (60 to 575 MB) is downloaded as well.

Model weights have their own licenses. In particular, Qwen 2.5 3B is released under the non-commercial Qwen Research license; the 1.5B and 7B models are Apache 2.0.

## How it works

```
mic + system audio -> 16 kHz PCM -> voice activity detection -> chunked Whisper STT
                                                                      |
your Markdown notes (take priority) ----------------------------------+
                                                                      v
                                   local or cloud LLM -> schema-validated JSON
                                                                      v
                                 SQLite (FTS5) -> search, memory recall, connectors
```

The language model is only loaded after you press Stop, so your calls stay light on CPU and RAM.

**Stack:** Tauri v2, Rust, SQLite (FTS5 + WAL), React 19, TypeScript, Tailwind CSS v4.

## Build from source

Requirements: macOS on Apple Silicon, Xcode Command Line Tools, Node.js 20+, Rust, and `brew install whisper-cpp`.

```bash
npm install
python3 scripts/fetch_llama_runtime.py
python3 scripts/fetch_whisper_runtime.py
npm run desktop:build -- --bundles app
```

The app is written to `src-tauri/target/release/bundle/macos/Helpy.app`.

`npm run desktop:dev` runs the native app. `npm run dev` runs the UI alone in the browser with mock data.

## Tests and evals

```bash
npm run typecheck && npm run lint && npm run test
cargo test --manifest-path src-tauri/Cargo.toml
```

[`evals/`](evals/README.md) holds a harness that measures insight quality (precision and recall) and transcription accuracy (word error rate) against the app's real prompts.

## Known limitations

- Apple Silicon only.
- Very long meetings may exceed the local model's context window.
- Shareable recap links and team sync need a companion server that is not part of this repository. Everything else works without it.

## Contributing

Issues and pull requests are welcome. If Helpy is useful to you, a star helps others find it.

## License

[MIT](LICENSE). Made by [@VG18_](https://x.com/VG18_).
