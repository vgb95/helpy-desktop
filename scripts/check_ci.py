#!/usr/bin/env python3
"""Standalone local CI runner for Helpy build, lint, integrity, and test suites."""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CARGO_MANIFEST = ROOT / "src-tauri" / "Cargo.toml"
CARGO_HOME = ROOT / ".toolchain" / "cargo"

SECRET_PATTERNS = [
    re.compile(r"sk-[A-Za-z0-9]{20,}"),
    re.compile(r"ghp_[A-Za-z0-9]{20,}"),
    re.compile(r"xox[baprs]-[A-Za-z0-9-]{10,}"),
    re.compile(r"-----BEGIN [A-Z ]*PRIVATE KEY-----"),
]

# Non-ASCII Spanish characters or common Spanish UI/comment markers prohibited in repo code/docs.
DISALLOWED_SPANISH_MARKERS = re.compile(
    r"[áéíóúüñÁÉÍÓÚÜÑ¿¡]|"
    r"\b(Reunión|Transcripción|Notas|Ajustes|Historial|Resumen|Decisiones|Pendiente|Guardar|Enviar)\b"
)


def build_env() -> dict[str, str]:
    cargo_bin = Path.home() / ".cargo" / "bin"
    toolchain_bin = ROOT / ".toolchain" / "bin"
    base_path = os.environ.get("PATH", "/usr/bin:/bin")
    path_parts = [str(toolchain_bin), str(cargo_bin), "/usr/local/bin", "/opt/homebrew/bin", base_path]
    CARGO_HOME.mkdir(parents=True, exist_ok=True)
    return {
        "PATH": ":".join(path_parts),
        "HOME": os.environ.get("HOME", ""),
        "USER": os.environ.get("USER", "helpy"),
        "LANG": "en_US.UTF-8",
        "LC_ALL": "en_US.UTF-8",
        "CI": "1",
        "CARGO_HOME": str(CARGO_HOME),
        "CARGO_NET_OFFLINE": "true",
        "TMPDIR": os.environ.get("TMPDIR", "/tmp"),
    }


def run_cmd(argv: list[str], cwd: Path = ROOT, timeout: int = 540) -> tuple[int, str]:
    try:
        proc = subprocess.run(
            argv,
            cwd=str(cwd),
            env=build_env(),
            shell=False,
            capture_output=True,
            text=True,
            errors="replace",
            timeout=timeout,
        )
        combined = (proc.stdout + "\n" + proc.stderr).strip()
        return proc.returncode, combined[-6000:]
    except (OSError, subprocess.SubprocessError) as exc:
        return 1, str(exc)


def check_integrity() -> tuple[bool, dict[str, object]]:
    errors: list[str] = []
    if not (ROOT / ".git").exists():
        errors.append("missing .git directory")
    code, out = run_cmd(["git", "rev-parse", "--is-inside-work-tree"])
    if code != 0 or out.strip() != "true":
        errors.append("not inside a git work tree")

    scan_dirs = [ROOT / "src", ROOT / "src-tauri" / "src", ROOT / "scripts", ROOT / "docs", ROOT / "webapp" / "src"]
    scan_files = [ROOT / "README.md", ROOT / "AGENTS.md"]
    files_to_scan: list[Path] = [p for p in scan_files if p.is_file()]
    for directory in scan_dirs:
        if directory.is_dir():
            for p in sorted(directory.rglob("*")):
                if p.is_file() and p.suffix in {".rs", ".ts", ".tsx", ".css", ".html", ".py", ".md", ".m", ".h"}:
                    files_to_scan.append(p)

    for file_path in files_to_scan:
        rel = file_path.relative_to(ROOT).as_posix()
        try:
            content = file_path.read_text(encoding="utf-8")
        except (OSError, UnicodeError) as exc:
            errors.append(f"unreadable file {rel}: {exc}")
            continue
        for pat in SECRET_PATTERNS:
            if pat.search(content):
                errors.append(f"secret-like pattern found in {rel}")
        if rel != "scripts/check_ci.py" and DISALLOWED_SPANISH_MARKERS.search(content):
            errors.append(f"non-English text detected in {rel}")

    return not errors, {"check": "integrity", "ok": not errors, "scanned_files": len(files_to_scan), "errors": errors}


