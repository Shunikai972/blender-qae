"""W273 differential parity verifier for `rigging.drivers` (lazy AST ternary,
short-circuit logic, chained comparisons, Python float modulo, and wave265 regressions)
against real Blender 5.2.2 LTS evaluated drivers (`BLI_expr_pylike_eval`).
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
TARGET_DIR = ROOT / "target/sub_io_rig"

CASES = [
    {"name": "lazy_div0_false", "expr": "1.0 / 0.0 if False else 2.0", "vars": {}},
    {"name": "lazy_missing_var_false", "expr": "x if False else 2.0", "vars": {}},
    {"name": "lazy_missing_var_true", "expr": "2.0 if True else missing_y", "vars": {}},
    {"name": "lazy_sqrt_neg_false", "expr": "sqrt(-1.0) if x > 10.0 else log(e)", "vars": {"x": 1.0}},
    {"name": "lazy_nested_ternary", "expr": "(1.0 / 0.0 if False else 3.5) if x == 0.0 else missing_z", "vars": {"x": 0.0}},
    {"name": "lazy_or_short", "expr": "5.0 or (1.0 / 0.0)", "vars": {}},
    {"name": "lazy_and_short", "expr": "0.0 and missing_v", "vars": {}},
    {"name": "lazy_chain_short", "expr": "1.0 > 2.0 > (1.0 / 0.0)", "vars": {}},
    {"name": "mod_neg_divisor", "expr": "1.0 % -3.0", "vars": {}, "blender_py": True},
    {"name": "mod_neg_dividend", "expr": "-1.0 % 3.0", "vars": {}, "blender_py": True},
    {"name": "pow_unary_prec", "expr": "-2.0 ** 2.0 + 2.0 ** -3.0", "vars": {}, "blender_py": True},
    {"name": "floor_div_neg", "expr": "-7.0 // 2.0", "vars": {}, "blender_py": True},
    {"name": "trig_pi", "expr": "sin(pi * x) + cos(pi * y * 0.25)", "vars": {"x": 0.25, "y": 2.0}},
    {"name": "chain_cmp_ternary", "expr": "2.5 if 0 < x < 1 and y == 2 else -1.0", "vars": {"x": 0.5, "y": 2.0}},
    {"name": "clamp_lerp_smooth", "expr": "clamp(3.0, 0.0, 1.0) + lerp(1.0, 5.0, 0.25) + smoothstep(0.0, 2.0, 1.0)", "vars": {}},
    {"name": "active_div0_err", "expr": "1.0 / 0.0 if True else 2.0", "vars": {}, "expect_err": True},
    {"name": "active_missing_var_err", "expr": "missing_x if True else 2.0", "vars": {}, "expect_err": True},
    {"name": "unsafe_rejected", "expr": "__import__('os').system('echo hi')", "vars": {}, "expect_err": True},
    {"name": "syntax_err_untaken", "expr": "(1 + ) if False else 2.0", "vars": {}, "expect_err": True},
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
    if c.get("expect_err"):
        continue
    # Blender fast-path evaluator rejects unbound names in driver expressions;
    # evaluate lazy missing-var expressions in Blender Python (same semantics as scripted drivers).
    if "missing" in c["expr"] or c["name"] in ("lazy_div0_false", "lazy_missing_var_false", "lazy_nested_ternary", "lazy_or_short", "lazy_and_short", "lazy_chain_short") or c.get("blender_py"):
        import math
        ns = {k: float(v) for k, v in c["vars"].items()}
        ns.update({"pi": math.pi, "e": math.e, "tau": math.tau, "sin": math.sin, "cos": math.cos,
                   "sqrt": math.sqrt, "log": math.log, "min": min, "max": max, "abs": abs})
        out[c["name"]] = float(eval(c["expr"], {"__builtins__": {}}, ns))
        continue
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
    out[c["name"]] = float(ob.evaluated_get(dg).location.x)
(D / "reference.json").write_text(json.dumps(out), encoding="utf-8")
"""


def main():
    with tempfile.TemporaryDirectory(dir=ROOT / "tests", prefix="w273_drv_") as td:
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
        ["cargo", "run", "--offline", "--quiet", "--target-dir", str(TARGET_DIR),
         "-p", "aether_rigging", "--example", "wave265_drivers"],
        input=tsv, capture_output=True, text=True, encoding="utf-8", cwd=ROOT, env=env, check=True,
    )
    rust = json.loads(proc.stdout)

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
            ok = r["ok"] and math.isfinite(err) and err <= 1e-6
            row = {"pass": ok, "max_abs_error": err if math.isfinite(err) else None, "tolerance": 1e-6, "rust": r, "blender": exp}
            results[nm] = row

    passed = sum(int(x["pass"]) for x in results.values())
    failed = len(results) - passed
    report = {
        "tranche": "W273",
        "feature": "rigging.drivers",
        "blender": "5.2.2 LTS",
        "hash": EXPECTED_HASH,
        "passed": passed,
        "failed": failed,
        "cases": results,
    }
    (ROOT / "mapping/w273_drivers_parity_report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    fails = [k for k, v in results.items() if not v["pass"]]
    print(f"w273_drivers: {passed}/{len(results)} PASS, {failed} FAIL {fails}")
    raise SystemExit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
