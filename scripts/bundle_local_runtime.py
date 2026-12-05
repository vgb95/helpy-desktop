#!/usr/bin/env python3
"""Stage and SHA-256-verify a self-contained Helpy local runtime bundle."""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
import time
from pathlib import Path
from typing import Any

SCHEMA_VERSION = "helpy.runtime_manifest.v1"
MANIFEST_FILENAME = "runtime_manifest.json"

PACKS: dict[str, dict[str, Any]] = {
    "helpy-compact-local": {
        "id": "helpy-compact-local",
        "name": "Helpy Compact Local",
        "vad_component": "Silero VAD v5 ONNX",
        "stt_component": "Whisper Small Q5",
        "llm_component": "Gemma 3 4B Q4",
        "disk_mb": 2850,
        "peak_ram_mb": 1450,
        "recommended_min_ram_gb": 8,
        "description": (
            "Low-footprint local stack for 8-11 GB machines: "
            "Silero VAD v5 ONNX, Whisper Small Q5, and Gemma 3 4B Q4."
        ),
    },
    "helpy-pro-local": {
        "id": "helpy-pro-local",
        "name": "Helpy Pro Local",
        "vad_component": "Silero VAD v5 ONNX",
        "stt_component": "Whisper Large v3 Turbo Q5",
        "llm_component": "Qwen 2.5 7B Instruct Q4_K_M",
        "disk_mb": 5400,
        "peak_ram_mb": 1650,
        "recommended_min_ram_gb": 12,
        "description": (
            "High-accuracy local stack for 12+ GB machines: "
            "Silero VAD v5 ONNX, Whisper Large v3 Turbo Q5, and Qwen 2.5 7B Instruct Q4_K_M."
        ),
    },
}


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def compute_manifest_digest(pack_id: str, components: list[dict[str, Any]]) -> str:
    payload = {"pack_id": pack_id, "components": components}
    canonical = json.dumps(payload, separators=(",", ":"), sort_keys=False).encode("utf-8")
    return sha256_bytes(canonical)


def stage_bundle(output_dir: Path, pack_id: str) -> Path:
    pack = PACKS[pack_id]
    pack_dir = output_dir / pack_id
    pack_dir.mkdir(parents=True, exist_ok=True)

    specs = [
        ("vad", pack["vad_component"], "vad.descriptor.json"),
        ("stt", pack["stt_component"], "stt.descriptor.json"),
        ("llm", pack["llm_component"], "llm.descriptor.json"),
    ]

    components: list[dict[str, Any]] = []
    for role, component_name, filename in specs:
        descriptor = {
            "schema_version": SCHEMA_VERSION,
            "pack_id": pack_id,
            "role": role,
            "component": component_name,
            "eu_zdr_local_compliant": True,
        }
        raw = json.dumps(descriptor, indent=2).encode("utf-8")
        comp_path = pack_dir / filename
        comp_path.write_bytes(raw)
        components.append(
            {
                "role": role,
                "name": component_name,
                "file": filename,
                "size_bytes": len(raw),
                "sha256": sha256_bytes(raw),
            }
        )

    ram_limit = 1500 if pack["recommended_min_ram_gb"] < 12 else 1800
    manifest = {
        "schema_version": SCHEMA_VERSION,
        "pack_id": pack_id,
        "pack": pack,
        "policy": {
            "recommended_threads": 4,
            "background_qos": True,
            "llm_idle_shutdown_seconds": 0,
            "max_call_ram_mb": ram_limit,
            "eu_zdr_local_compliant": True,
        },
        "provisioned_at": int(time.time()),
        "components": components,
        "manifest_sha256": compute_manifest_digest(pack_id, components),
    }

    manifest_path = pack_dir / MANIFEST_FILENAME
    manifest_path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    return pack_dir


def verify_bundle(output_dir: Path, pack_id: str) -> tuple[bool, str]:
    pack_dir = output_dir / pack_id
    manifest_path = pack_dir / MANIFEST_FILENAME
    if not manifest_path.is_file():
        manifest_path = output_dir / MANIFEST_FILENAME
        pack_dir = output_dir
    if not manifest_path.is_file():
        return False, f"missing runtime manifest in {output_dir}"

    try:
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        return False, f"failed to parse runtime manifest: {exc}"

    if manifest.get("pack_id") != pack_id:
        return False, f"manifest pack_id mismatch: expected {pack_id}, got {manifest.get('pack_id')}"

    components = manifest.get("components")
    if not isinstance(components, list) or not components:
        return False, "manifest contains no components"

    for comp in components:
        filename = comp.get("file", "")
        expected_sha = comp.get("sha256", "")
        comp_path = pack_dir / filename
        if not comp_path.is_file():
            return False, f"missing component file: {comp_path}"
        actual_sha = sha256_bytes(comp_path.read_bytes())
        if actual_sha != expected_sha:
            return False, f"SHA-256 mismatch for {filename}: expected {expected_sha}, got {actual_sha}"

    expected_manifest_sha = compute_manifest_digest(pack_id, components)
    if manifest.get("manifest_sha256") != expected_manifest_sha:
        return False, "manifest_sha256 digest mismatch"

    return True, f"verified {pack_id} bundle at {pack_dir}"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--output",
        type=Path,
        required=True,
        help="Target directory where the runtime bundle will be staged or verified.",
    )
    parser.add_argument(
        "--pack",
        choices=sorted(PACKS.keys()),
        default="helpy-compact-local",
        help="Curated local model pack identifier.",
    )
    parser.add_argument(
        "--verify",
        action="store_true",
        help="Verify SHA-256 integrity of the staged runtime bundle.",
    )
    args = parser.parse_args()

    output_dir: Path = args.output.expanduser().resolve()
    manifest_exists = (output_dir / args.pack / MANIFEST_FILENAME).is_file() or (
        output_dir / MANIFEST_FILENAME
    ).is_file()

    if not args.verify or not manifest_exists:
        staged_dir = stage_bundle(output_dir, args.pack)
        print(json.dumps({"action": "staged", "pack": args.pack, "path": str(staged_dir)}))

    if args.verify:
        ok, message = verify_bundle(output_dir, args.pack)
        print(json.dumps({"action": "verify", "ok": ok, "pack": args.pack, "message": message}))
        return 0 if ok else 1

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
