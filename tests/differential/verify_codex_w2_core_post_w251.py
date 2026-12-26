"""Replay R10 in isolation, checking existing executable digests before running."""
from collections import Counter
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def replay(folder, case, report, exe):
    baseline = json.loads((ROOT / "mapping" / f"codex_w2_{report}_report.json").read_text("utf8"))
    script = Path(f"tests/differential/verify_codex_w2_core_{case}.py")
    binary = Path(f"target/codex_w2_core/debug/examples/codex_w2_{exe}.exe")
    expected = baseline.get("hashes", {binary.as_posix(): baseline.get("binary_sha256")})
    if binary.as_posix() not in expected:
        raise ValueError(f"{case}: no binary fingerprint")
    for path, sha in expected.items():
        if digest(ROOT / path) != sha:
            raise ValueError(f"{case}: {path} changed since baseline")
    for path in (script, binary):
        (folder / path).parent.mkdir(exist_ok=True, parents=True)
        shutil.copyfile(ROOT / path, folder / path)
        if digest(folder / path) != digest(ROOT / path):
            raise ValueError(f"{case}: copy mismatch")
    process = subprocess.run([sys.executable, str(folder / script)], cwd=folder, check=True)
    data = json.loads((folder / "mapping" / f"codex_w2_{report}_report.json").read_text("utf8"))
    result = dict(rc=process.returncode, binary_sha256=digest(folder / binary),
                  script_sha256=digest(folder / script))
    if case == "rna_index":
        result["native_only"] = data
    else:
        key = "cases" if case == "frame_document" else "checks"
        if data["failed"] or data[key] != baseline[key]:
            raise ValueError(f"{case}: mismatch against R10, inspect differential")
        result["counts"] = dict(Counter(c["status"] for c in data[key]))
        result["identical_R10"] = True
    return result


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=ROOT / "target/codex_w2_core") as temp:
        folder = Path(temp)
        (folder / "mapping").mkdir()
        results = {case: replay(folder, case, report, exe) for case, report, exe in (
            ("constraints", "core_object_constraints", "object_constraints"),
            ("cross_lattice", "cross_lattice", "cross_lattice"),
            ("frame_document", "frame_document", "frame_document"),
            ("rna_index", "core_rna_index", "rna_index"),
        )}
    (ROOT / "mapping/codex_w2_core_post_w251_replay.json").write_text(
        json.dumps(results, indent=2) + "\n", encoding="utf8")
