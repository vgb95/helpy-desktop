#!/usr/bin/env python3
"""Build a native visual macOS Drag-to-Applications DMG installer for Helpy."""
from __future__ import annotations

import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parent.parent
PACKAGE_JSON = ROOT / "package.json"
APP_BUNDLE = ROOT / "src-tauri" / "target" / "release" / "bundle" / "macos" / "Helpy.app"
UNINSTALL_SCRIPT = ROOT / "scripts" / "Uninstall Helpy.command"
OUT_DIR = ROOT / "src-tauri" / "target" / "release" / "bundle" / "dmg"


SWIFT_BG_RENDERER = r'''
import AppKit
import Foundation

let args = CommandLine.arguments
guard args.count >= 2 else {
    fputs("Usage: bg_gen <output_png>\n", stderr)
    exit(2)
}
let outPath = args[1]
let width = 640
let height = 420
let scale = 2
let pxWidth = width * scale
let pxHeight = height * scale

guard let rep = NSBitmapImageRep(
    bitmapDataPlanes: nil,
    pixelsWide: pxWidth,
    pixelsHigh: pxHeight,
    bitsPerSample: 8,
    samplesPerPixel: 4,
    hasAlpha: true,
    isPlanar: false,
    colorSpaceName: .deviceRGB,
    bytesPerRow: 0,
    bitsPerPixel: 0
) else {
    exit(1)
}
rep.size = NSSize(width: width, height: height)

NSGraphicsContext.saveGraphicsState()
guard let ctx = NSGraphicsContext(bitmapImageRep: rep) else {
    exit(1)
}
NSGraphicsContext.current = ctx
let cg = ctx.cgContext

func rgba(_ r: CGFloat, _ g: CGFloat, _ b: CGFloat, _ a: CGFloat = 1.0) -> NSColor {
    return NSColor(srgbRed: r / 255.0, green: g / 255.0, blue: b / 255.0, alpha: a)
}

// Warm Anarlog canvas (#FAF9F6)
rgba(250, 249, 246).setFill()
NSBezierPath(rect: NSRect(x: 0, y: 0, width: width, height: height)).fill()

// Subtle radial accent top-right
cg.saveGState()
let topCard = NSBezierPath(roundedRect: NSRect(x: 24, y: 92, width: width - 48, height: 248), xRadius: 24, yRadius: 24)
rgba(255, 255, 255).setFill()
topCard.fill()
rgba(229, 229, 227).setStroke()
topCard.lineWidth = 1.2
topCard.stroke()
cg.restoreGState()

// Title & instruction centered in top header band (AppKit origin is bottom-left)
let titleStyle = NSMutableParagraphStyle()
titleStyle.alignment = .center

let titleAttrs: [NSAttributedString.Key: Any] = [
    .font: NSFont.systemFont(ofSize: 22, weight: .bold),
    .foregroundColor: rgba(24, 22, 19),
    .paragraphStyle: titleStyle,
]
NSString(string: "Install Helpy").draw(in: NSRect(x: 40, y: 368, width: width - 80, height: 30), withAttributes: titleAttrs)

let subAttrs: [NSAttributedString.Key: Any] = [
    .font: NSFont.systemFont(ofSize: 12.5, weight: .medium),
    .foregroundColor: rgba(111, 108, 102),
    .paragraphStyle: titleStyle,
]
NSString(string: "Drag Helpy into your Applications folder").draw(in: NSRect(x: 40, y: 348, width: width - 80, height: 20), withAttributes: subAttrs)

// Clean directional pill + arrow centered between Helpy (x=170) and Applications (x=470) at Finder y=195 -> AppKit y=225
let arrowY: CGFloat = 225.0
let arrowColor = rgba(10, 102, 255, 0.85)
let path = NSBezierPath()
path.lineWidth = 3.0
path.lineCapStyle = .round
path.lineJoinStyle = .round
path.move(to: NSPoint(x: 274, y: arrowY))
path.line(to: NSPoint(x: 364, y: arrowY))
path.move(to: NSPoint(x: 350, y: arrowY + 11))
path.line(to: NSPoint(x: 366, y: arrowY))
path.line(to: NSPoint(x: 350, y: arrowY - 11))
arrowColor.setStroke()
path.stroke()

// Footer tray cue for clean uninstaller
let footAttrs: [NSAttributedString.Key: Any] = [
    .font: NSFont.systemFont(ofSize: 10.5, weight: .regular),
    .foregroundColor: rgba(138, 134, 127),
    .paragraphStyle: titleStyle,
]
NSString(string: "Clean uninstaller included below to remove Helpy and local temp files").draw(in: NSRect(x: 40, y: 12, width: width - 80, height: 18), withAttributes: footAttrs)

NSGraphicsContext.restoreGraphicsState()

guard let pngData = rep.representation(using: .png, properties: [:]) else {
    exit(1)
}
try pngData.write(to: URL(fileURLWithPath: outPath))
'''


