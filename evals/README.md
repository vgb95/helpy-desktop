# Evals

```bash
bash evals/run.sh
```

Needs `llama-server`, `whisper-cli`, `ffmpeg` (`brew install llama.cpp whisper-cpp ffmpeg`), the macOS voices Samantha, Daniel and Mónica, and two models in `evals/models/`:

| File | Source | Size |
|---|---|---|
| `Qwen2.5-7B-Instruct-Q4_K_M.gguf` | `huggingface.co/bartowski/Qwen2.5-7B-Instruct-GGUF` | 4.7 GB |
| `ggml-large-v3-turbo-q5_0.bin` | `huggingface.co/ggerganov/whisper.cpp` | 574 MB |

These are the models the app picks on an Apple Silicon Mac with 16 GB or more.

Other models: `LLM_MODEL=path STT_MODEL=path bash evals/run.sh`. `REPEATS` (default 3) and `CTX` (default 4096, the app's value) can be overridden too.

## What is measured

**Insight extraction** uses the app's own prompt, schema, validator and HTTP client, with up to two repair retries, on the synthetic meetings in `meetings.json` (English, Spanish, small talk with nothing to extract, and one long meeting). The clock is fixed so relative dates are deterministic. Action items and decisions are matched by keyword, one to one.

**Transcription** is word error rate with the same `whisper-cli` decoding flags as the app, on the sentences in `stt.json`.

## Limits

- Seven meetings and six sentences: good for catching regressions, too small to rank models.
- Speech is synthesized with `say`, so the error rate is optimistic compared with real calls. VAD and chunking are not exercised.
- Keyword matching can miss a correct paraphrase. The script prints every output so misses can be checked by hand.
