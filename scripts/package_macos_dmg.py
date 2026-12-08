#!/usr/bin/env python3
"""Package Helpy.app, Applications symlink, and Uninstall Helpy.command into a compressed macOS DMG."""

from __future__ import annotations

import json
import os
import shutil
import stat
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
APP_PATH = ROOT / "src-tauri" / "target" / "release" / "bundle" / "macos" / "Helpy.app"
DMG_DIR = ROOT / "src-tauri" / "target" / "release" / "bundle" / "dmg"
UNINSTALL_SRC = ROOT / "scripts" / "uninstall_helpy.command"


def read_bundle_version() -> str:
    pkg = json.loads((ROOT / "package.json").read_text(encoding="utf-8"))
    return str(pkg.get("version", "0.7.0")).strip()


def main() -> int:
    if not APP_PATH.is_dir():
        raise FileNotFoundError(f"Missing built app bundle at {APP_PATH}")
    if not UNINSTALL_SRC.is_file():
        raise FileNotFoundError(f"Missing uninstaller script at {UNINSTALL_SRC}")

    version = read_bundle_version()
    DMG_DIR.mkdir(parents=True, exist_ok=True)
    out_dmg = DMG_DIR / f"Helpy_{version}_aarch64.dmg"
    if out_dmg.exists():
        out_dmg.unlink()

    with tempfile.TemporaryDirectory(prefix="helpy_dmg_stage_") as tmp_dir:
        stage_root = Path(tmp_dir)
        staged_app = stage_root / "Helpy.app"
        shutil.copytree(APP_PATH, staged_app, symlinks=True)

        apps_link = stage_root / "Applications"
        os.symlink("/Applications", apps_link)

        staged_uninstall = stage_root / "Uninstall Helpy.command"
        shutil.copy2(UNINSTALL_SRC, staged_uninstall)
        mode = staged_uninstall.stat().st_mode
        staged_uninstall.chmod(
            mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH | stat.S_IRUSR | stat.S_IRGRP | stat.S_IROTH
        )

        subprocess.run(
            [
                "/usr/bin/hdiutil",
                "create",
                "-volname",
                "Helpy",
                "-srcfolder",
                str(stage_root),
                "-ov",
                "-format",
                "UDZO",
                str(out_dmg),
            ],
            check=True,
        )

    size_mb = round(out_dmg.stat().st_size / (1024 * 1024), 2)
    print(json.dumps({"ok": True, "dmg": str(out_dmg), "size_mb": size_mb}, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
