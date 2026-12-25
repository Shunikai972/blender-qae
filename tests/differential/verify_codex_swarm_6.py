"""AETHER Codex Swarm 6: serial regression and differential runner.

Run from the AETHER project with the documented PowerShell bootstrap.
A successful process is not evidence that every inventoried Blender feature
is equivalent. Preserve each suite's own report and classify cases separately.
"""
from pathlib import Path
import hashlib
import json
import os
import re
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[2]
TARGET = ROOT / "target" / "codex_verify"
SUITES = (
    ("verify_codex_nodes.py", "codex_nodes_parity_report.json"),
    ("verify_codex_io.py", "codex_io_parity_report.json"),
    ("verify_codex_quad_remesh.py", "codex_quad_remesh_parity_report.json"),
    ("verify_codex_quad_advanced.py", "codex_quad_advanced_parity_report.json"),
    ("verify_codex_fields_zones.py", "codex_fields_zones_parity_report.json"),
    ("verify_codex_geometry_nodes.py", "codex_geometry_nodes_parity_report.json"),
    ("verify_codex_alembic_vdb.py", "codex_alembic_vdb_parity_report.json"),
    ("verify_codex_fbx_usd_advanced.py", "codex_fbx_usd_advanced_parity_report.json"),
    ("verify_codex_operators.py", "codex_operators_parity_report.json"),
)


def sha(path):
    if not path.is_file():
        return None
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def stamp(path):
    return path.stat().st_mtime_ns if path.is_file() else None


def invoke(argv, log):
    start = time.monotonic()
    env = os.environ.copy()
    env.update(PYTHONUTF8="1", PYTHONDONTWRITEBYTECODE="1",
               TEMP=str(ROOT / "tests"), TMP=str(ROOT / "tests"),
               CARGO_BUILD_JOBS="2", CARGO_PROFILE_TEST_DEBUG="0")
    if (TARGET.parent / "cargo-home" / "registry").is_dir():
        env["CARGO_HOME"] = str(TARGET.parent / "cargo-home")
    try:
        with log.open("wb") as stream:
            completed = subprocess.run(argv, cwd=ROOT, env=env,
                                       stdout=stream, stderr=subprocess.STDOUT,
                                       check=False)
        rc = completed.returncode
    except OSError as exc:
        log.write_text(str(exc), encoding="utf-8")
        rc = None
    return {"argv": argv, "exit_code": rc,
            "elapsed_seconds": round(time.monotonic()-start, 3),
            "log": str(log.relative_to(ROOT))}


def report_cases(path, before_stamp):
    after = stamp(path)
    if after is None:
        return {"fresh_report": False, "reason": "missing report"}
    if after == before_stamp:
        return {"fresh_report": False, "reason": "report timestamp unchanged",
                "sha256": sha(path)}
    try:
        report = json.loads(path.read_text(encoding="utf-8-sig"))
    except (OSError, ValueError) as exc:
        return {"fresh_report": False, "reason": str(exc)}
    cases = report.get("cases")
    statuses = {}
    if isinstance(cases, dict):
        for name, row in cases.items():
            if not isinstance(row, dict):
                continue
            status = row.get("status")
            if status is None:
                status = {True: "PASS_UNCLASSIFIED", False: "FAILED"}.get(
                    row.get("pass", row.get("passed")), "NOT_CLASSIFIED")
            statuses[str(name)] = status
    elif isinstance(cases, list):
        for row in cases:
            if isinstance(row, dict):
                name = row.get("id", row.get("name", row.get("case_id")))
                if name is not None:
                    if str(name) in statuses:
                        return {"fresh_report": False, "reason": "duplicate case id"}
                    statuses[str(name)] = row.get("status", {True: "PASS_UNCLASSIFIED", False: "FAILED"}.get(row.get("pass", row.get("passed")), "NOT_CLASSIFIED"))
    return {"fresh_report": True, "sha256": sha(path),
            "blender": report.get("blender", report.get("blender_version")),
            "hash": report.get("hash", report.get("blender_hash", report.get("blender_build_hash"))),
            "reported_summary": report.get("summary", report.get("totals")),
            "reported_passed": report.get("passed"),
            "reported_failed": report.get("failed"), "case_status": statuses}