def _dir_size_mb(path: Path) -> int:
    total = 0
    for root, _dirs, files in os.walk(path, followlinks=False):
        for name in files:
            fp = Path(root) / name
            try:
                if not fp.is_symlink():
                    total += fp.stat().st_size
            except OSError:
                pass
    return max(64, int(total / (1024 * 1024)) + 1)


def _generate_background_png(dest_png: Path) -> bool:
    swift_bin = shutil.which("swift") or "/usr/bin/swift"
    if not Path(swift_bin).exists():
        return False
    dest_png.parent.mkdir(parents=True, exist_ok=True)
    res = subprocess.run(
        [swift_bin, "-", str(dest_png)],
        input=SWIFT_BG_RENDERER,
        text=True,
        capture_output=True,
        check=False,
    )
    return res.returncode == 0 and dest_png.exists()


def _attach_rw_dmg(rw_dmg: Path) -> Path:
    proc = subprocess.run(
        [
            "/usr/bin/hdiutil",
            "attach",
            str(rw_dmg),
            "-readwrite",
            "-noverify",
            "-noautoopen",
        ],
        capture_output=True,
        text=True,
        check=True,
    )
    for line in proc.stdout.splitlines():
        match = re.search(r"(/Volumes/[^\t\n]+)", line)
        if match:
            return Path(match.group(1).strip())
    raise RuntimeError(f"Could not find mounted volume in hdiutil output:\n{proc.stdout}")


def _apply_finder_layout(volume_name: str, has_bg: bool) -> str:
    bg_clause = (
        'set background picture of viewOptions to file ".background:background.png"'
        if has_bg
        else ""
    )
    script = f'''
tell application "Finder"
    tell disk "{volume_name}"
        open
        set current view of container window to icon view
        set toolbar visible of container window to false
        set statusbar visible of container window to false
        set the bounds of container window to {{180, 140, 820, 560}}
        set viewOptions to the icon view options of container window
        set arrangement of viewOptions to not arranged
        set icon size of viewOptions to 112
        set text size of viewOptions to 13
        {bg_clause}
        try
            set position of item "Helpy.app" of container window to {{170, 195}}
        end try
        try
            set position of item "Applications" of container window to {{470, 195}}
        end try
        try
            set position of item "Uninstall Helpy.command" of container window to {{320, 338}}
        end try
        update without registering applications
        delay 1
        close
    end tell
end tell
'''
    try:
        res = subprocess.run(
            ["/usr/bin/osascript", "-e", script],
            capture_output=True,
            text=True,
            timeout=25,
            check=False,
        )
        if res.returncode == 0:
            return "applied"
        return f"skipped ({res.stderr.strip()[:120]})"
    except Exception as exc:  # noqa: BLE001
        return f"skipped ({exc})"


def _detach_volume(mount_point: Path) -> None:
    subprocess.run(["/bin/sync"], check=False)
    for attempt in range(4):
        cmd = ["/usr/bin/hdiutil", "detach", str(mount_point)]
        if attempt >= 2:
            cmd.append("-force")
        res = subprocess.run(cmd, capture_output=True, text=True, check=False)
        if res.returncode == 0:
            return
        time.sleep(1.5)
    subprocess.run(
        ["/usr/bin/hdiutil", "detach", str(mount_point), "-force"],
        check=True,
    )