def check_phase_rust(filter_prefix: str, required_files: list[str]) -> tuple[bool, dict[str, object]]:
    missing = [rel for rel in required_files if not (ROOT / rel).exists()]
    if missing:
        return False, {"check": filter_prefix, "ok": False, "missing_files": missing}
    if not CARGO_MANIFEST.is_file():
        return False, {"check": filter_prefix, "ok": False, "error": "missing src-tauri/Cargo.toml"}
    code, output = run_cmd(
        ["cargo", "test", "--manifest-path", str(CARGO_MANIFEST), "--offline", filter_prefix],
        timeout=540,
    )
    passed_count = len(re.findall(r"test .* \.\.\. ok", output))
    ok = code == 0 and passed_count > 0
    return ok, {
        "check": filter_prefix,
        "ok": ok,
        "exit_code": code,
        "passed_tests": passed_count,
        "output": output,
    }


def _check_ui_and_rust(
    check_name: str,
    rust_prefix: str,
    required_files: list[str],
    rust_step_key: str,
) -> tuple[bool, dict[str, object]]:
    steps = [
        ("typecheck", ["npm", "run", "typecheck"]),
        ("lint", ["npm", "run", "lint"]),
        ("ui_test", ["npm", "run", "test"]),
        ("build", ["npm", "run", "build"]),
    ]
    results: dict[str, object] = {}
    for name, argv in steps:
        code, output = run_cmd(argv, timeout=300)
        results[name] = {"ok": code == 0, "exit_code": code, "output": output[-2000:]}
        if code != 0:
            return False, {"check": check_name, "ok": False, "failed_step": name, "steps": results}

    rust_ok, rust_report = check_phase_rust(rust_prefix, required_files)
    results[rust_step_key] = rust_report
    return rust_ok, {"check": check_name, "ok": rust_ok, "steps": results}


def check_phase5() -> tuple[bool, dict[str, object]]:
    return _check_ui_and_rust(
        "phase5",
        "phase5_",
        [
            "src/App.tsx",
            "src-tauri/src/commands.rs",
            "src-tauri/tests/e2e_pipeline.rs",
        ],
        "rust_e2e",
    )


def check_phase_v02_p3() -> tuple[bool, dict[str, object]]:
    return _check_ui_and_rust(
        "v02_p3",
        "v02_p3_",
        [
            "src/components/OnboardingModal.tsx",
            "src/components/CommandPalette.tsx",
            "src/components/AnalyticsPanel.tsx",
            "src/__tests__/V02Features.test.tsx",
            "src-tauri/src/commands.rs",
        ],
        "rust_v02_p3",
    )


def check_phase_v03_p2() -> tuple[bool, dict[str, object]]:
    return _check_ui_and_rust(
        "v03_p2",
        "v03_p2_",
        [
            "src/components/AuthGate.tsx",
            "src/components/Sidebar.tsx",
            "src/components/AdminConsoleView.tsx",
            "src/components/OnboardingModal.tsx",
            "src/__tests__/V03Features.test.tsx",
            "src-tauri/src/commands.rs",
        ],
        "rust_v03_p2",
    )


def check_phase_v04_p2() -> tuple[bool, dict[str, object]]:
    required_files = [
        "webapp/server/index.mjs",
        "webapp/src/App.tsx",
        "webapp/src/i18n/en.json",
        "webapp/src/i18n/es.json",
        "scripts/verify_runtime_acceptance.py",
    ]
    missing = [rel for rel in required_files if not (ROOT / rel).exists()]
    if missing:
        return False, {"check": "v04_p2", "ok": False, "missing_files": missing}

    build_code, build_out = run_cmd(["npm", "run", "webapp:build"], timeout=300)
    if build_code != 0:
        return False, {
            "check": "v04_p2",
            "ok": False,
            "failed_step": "webapp_build",
            "output": build_out[-3000:],
        }

    rt_code, rt_out = run_cmd(
        ["python3", "scripts/verify_runtime_acceptance.py"],
        timeout=180,
    )
    ok = rt_code == 0
    return ok, {
        "check": "v04_p2",
        "ok": ok,
        "webapp_build": {"ok": True, "output": build_out[-1500:]},
        "runtime_acceptance": {"ok": ok, "exit_code": rt_code, "output": rt_out[-2500:]},
    }


def check_phase_v04_p3() -> tuple[bool, dict[str, object]]:
    ok, report = _check_ui_and_rust(
        "v04_p3",
        "v04_p3_",
        [
            "src/i18n/en.json",
            "src/i18n/es.json",
            "src/i18n/index.tsx",
            "src/components/AudioMeters.tsx",
            "src/__tests__/V04Features.test.tsx",
            "src-tauri/src/commands.rs",
            "VERSION",
            "RELEASE.md",
        ],
        "rust_v04_p3",
    )
    return ok, report