def main():
    TARGET.mkdir(parents=True, exist_ok=True)
    run_dir = TARGET / ("swarm6_final_" + time.strftime("%Y%m%d_%H%M%S"))
    run_dir.mkdir(exist_ok=False)
    cargo = invoke(["cargo", "test", "-p", "aether_geometry", "-p", "aether_nodes",
                    "-p", "aether_io", "-p", "aether_modifiers", "-p", "aether_mcp",
                    "--target-dir", "target/codex_verify", "--quiet"],
                   run_dir / "cargo.log")
    cargo["test_blocks"] = [
        {"passed": int(p), "failed": int(f), "ignored": int(i)}
        for p, f, i in re.findall(
            r"test result: (?:ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored",
            (ROOT / cargo["log"]).read_text(encoding="utf-8", errors="replace"))]
    results = {}
    for script, report_name in SUITES:
        report_path = ROOT / "mapping" / report_name
        before = stamp(report_path)
        info = invoke([sys.executable, str(ROOT / "tests" / "differential" / script)],
                      run_dir / (Path(script).stem + ".log"))
        info.update(report_cases(report_path, before))
        results[script] = info
        print(script, info["exit_code"], "fresh report", info["fresh_report"], flush=True)
    audit_path = ROOT / "mapping" / "codex_operator_audit.json"
    audit_before = stamp(audit_path)
    audit = {"exit_code": None, "fresh_report": False, "refusal_verified": False}
    if results["verify_codex_operators.py"]["exit_code"] == 0 and results["verify_codex_operators.py"]["fresh_report"]:
        audit.update(invoke([sys.executable, str(ROOT / "tools" / "codex_operator_audit.py")],
                            run_dir / "codex_operator_audit.log"))
        audit["fresh_report"] = stamp(audit_path) is not None and stamp(audit_path) != audit_before
        if audit["fresh_report"]:
            try:
                ad = json.loads(audit_path.read_text(encoding="utf-8-sig"))
                rows = [r for r in ad.get("operators", []) if r.get("id") == "brush.asset_revert"]
                poll = ad.get("brush_revert_comparison", {})
                rpc = poll.get("empty_aether", {}).get("rpc", {}).get("result", {})
                audit["refusal_verified"] = (ad.get("runtime_describe_probed") is True and len(rows) == 1 and
                    rows[0].get("described_status") == "UNSUPPORTED" and rows[0].get("routed") is True and
                    rows[0].get("described_native") is False and rows[0].get("verification") == "REFUSAL_NEGATIVE_VERIFIED" and
                    poll.get("factory_blender_poll") is False and rpc.get("isError") is True)
                audit["description_counts"] = ad.get("description_counts")
                audit["verification_counts"] = ad.get("verification_counts")
                audit["sha256"] = sha(audit_path)
            except (ValueError, OSError, TypeError, AttributeError) as exc:
                audit["error"] = str(exc)
    print("codex_operator_audit", audit["exit_code"], "fresh", audit["fresh_report"], "refusal", audit["refusal_verified"], flush=True)
    ok = cargo["exit_code"] == 0 and bool(cargo["test_blocks"]) and all(
        info["exit_code"] == 0 and info["fresh_report"] and
        info["reported_failed"] in (None, 0) and
        all(str(s).upper() not in ("FAILED", "DIFF_FAIL", "FAIL")
            for s in info.get("case_status", {}).values()) for info in results.values()
    )
    ok = ok and audit["exit_code"] == 0 and audit["fresh_report"] and audit["refusal_verified"]
    limits = {name: {case: status for case, status in info.get("case_status", {}).items()
                     if str(status).upper() not in ("EXACT_MATCH", "NUMERICAL_MATCH")}
              for name, info in results.items()}
    output = {"status": "SUITE_COMMANDS_OK_WITH_RECORDED_LIMITS" if ok else "INCOMPLETE_OR_FAILED",
              "cargo": cargo, "differentials": results, "operator_audit": audit, "non_exact_statuses": limits,
              "limits": "No aggregate parity percentage. Check comparison kinds and overlapping cases separately."}
    out_path = run_dir / "execution.json"
    out_path.write_text(json.dumps(output, indent=2, ensure_ascii=False), encoding="utf-8")
    print(out_path, flush=True)
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
