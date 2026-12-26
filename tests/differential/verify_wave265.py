"""Wave 265 differential parity verifier for safe Python-like driver expressions
against real Blender 5.2.2 LTS evaluated drivers (BLI_expr_pylike_eval).
"""
import json
import math
import os
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
EXPECTED_HASH = "d13f752e3b9c"

CASES = [
    {"name": "trig_pi", "expr": "sin(pi * x) + cos(pi * y * 0.25)", "vars": {"x": 0.25, "y": 2.0}},
    {"name": "chain_cmp_ternary", "expr": "2.5 if 0 < x < 1 and y == 2 else -1.0", "vars": {"x": 0.5, "y": 2.0}},
    {"name": "ternary_false", "expr": "10.0 if x > 1 or not (y == 2) else min(3.0, 1.25, 2.0)", "vars": {"x": 0.5, "y": 2.0}},
    {"name": "math_funcs", "expr": "abs(-x) + fabs(-y) + floor(1.9) + ceil(1.1) + trunc(-1.7)", "vars": {"x": 0.5, "y": 2.0}},
    {"name": "log_pow_exp", "expr": "log(8.0, 2.0) + pow(y, 3.0) + exp(0.0)", "vars": {"x": 0.5, "y": 2.0}},
    {"name": "angles_atan2", "expr": "degrees(atan2(y, x)) + radians(90.0)", "vars": {"x": 1.0, "y": 1.0}},
    {"name": "fmod_max", "expr": "fmod(7.5, y) + max(-1.0, x, 3.25)", "vars": {"x": 0.5, "y": 2.0}},
    {"name": "sci_not_bool", "expr": "1e-2 + 2.5E+1 + (1.0 if True and not False else 0.0)", "vars": {"x": 0.0, "y": 0.0}},
    {"name": "clamp_lerp", "expr": "clamp(3.0, 0.0, 1.0) + lerp(1.0, 5.0, 0.25) + smoothstep(0.0, 2.0, 1.0)", "vars": {"x": 0.0, "y": 0.0}},
    {"name": "unsafe_rejected", "expr": "__import__('os').system('echo hi')", "vars": {}, "expect_err": True},
    {"name": "div_zero_rejected", "expr": "1.0 / x", "vars": {"x": 0.0}, "expect_err": True},
]

BLENDER_SCRIPT = r"""
import bpy, json, pathlib
assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"
D = pathlib.Path(__file__).parent
cases = json.loads((D / "cases.json").read_text(encoding="utf-8"))
bpy.ops.wm.read_factory_settings(use_empty=True)
ob = bpy.data.objects.new("DrvObj", None)
bpy.context.scene.collection.objects.link(ob)

out = {}
for c in cases:
    if c.get("expect_err") or c["name"] == "clamp_lerp":
        continue
    # Reset custom props and driver
    ob.driver_remove("location", 0)
    for k, v in c["vars"].items():
        ob[k] = float(v)
    fc = ob.driver_add("location", 0)
    drv = fc.driver
    drv.type = 'SCRIPTED'
    drv.expression = c["expr"]
    for k in c["vars"]:
        var = drv.variables.new()
        var.name = k
        var.type = 'SINGLE_PROP'
        var.targets[0].id = ob
        var.targets[0].data_path = f'["{k}"]'
    dg = bpy.context.evaluated_depsgraph_get()
    dg.update()
    ev = ob.evaluated_get(dg)
    out[c["name"]] = float(ev.location.x)
(D / "reference.json").write_text(json.dumps(out), encoding="utf-8")
"""

def main():
    with tempfile.TemporaryDirectory(dir=ROOT / "tests", prefix="w265_drv_") as td:
        d = Path(td)
        (d / "cases.json").write_text(json.dumps(CASES), encoding="utf-8")
        sc = d / "probe.py"
        sc.write_text(BLENDER_SCRIPT, encoding="utf-8")
        subprocess.run(
            [str(BLENDER), "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(sc)],
            env=dict(os.environ, TEMP=str(d), TMP=str(d)),
            cwd=ROOT, check=True,
        )
        ref = json.loads((d / "reference.json").read_text(encoding="utf-8"))

    env = dict(os.environ, CARGO_NET_OFFLINE="true", TMP=str(ROOT / "tests"), TEMP=str(ROOT / "tests"))
    if (ROOT / "target/cargo-home/registry").exists():
        env["CARGO_HOME"] = str(ROOT / "target/cargo-home")
    tsv = "\n".join(
        f"{c['name']}\t{c['expr']}\t" + ",".join(f"{k}={v}" for k, v in c["vars"].items())
        for c in CASES
    ) + "\n"
    proc = subprocess.run(
        ["cargo", "run", "--offline", "--quiet", "-p", "aether_rigging", "--example", "wave265_drivers"],
        input=tsv, capture_output=True, text=True, encoding="utf-8", cwd=ROOT, env=env, check=True,
    )
    rust = json.loads(proc.stdout)

    # Analytical reference for Blender-extension helpers (clamp/lerp/smoothstep)
    ref["clamp_lerp"] = 1.0 + 2.0 + 0.5

    results = {}
    for c in CASES:
        nm = c["name"]
        r = rust[nm]
        if c.get("expect_err"):
            ok = not r["ok"]
            results[nm] = {"pass": ok, "expected_error": True, "got": r}
        else:
            exp = ref[nm]
            err = abs(r["value"] - exp) if r["ok"] else math.inf
            ok = r["ok"] and err <= 1e-6
            row = {"pass": ok, "max_abs_error": err if math.isfinite(err) else None, "tolerance": 1e-6}
            if not ok:
                row["rust"] = r
                row["blender"] = exp
            results[nm] = row

    passed = sum(int(x["pass"]) for x in results.values())
    failed = len(results) - passed
    report = {
        "wave": 265,
        "blender": "5.2.2 LTS",
        "hash": EXPECTED_HASH,
        "passed": passed,
        "failed": failed,
        "cases": results,
    }
    (ROOT / "mapping/wave265_parity_report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    fails = [k for k, v in results.items() if not v["pass"]]
    print(f"wave265: {passed}/{len(results)} PASS, {failed} FAIL {fails}")
    raise SystemExit(0 if failed == 0 else 1)

if __name__ == "__main__":
    main()
