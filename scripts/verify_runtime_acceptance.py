#!/usr/bin/env python3
"""Live runtime acceptance suite for Helpy Commercial Web App and Sync API."""

from __future__ import annotations

import json
import os
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SERVER_ENTRY = ROOT / "webapp" / "server" / "index.mjs"


def allocate_ephemeral_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
        sock.bind(("127.0.0.1", 0))
        return int(sock.getsockname()[1])


def http_request(
    url: str,
    *,
    method: str = "GET",
    payload: dict[str, object] | None = None,
    timeout: float = 5.0,
) -> tuple[int, str, dict[str, str]]:
    data = None
    headers: dict[str, str] = {}
    if payload is not None:
        data = json.dumps(payload).encode("utf-8")
        headers["Content-Type"] = "application/json"

    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            body = resp.read().decode("utf-8", errors="replace")
            return resp.status, body, dict(resp.headers.items())
    except urllib.error.HTTPError as err:
        body = err.read().decode("utf-8", errors="replace")
        return err.code, body, dict(err.headers.items())


def wait_for_health(base_url: str, proc: subprocess.Popen[str], timeout_secs: float = 15.0) -> dict[str, object]:
    deadline = time.monotonic() + timeout_secs
    last_error = ""
    while time.monotonic() < deadline:
        if proc.poll() is not None:
            stderr_out = proc.stderr.read() if proc.stderr else ""
            raise RuntimeError(f"Server exited early with code {proc.returncode}: {stderr_out}")
        try:
            status, body, _ = http_request(f"{base_url}/health", timeout=1.5)
            if status == 200:
                parsed = json.loads(body)
                if parsed.get("ok") is True:
                    return parsed
        except Exception as exc:  # noqa: BLE001
            last_error = str(exc)
        time.sleep(0.15)
    raise RuntimeError(f"Timed out waiting for /health at {base_url}: {last_error}")


