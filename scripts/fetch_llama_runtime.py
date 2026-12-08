#!/usr/bin/env python3
"""Fetch prebuilt macOS ARM64 llama-server and Metal dylibs from ggml-org/llama.cpp releases."""

from __future__ import annotations

import json
import os
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile
import urllib.request
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BIN_DIR = ROOT / "src-tauri" / "resources" / "runtime" / "bin"
GITHUB_RELEASES_URL = "https://api.github.com/repos/ggml-org/llama.cpp/releases?per_page=10"


def select_macos_arm64_asset(releases: list[dict]) -> tuple[str, str, str]:
    preferred_suffixes = (
        "bin-macos-arm64.tar.gz",
        "bin-macos-arm64.zip",
    )
    for release_json in releases:
        tag = str(release_json.get("tag_name", "unknown"))
        assets = release_json.get("assets", [])
        for suffix in preferred_suffixes:
            for asset in assets:
                name = str(asset.get("name", ""))
                url = str(asset.get("browser_download_url", ""))
                if name.endswith(suffix) and url:
                    return tag, name, url
    raise RuntimeError("No bin-macos-arm64 archive found in recent ggml-org/llama.cpp releases")


def download_to_path(url: str, dest: Path) -> None:
    req = urllib.request.Request(
        url,
        headers={
            "User-Agent": "helpy-builder/0.6.0",
            "Accept": "application/octet-stream",
        },
    )
    with urllib.request.urlopen(req, timeout=180) as resp, dest.open("wb") as handle:
        shutil.copyfileobj(resp, handle)


def extract_runtime_files(archive_path: Path, asset_name: str, out_dir: Path) -> None:
    with tempfile.TemporaryDirectory() as extract_tmp:
        tmp_root = Path(extract_tmp)
        if asset_name.endswith(".tar.gz") or asset_name.endswith(".tgz"):
            with tarfile.open(archive_path, "r:gz") as tf:
                tf.extractall(tmp_root)
        elif asset_name.endswith(".zip"):
            with zipfile.ZipFile(archive_path, "r") as zf:
                zf.extractall(tmp_root)
        else:
            raise RuntimeError(f"Unsupported archive format: {asset_name}")

        out_dir.mkdir(parents=True, exist_ok=True)
        found_server = False
        for item in sorted(tmp_root.rglob("*")):
            if not item.is_file() and not item.is_symlink():
                continue
            name = item.name
            is_server = name == "llama-server"
            is_lib = name.endswith(".dylib") or name.endswith(".metal") or name.endswith(".metallib")
            if not (is_server or is_lib):
                continue
            target = out_dir / name
            if target.exists() or target.is_symlink():
                target.unlink()
            if item.is_symlink():
                link_target = os.readlink(item)
                os.symlink(link_target, target)
            else:
                shutil.copy2(item, target)
                mode = target.stat().st_mode
                target.chmod(mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH | stat.S_IRUSR | stat.S_IRGRP | stat.S_IROTH)
            if is_server:
                found_server = True

        if not found_server:
            raise RuntimeError("Extracted archive did not contain llama-server binary")


def clear_quarantine_and_verify(bin_dir: Path) -> str:
    subprocess.run(["/usr/bin/xattr", "-cr", str(bin_dir)], check=False, capture_output=True)
    server_bin = bin_dir / "llama-server"
    env = os.environ.copy()
    env["DYLD_LIBRARY_PATH"] = str(bin_dir)
    env["DYLD_FALLBACK_LIBRARY_PATH"] = str(bin_dir)
    proc = subprocess.run(
        [str(server_bin), "--version"],
        env=env,
        capture_output=True,
        text=True,
        timeout=20,
    )
    output = (proc.stdout + "\n" + proc.stderr).strip()
    if proc.returncode != 0:
        raise RuntimeError(f"llama-server --version failed ({proc.returncode}): {output}")
    return output


def main() -> int:
    BIN_DIR.mkdir(parents=True, exist_ok=True)
    server_bin = BIN_DIR / "llama-server"
    if "--force" not in sys.argv and server_bin.is_file():
        try:
            ver = clear_quarantine_and_verify(BIN_DIR)
            print(json.dumps({"ok": True, "cached": True, "version": ver}))
            return 0
        except Exception:
            pass

    req = urllib.request.Request(
        GITHUB_RELEASES_URL,
        headers={
            "User-Agent": "helpy-builder/0.6.0",
            "Accept": "application/vnd.github+json",
        },
    )
    with urllib.request.urlopen(req, timeout=30) as resp:
        releases = json.loads(resp.read().decode("utf-8"))

    tag, asset_name, asset_url = select_macos_arm64_asset(releases)

    with tempfile.TemporaryDirectory() as tmp_dir:
        archive_path = Path(tmp_dir) / asset_name
        download_to_path(asset_url, archive_path)
        extract_runtime_files(archive_path, asset_name, BIN_DIR)

    version_out = clear_quarantine_and_verify(BIN_DIR)
    files = sorted(p.name for p in BIN_DIR.iterdir() if p.name != ".gitkeep")
    print(
        json.dumps(
            {
                "ok": True,
                "release": tag,
                "asset": asset_name,
                "files": files,
                "version": version_out,
            },
            indent=2,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