def main() -> int:
    if not APP_BUNDLE.exists():
        print(f"Missing Helpy.app bundle at {APP_BUNDLE}", file=sys.stderr)
        return 1

    pkg = json.loads(PACKAGE_JSON.read_text(encoding="utf-8"))
    version = pkg.get("version", "1.0.0")
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    out_dmg = OUT_DIR / f"Helpy_{version}_aarch64.dmg"
    if out_dmg.exists():
        out_dmg.unlink()

    with tempfile.TemporaryDirectory(prefix="helpy_dmg_stage_") as tmp:
        tmp_path = Path(tmp)
        stage = tmp_path / "stage"
        stage.mkdir(parents=True, exist_ok=True)
        rw_dmg = tmp_path / "Helpy_rw.dmg"

        shutil.copytree(APP_BUNDLE, stage / "Helpy.app", symlinks=True)
        signed_app = stage / "Helpy.app"
        identity = os.environ.get("HELPY_CODESIGN_IDENTITY", "-")
        # Clear quarantine/resource xattrs and sign nested binaries inside-out with stable bundle identifier.
        subprocess.run(["/usr/bin/xattr", "-cr", str(signed_app)], check=False)
        nested_targets: list[Path] = []
        for pattern in ("*.dylib", "*.so"):
            nested_targets.extend(sorted(signed_app.rglob(pattern)))
        for exe_name in ("llama-server", "whisper-cli"):
            nested_targets.extend(sorted(signed_app.rglob(exe_name)))
        for target in nested_targets:
            if target.is_file() and not target.is_symlink():
                subprocess.run(
                    ["/usr/bin/codesign", "--force", "--sign", identity, str(target)],
                    check=False,
                )
        subprocess.run(
            [
                "/usr/bin/codesign",
                "--force",
                "--deep",
                "--sign",
                identity,
                "--identifier",
                "ai.helpy.desktop",
                str(signed_app),
            ],
            check=True,
        )
        os.symlink("/Applications", stage / "Applications")
        if UNINSTALL_SCRIPT.exists():
            uninstall_dst = stage / "Uninstall Helpy.command"
            shutil.copy2(UNINSTALL_SCRIPT, uninstall_dst)
            os.chmod(uninstall_dst, 0o755)

        has_bg = _generate_background_png(stage / ".background" / "background.png")
        vol_icon_src = APP_BUNDLE / "Contents" / "Resources" / "icon.icns"
        if vol_icon_src.exists():
            shutil.copy2(vol_icon_src, stage / ".VolumeIcon.icns")

        alloc_mb = _dir_size_mb(stage) + 120
        subprocess.run(
            [
                "/usr/bin/hdiutil",
                "create",
                "-srcfolder",
                str(stage),
                "-volname",
                "Helpy",
                "-fs",
                "HFS+",
                "-fsargs",
                "-c c=64,a=16,e=16",
                "-format",
                "UDRW",
                "-size",
                f"{alloc_mb}m",
                str(rw_dmg),
            ],
            check=True,
        )

        mount_point = _attach_rw_dmg(rw_dmg)
        finder_layout = "skipped"
        try:
            setfile = "/usr/bin/SetFile"
            if Path(setfile).exists():
                if (mount_point / ".VolumeIcon.icns").exists():
                    subprocess.run([setfile, "-a", "C", str(mount_point)], check=False)
                if (mount_point / ".background").exists():
                    subprocess.run([setfile, "-a", "V", str(mount_point / ".background")], check=False)
            if (mount_point / ".background").exists():
                subprocess.run(["/usr/bin/chflags", "hidden", str(mount_point / ".background")], check=False)
            if (mount_point / ".VolumeIcon.icns").exists():
                subprocess.run(["/usr/bin/chflags", "hidden", str(mount_point / ".VolumeIcon.icns")], check=False)

            finder_layout = _apply_finder_layout(mount_point.name, has_bg)
            time.sleep(1)
        finally:
            _detach_volume(mount_point)

        subprocess.run(
            [
                "/usr/bin/hdiutil",
                "convert",
                str(rw_dmg),
                "-format",
                "UDZO",
                "-imagekey",
                "zlib-level=9",
                "-o",
                str(out_dmg),
            ],
            check=True,
        )

    size_mb = round(out_dmg.stat().st_size / (1024 * 1024), 2)
    print(
        json.dumps(
            {
                "ok": True,
                "dmg_path": str(out_dmg),
                "size_mb": size_mb,
                "background_png": has_bg,
                "finder_layout": finder_layout,
            }
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
