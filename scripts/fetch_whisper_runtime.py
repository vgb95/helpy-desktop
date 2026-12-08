#!/usr/bin/env python3
"""Bundle relocatable macOS ARM64 whisper-cli and Metal dylibs into Helpy resources."""

from __future__ import annotations

import json
import os
import shutil
import stat
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
WHISPER_DIR = ROOT / "src-tauri" / "resources" / "runtime" / "whisper"


def find_brew_whisper_cli() -> Path:
    candidates: list[Path] = []
    for formula in ("whisper-cpp", "whisper.cpp"):
        proc = subprocess.run(
            ["brew", "--prefix", formula],
            capture_output=True,
            text=True,
            check=False,
        )
        if proc.returncode == 0 and proc.stdout.strip():
            prefix = Path(proc.stdout.strip())
            candidates.append(prefix / "bin" / "whisper-cli")
            candidates.append(prefix / "bin" / "whisper-cpp")

    candidates.extend(
        [
            Path("/opt/homebrew/opt/whisper-cpp/bin/whisper-cli"),
            Path("/opt/homebrew/opt/whisper.cpp/bin/whisper-cli"),
            Path("/opt/homebrew/bin/whisper-cli"),
            Path("/usr/local/opt/whisper-cpp/bin/whisper-cli"),
        ]
    )

    for cand in candidates:
        if cand.is_file():
            return cand.resolve()

    which_cli = shutil.which("whisper-cli")
    if which_cli:
        return Path(which_cli).resolve()

    raise RuntimeError(
        "whisper-cli not found. Install it first via: brew install whisper-cpp"
    )


def list_non_system_dylibs(binary_path: Path) -> list[str]:
    proc = subprocess.run(
        ["/usr/bin/otool", "-L", str(binary_path)],
        capture_output=True,
        text=True,
        check=True,
    )
    deps: list[str] = []
    for line in proc.stdout.splitlines()[1:]:
        stripped = line.strip()
        if not stripped:
            continue
        dep = stripped.split(" (", 1)[0].strip()
        if dep.startswith("/usr/lib/") or dep.startswith("/System/"):
            continue
        if dep.startswith("@"):
            continue
        deps.append(dep)
    return deps


def resolve_rpath_or_brew_lib(dep_str: str, owner_path: Path) -> Path | None:
    p = Path(dep_str)
    if p.is_file():
        return p.resolve()

    if dep_str.startswith("@rpath/") or dep_str.startswith("@loader_path/"):
        basename = Path(dep_str).name
        search_dirs = [
            owner_path.parent,
            owner_path.parent.parent / "lib",
            owner_path.parent.parent / "libexec" / "lib",
            Path("/opt/homebrew/lib"),
            Path("/opt/homebrew/opt/whisper-cpp/lib"),
            Path("/opt/homebrew/opt/whisper-cpp/libexec/lib"),
            Path("/opt/homebrew/opt/ggml/lib"),
        ]
        for sd in search_dirs:
            candidate = sd / basename
            if candidate.is_file():
                return candidate.resolve()
    return None


def collect_dependencies(root_bin: Path) -> tuple[list[Path], dict[str, str]]:
    """Returns (all dylib files to copy, mapping from original install path -> staged basename)."""
    to_visit: list[Path] = [root_bin]
    visited_bins: set[Path] = set()
    staged_libs: dict[str, Path] = {}
    install_rewrites: dict[str, str] = {}

    while to_visit:
        current = to_visit.pop(0)
        if current in visited_bins:
            continue
        visited_bins.add(current)

        proc = subprocess.run(
            ["/usr/bin/otool", "-L", str(current)],
            capture_output=True,
            text=True,
            check=True,
        )
        for line in proc.stdout.splitlines()[1:]:
            stripped = line.strip()
            if not stripped:
                continue
            dep_str = stripped.split(" (", 1)[0].strip()
            if dep_str.startswith("/usr/lib/") or dep_str.startswith("/System/"):
                continue
            resolved = resolve_rpath_or_brew_lib(dep_str, current)
            if resolved is None:
                continue
            # Avoid bundling own LC_ID_DYLIB self-entry twice
            if resolved == current.resolve():
                install_rewrites[dep_str] = resolved.name
                continue
            lib_name = resolved.name
            install_rewrites[dep_str] = lib_name
            if lib_name not in staged_libs:
                staged_libs[lib_name] = resolved
                to_visit.append(resolved)

    return sorted(staged_libs.values(), key=lambda p: p.name), install_rewrites


