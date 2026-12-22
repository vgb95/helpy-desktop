#!/usr/bin/env bash
# Usage: bash evals/run.sh
# Needs llama-server, whisper-cli and ffmpeg (brew install llama.cpp whisper-cpp ffmpeg) and macOS `say`.
# Models are read from $MODELS_DIR; override with LLM_MODEL / STT_MODEL.
set -euo pipefail
cd "$(dirname "$0")/.."

MODELS_DIR="${MODELS_DIR:-evals/models}"
LLM_MODEL="${LLM_MODEL:-$MODELS_DIR/Qwen2.5-7B-Instruct-Q4_K_M.gguf}"
STT_MODEL="${STT_MODEL:-$MODELS_DIR/ggml-large-v3-turbo-q5_0.bin}"
REPEATS="${REPEATS:-3}"
CTX="${CTX:-4096}" # what the app passes to llama-server
PORT=8099

for f in "$LLM_MODEL" "$STT_MODEL"; do
  [ -f "$f" ] || { echo "missing model: $f (see evals/README.md)" >&2; exit 1; }
done

work="$(mktemp -d)"
server=""
trap '[ -n "$server" ] && kill "$server" 2>/dev/null; rm -rf "$work"' EXIT
eval_bin() { cargo run --quiet --release --manifest-path src-tauri/Cargo.toml --example eval -- "$@"; }

i=0
while IFS=$'\t' read -r voice text; do
  say -v "$voice" -o "$work/$i.aiff" "$text"
  ffmpeg -loglevel error -i "$work/$i.aiff" -ar 16000 -ac 1 "$work/$i.wav"
  i=$((i + 1))
done < <(python3 -c 'import json; [print(c["voice"], c["text"], sep="\t") for c in json.load(open("evals/stt.json"))]')
eval_bin stt "$STT_MODEL" "$work"

llama-server --model "$LLM_MODEL" --host 127.0.0.1 --port "$PORT" --ctx-size "$CTX" \
  --parallel 1 --n-gpu-layers 99 >"$work/llama.log" 2>&1 &
server=$!
until curl -sf "http://127.0.0.1:$PORT/health" >/dev/null; do
  kill -0 "$server" 2>/dev/null || { tail -20 "$work/llama.log" >&2; exit 1; }
  sleep 1
done
eval_bin llm "http://127.0.0.1:$PORT/v1" "$(basename "$LLM_MODEL" .gguf)" "$REPEATS"