def check_compile() -> tuple[bool, dict[str, object]]:
    py_code, py_out = run_cmd(["python3", "-m", "compileall", "-q", "scripts"])
    rust_code, rust_out = run_cmd(
        ["cargo", "check", "--manifest-path", str(CARGO_MANIFEST), "--tests", "--offline"],
        timeout=540,
    )
    ts_code, ts_out = run_cmd(["npm", "run", "typecheck"], timeout=300)
    ok = py_code == 0 and rust_code == 0 and ts_code == 0
    return ok, {
        "check": "compile",
        "ok": ok,
        "python": py_code == 0,
        "rust": rust_code == 0,
        "typescript": ts_code == 0,
        "output": "\n".join(x for x in (py_out, rust_out, ts_out) if x)[-4000:],
    }


def check_test_all() -> tuple[bool, dict[str, object]]:
    rust_code, rust_out = run_cmd(
        ["cargo", "test", "--manifest-path", str(CARGO_MANIFEST), "--offline"],
        timeout=540,
    )
    ui_code, ui_out = run_cmd(["npm", "run", "test"], timeout=300)
    ok = rust_code == 0 and ui_code == 0
    return ok, {
        "check": "test_all",
        "ok": ok,
        "rust_exit_code": rust_code,
        "ui_exit_code": ui_code,
        "output": (rust_out + "\n" + ui_out)[-5000:],
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "check",
        choices=[
            "integrity",
            "phase1",
            "phase2",
            "phase3",
            "phase4",
            "phase5",
            "v02_p1",
            "v02_p2",
            "v02_p3",
            "v03_p1",
            "v03_p2",
            "v04_p1",
            "v04_p2",
            "v04_p3",
            "compile",
            "test_all",
        ],
    )
    args = parser.parse_args()

    if args.check == "integrity":
        ok, report = check_integrity()
    elif args.check == "phase1":
        ok, report = check_phase_rust("phase1_", [
            "src-tauri/Cargo.toml",
            "src-tauri/src/db/migrations.rs",
            "src-tauri/src/domain/state_machine.rs",
        ])
    elif args.check == "phase2":
        ok, report = check_phase_rust("phase2_", [
            "src-tauri/src/audio/mod.rs",
            "src-tauri/src/inference/mod.rs",
            "tests/fixtures/sample_meeting_me.wav",
            "tests/fixtures/sample_meeting_others.wav",
        ])
    elif args.check == "phase3":
        ok, report = check_phase_rust("phase3_", [
            "src-tauri/src/llm/mod.rs",
            "src-tauri/src/llm/schema.rs",
        ])
    elif args.check == "phase4":
        ok, report = check_phase_rust("phase4_", [
            "src-tauri/src/secrets/mod.rs",
            "src-tauri/src/connectors/mod.rs",
        ])
    elif args.check == "phase5":
        ok, report = check_phase5()
    elif args.check == "v02_p1":
        ok, report = check_phase_rust("v02_p1_", [
            "src-tauri/src/llm/client.rs",
            "src-tauri/src/inference/stt.rs",
            "src-tauri/src/commands.rs",
        ])
    elif args.check == "v02_p2":
        ok, report = check_phase_rust("v02_p2_", [
            "src-tauri/src/detector/mod.rs",
            "src-tauri/src/calendar/mod.rs",
            "src-tauri/src/analytics/mod.rs",
            "src-tauri/macos/eventkit_calendar.m",
        ])
    elif args.check == "v02_p3":
        ok, report = check_phase_v02_p3()
    elif args.check == "v03_p1":
        ok, report = check_phase_rust("v03_p1_", [
            "src-tauri/src/auth/mod.rs",
            "src-tauri/src/simulator/mod.rs",
            "src-tauri/src/commands.rs",
        ])
    elif args.check == "v03_p2":
        ok, report = check_phase_v03_p2()
    elif args.check == "v04_p1":
        ok, report = check_phase_rust("v04_p1_", [
            "src-tauri/src/runtime/mod.rs",
            "src-tauri/src/db/mod.rs",
            "src-tauri/src/commands.rs",
            "scripts/bundle_local_runtime.py",
        ])
    elif args.check == "v04_p2":
        ok, report = check_phase_v04_p2()
    elif args.check == "v04_p3":
        ok, report = check_phase_v04_p3()
    elif args.check == "compile":
        ok, report = check_compile()
    else:
        ok, report = check_test_all()

    print(json.dumps(report, sort_keys=True, ensure_ascii=False))
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