def rewrite_and_sign(target_dir: Path, rewrites: dict[str, str]) -> None:
    files = [
        p
        for p in target_dir.iterdir()
        if p.is_file()
        and (p.name == "whisper-cli" or p.name.endswith(".dylib") or p.name.endswith(".so"))
    ]

    for item in files:
        mode = item.stat().st_mode
        item.chmod(mode | stat.S_IWUSR | stat.S_IRUSR | stat.S_IXUSR | stat.S_IRGRP | stat.S_IXGRP | stat.S_IROTH | stat.S_IXOTH)

    for item in files:
        if item.name.endswith(".dylib") or item.name.endswith(".so"):
            subprocess.run(
                ["/usr/bin/install_name_tool", "-id", f"@loader_path/{item.name}", str(item)],
                check=False,
                capture_output=True,
            )

        proc = subprocess.run(
            ["/usr/bin/otool", "-L", str(item)],
            capture_output=True,
            text=True,
            check=True,
        )
        for line in proc.stdout.splitlines()[1:]:
            stripped = line.strip()
            if not stripped:
                continue
            dep_str = stripped.split(" (", 1)[0].strip()
            if dep_str.startswith("/usr/lib/") or dep_str.startswith("/System/"):
                continue
            target_name = rewrites.get(dep_str) or Path(dep_str).name
            if (target_dir / target_name).is_file():
                new_ref = f"@loader_path/{target_name}"
                if dep_str != new_ref:
                    subprocess.run(
                        ["/usr/bin/install_name_tool", "-change", dep_str, new_ref, str(item)],
                        check=False,
                        capture_output=True,
                    )

    subprocess.run(["/usr/bin/xattr", "-cr", str(target_dir)], check=False, capture_output=True)
    for item in files:
        subprocess.run(
            ["/usr/bin/codesign", "--force", "--sign", "-", str(item)],
            check=True,
            capture_output=True,
        )


def verify_whisper_cli(target_dir: Path) -> str:
    cli_bin = target_dir / "whisper-cli"
    env = os.environ.copy()
    env["DYLD_LIBRARY_PATH"] = str(target_dir)
    env["DYLD_FALLBACK_LIBRARY_PATH"] = str(target_dir)
    proc = subprocess.run(
        [str(cli_bin), "--help"],
        env=env,
        capture_output=True,
        text=True,
        timeout=20,
    )
    if proc.returncode != 0:
        raise RuntimeError(
            f"whisper-cli --help failed ({proc.returncode}): {proc.stdout}\n{proc.stderr}"
        )
    lines = (proc.stdout + "\n" + proc.stderr).strip().splitlines()
    return lines[0] if lines else "whisper-cli OK"


def main() -> int:
    WHISPER_DIR.mkdir(parents=True, exist_ok=True)
    cli_bin = WHISPER_DIR / "whisper-cli"
    if "--force" not in sys.argv and cli_bin.is_file():
        try:
            ver = verify_whisper_cli(WHISPER_DIR)
            print(json.dumps({"ok": True, "cached": True, "banner": ver}))
            return 0
        except Exception:
            pass

    src_cli = find_brew_whisper_cli()
    libs, rewrites = collect_dependencies(src_cli)

    for existing in WHISPER_DIR.iterdir():
        if existing.name != ".gitkeep":
            if existing.is_dir():
                shutil.rmtree(existing)
            else:
                existing.unlink()

    shutil.copy2(src_cli, cli_bin)
    for lib in libs:
        shutil.copy2(lib, WHISPER_DIR / lib.name)
        if lib.name.startswith("libggml-base."):
            alias_1 = WHISPER_DIR / "libggml-base.1.dylib"
            if not alias_1.exists():
                shutil.copy2(lib, alias_1)

    # Copy ggml dynamic backend plugins (*.so: Metal, BLAS, CPU variants) so whisper-cli works on fresh Macs
    plugin_roots = {
        Path("/opt/homebrew/opt/ggml/libexec"),
        Path("/opt/homebrew/Cellar/ggml"),
        src_cli.parent.parent / "libexec",
    }
    for lib in libs:
        plugin_roots.add(lib.parent.parent / "libexec")
        plugin_roots.add(lib.parent)

    for p_root in sorted(plugin_roots):
        if not p_root.is_dir():
            continue
        for candidate in p_root.rglob("libggml-*.so"):
            dest = WHISPER_DIR / candidate.name
            if not dest.exists():
                shutil.copy2(candidate, dest)

    # Also copy any metallib next to whisper-cli / libggml if shipped separately
    for extra_root in {src_cli.parent, src_cli.parent.parent / "lib", *(p.parent for p in libs)}:
        if not extra_root.is_dir():
            continue
        for extra in extra_root.iterdir():
            if extra.is_file() and (extra.suffix in {".metal", ".metallib"}):
                dest = WHISPER_DIR / extra.name
                if not dest.exists():
                    shutil.copy2(extra, dest)

    rewrite_and_sign(WHISPER_DIR, rewrites)
    banner = verify_whisper_cli(WHISPER_DIR)
    staged = sorted(
        (
            {"name": p.name, "bytes": p.stat().st_size}
            for p in WHISPER_DIR.iterdir()
            if p.name != ".gitkeep"
        ),
        key=lambda item: str(item["name"]),
    )
    print(
        json.dumps(
            {
                "ok": True,
                "source_cli": str(src_cli),
                "banner": banner,
                "staged_files": staged,
            },
            indent=2,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