def main() -> int:
    if not SERVER_ENTRY.is_file():
        print(json.dumps({"ok": False, "error": f"Missing {SERVER_ENTRY}"}))
        return 1

    dist_index = ROOT / "webapp" / "dist" / "index.html"
    if not dist_index.is_file():
        print(json.dumps({"ok": False, "error": f"Missing built SPA at {dist_index}"}))
        return 1

    port = allocate_ephemeral_port()
    base_url = f"http://127.0.0.1:{port}"

    with tempfile.TemporaryDirectory(prefix="helpy_webapp_acceptance_") as tmp_dir:
        env = os.environ.copy()
        env["HOST"] = "127.0.0.1"
        env["PORT"] = str(port)
        env["HELPY_WEBAPP_DATA_DIR"] = tmp_dir

        proc = subprocess.Popen(
            ["node", str(SERVER_ENTRY)],
            cwd=str(ROOT),
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        try:
            health = wait_for_health(base_url, proc)

            # 1. Commercial pricing: zero free tier, 3 paid plans
            status, pricing_raw, _ = http_request(f"{base_url}/api/v1/pricing")
            assert status == 200, f"Expected 200 for /api/v1/pricing, got {status}"
            pricing = json.loads(pricing_raw)
            assert pricing.get("zero_free_tier") is True, f"zero_free_tier not True: {pricing}"
            plans = pricing.get("plans", [])
            assert len(plans) == 3, f"Expected 3 paid plans, got {len(plans)}"
            for plan in plans:
                assert plan.get("id") != "starter", f"Unexpected free/starter plan: {plan}"
                monthly = plan.get("price_monthly_per_seat", plan.get("price_monthly", 0))
                assert isinstance(monthly, (int, float)) and monthly > 0, f"Invalid price in {plan}"

            # 2. Auth login validation + commercial session token
            bad_status, _, _ = http_request(
                f"{base_url}/api/v1/auth/login",
                method="POST",
                payload={"email": "not-an-email", "plan": "pro"},
            )
            assert bad_status == 400, f"Expected 400 for invalid email, got {bad_status}"

            auth_status, auth_raw, _ = http_request(
                f"{base_url}/api/v1/auth/login",
                method="POST",
                payload={"email": "admin@acme-corp.io", "plan": "enterprise", "trial": False},
            )
            assert auth_status == 200, f"Expected 200 for commercial login, got {auth_status}"
            auth_data = json.loads(auth_raw)
            assert auth_data.get("token"), "Missing signed token in auth login response"
            assert auth_data.get("session", {}).get("plan") == "enterprise"

            # 3. Tier 1 privacy rejection (422 on transcript_segments)
            reject_status, reject_raw, _ = http_request(
                f"{base_url}/api/v1/telemetry/ingest",
                method="POST",
                payload={
                    "org_name": "Acme Corp",
                    "user_email": "rep@acme-corp.io",
                    "transcript_segments": [{"speaker": "Me", "text": "Confidential"}],
                },
            )
            assert reject_status == 422, f"Expected 422 for transcript_segments, got {reject_status}: {reject_raw}"

            # 4. Valid Tier 1 telemetry ingest increases org totals
            ov_before_status, ov_before_raw, _ = http_request(f"{base_url}/api/v1/team/overview")
            assert ov_before_status == 200, f"Expected 200 for overview before ingest, got {ov_before_status}"
            ov_before = json.loads(ov_before_raw)
            before_meetings = int(ov_before["total_meetings"])

            ingest_status, ingest_raw, _ = http_request(
                f"{base_url}/api/v1/telemetry/ingest",
                method="POST",
                payload={
                    "organization": "Acme Corp",
                    "plan": "enterprise",
                    "user_email": "acceptance.rep@acme-corp.io",
                    "user_display_name": "Acceptance Rep",
                    "telemetry": {
                        "total_meetings": 5,
                        "total_call_minutes": 140.0,
                        "avg_talk_to_listen_ratio": 0.43,
                        "action_completion_rate": 0.9,
                        "avg_speed_to_follow_up_seconds": 120.0,
                        "total_dispatches_sent": 4,
                        "tracker_keyword_counts": [{"keyword": "security", "match_count": 3}],
                    },
                },
            )
            assert ingest_status == 200, f"Expected 200 for valid telemetry ingest, got {ingest_status}: {ingest_raw}"
            ingest_receipt = json.loads(ingest_raw)
            assert ingest_receipt.get("synced") is True

            ov_after_status, ov_after_raw, _ = http_request(f"{base_url}/api/v1/team/overview")
            assert ov_after_status == 200
            ov_after = json.loads(ov_after_raw)
            after_meetings = int(ov_after["total_meetings"])
            assert after_meetings == before_meetings + 5, (
                f"Expected total_meetings to increase from {before_meetings} to {before_meetings + 5}, got {after_meetings}"
            )

            # 5. Shareable recap creation & retrieval
            share_create_status, share_create_raw, _ = http_request(
                f"{base_url}/api/v1/shares",
                method="POST",
                payload={
                    "title": "Runtime Acceptance Executive Recap",
                    "language": "en",
                    "executive_summary": "Verified Tier 1 edge telemetry and bot-free recap sharing.",
                    "key_decisions": ["Proceed with 40-seat Enterprise rollout"],
                    "action_items": [
                        {"task": "Send final order form", "owner": "me", "priority": "high"}
                    ],
                    "open_questions": ["Confirm SSO metadata URL"],
                },
            )
            assert share_create_status == 200, f"Expected 200 for POST /api/v1/shares, got {share_create_status}"
            created_share = json.loads(share_create_raw)
            share_id = created_share.get("share_id")
            assert isinstance(share_id, str) and share_id, f"Missing share_id in {created_share}"

            share_get_status, share_get_raw, _ = http_request(f"{base_url}/api/v1/shares/{share_id}")
            assert share_get_status == 200, f"Expected 200 for GET /api/v1/shares/{share_id}, got {share_get_status}"
            fetched_share = json.loads(share_get_raw)
            assert fetched_share.get("title") == "Runtime Acceptance Executive Recap"

            # 6. Static SPA HTML serving
            spa_status, spa_html, spa_headers = http_request(f"{base_url}/")
            assert spa_status == 200, f"Expected 200 for GET /, got {spa_status}"
            assert "Helpy" in spa_html, "Built SPA HTML missing 'Helpy'"
            content_type = spa_headers.get("Content-Type", spa_headers.get("content-type", ""))
            assert "text/html" in content_type.lower(), f"Expected text/html, got {content_type}"

            # Also verify deep SPA route /s/<share_id> returns HTML
            deep_status, deep_html, _ = http_request(f"{base_url}/s/{share_id}")
            assert deep_status == 200 and "Helpy" in deep_html

            report = {
                "ok": True,
                "port": port,
                "health": health,
                "plans_count": len(plans),
                "privacy_422_enforced": True,
                "meetings_before": before_meetings,
                "meetings_after": after_meetings,
                "share_id": share_id,
                "spa_served": True,
            }
            print(json.dumps(report, sort_keys=True))
            return 0
        finally:
            if proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait(timeout=5)


if __name__ == "__main__":
    raise SystemExit(main())
