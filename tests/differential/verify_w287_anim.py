#!/usr/bin/env python3
"""Wave 287 differential parity verification for `aether_animation` vs Blender 5.2.2 LTS:
- All 10 easing interpolations x 4 easing modes + custom back/elastic parameters
- F-Curve CYCLES modifier (REPEAT, REPEAT_OFFSET, MIRROR, finite counts, negative frames)
"""
import datetime
import json
import os
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
TARGET_DIR = os.path.join(ROOT, "target", "sub_w287")
REPORT_PATH = os.path.join(ROOT, "mapping", "w287_anim_parity_report.json")
TESTS_DIR = os.path.join(ROOT, "tests")

BLENDER_SCRIPT = r"""
import bpy, json, sys

assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"
out_path = sys.argv[sys.argv.index("--") + 1]

def make_bag(name):
    act = bpy.data.actions.new(name)
    layer = act.layers.new("Layer")
    strip = layer.strips.new(type='KEYFRAME')
    slot = act.slots.new(id_type='OBJECT', name=name)
    bag = strip.channelbags.new(slot)
    return act, bag

def eval_easing_case(name, interp, easing, back, amp, per, frames):
    _, bag = make_bag(name)
    fc = bag.fcurves.new("location", index=0)
    fc.extrapolation = 'CONSTANT'
    fc.keyframe_points.insert(0.0, 2.0)
    fc.keyframe_points.insert(10.0, 10.0)
    kp0 = fc.keyframe_points[0]
    kp0.interpolation = interp
    kp0.easing = easing
    kp0.back = back
    kp0.amplitude = amp
    kp0.period = per
    kp1 = fc.keyframe_points[1]
    kp1.interpolation = 'LINEAR'
    return [float(fc.evaluate(t)) for t in frames]

def eval_cycles_case(name, mode_b, cyc_b, mode_a, cyc_a, frames):
    _, bag = make_bag(name)
    fc = bag.fcurves.new("location", index=0)
    fc.extrapolation = 'CONSTANT'
    for f, v in [(2.0, 1.0), (4.0, 4.0), (6.0, 5.0)]:
        fc.keyframe_points.insert(f, v)
    for kp in fc.keyframe_points:
        kp.interpolation = 'LINEAR'
    mod = fc.modifiers.new(type='CYCLES')
    mod.mode_before = mode_b
    mod.cycles_before = cyc_b
    mod.mode_after = mode_a
    mod.cycles_after = cyc_a
    return [float(fc.evaluate(t)) for t in frames]

sample_frames = [0.0, 1.25, 2.5, 4.0, 5.0, 6.75, 8.5, 9.5, 10.0]
interps = ['SINE', 'QUAD', 'CUBIC', 'QUART', 'QUINT', 'EXPO', 'CIRC', 'BACK', 'BOUNCE', 'ELASTIC']
modes = ['AUTO', 'EASE_IN', 'EASE_OUT', 'EASE_IN_OUT']

easings = {}
for ip in interps:
    for em in modes:
        tag = f"{ip}__{em}"
        easings[tag] = eval_easing_case(tag, ip, em, 1.70158, 0.0, 0.0, sample_frames)

for tag, ip, em, back, amp, per in [
    ("BACK_CUSTOM_IN", 'BACK', 'EASE_IN', 2.8, 0.0, 0.0),
    ("BACK_CUSTOM_OUT", 'BACK', 'EASE_OUT', 3.1, 0.0, 0.0),
    ("BACK_CUSTOM_INOUT", 'BACK', 'EASE_IN_OUT', 2.4, 0.0, 0.0),
    ("ELASTIC_AMP_GT_IN", 'ELASTIC', 'EASE_IN', 1.70158, 12.0, 4.0),
    ("ELASTIC_AMP_GT_OUT", 'ELASTIC', 'EASE_OUT', 1.70158, 12.0, 3.5),
    ("ELASTIC_AMP_GT_INOUT", 'ELASTIC', 'EASE_IN_OUT', 1.70158, 10.0, 5.0),
    ("ELASTIC_AMP_LT_BLEND_IN", 'ELASTIC', 'EASE_IN', 1.70158, 3.0, 3.0),
    ("ELASTIC_AMP_LT_BLEND_OUT", 'ELASTIC', 'EASE_OUT', 1.70158, 3.0, 3.0),
    ("ELASTIC_AMP_LT_BLEND_INOUT", 'ELASTIC', 'EASE_IN_OUT', 1.70158, 3.0, 4.0),
]:
    easings[tag] = eval_easing_case(tag, ip, em, back, amp, per, sample_frames)

cyc_frames = [-10.0, -7.0, -6.0, -5.0, -3.0, -2.0, -0.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.5, 10.0, 11.5, 14.0, 15.0, 18.0]
cycles = {
    "REPEAT_INF": eval_cycles_case("C1", 'REPEAT', 0, 'REPEAT', 0, cyc_frames),
    "REPEAT_OFFSET_INF": eval_cycles_case("C2", 'REPEAT_OFFSET', 0, 'REPEAT_OFFSET', 0, cyc_frames),
    "MIRROR_INF": eval_cycles_case("C3", 'MIRROR', 0, 'MIRROR', 0, cyc_frames),
    "MIX_OFFSET_BEFORE_MIRROR_AFTER_FINITE": eval_cycles_case("C4", 'REPEAT_OFFSET', 2, 'MIRROR', 2, cyc_frames),
    "REPEAT_FINITE_1_2": eval_cycles_case("C5", 'REPEAT', 1, 'REPEAT', 2, cyc_frames),
    "NONE_BEFORE_MIRROR_AFTER": eval_cycles_case("C6", 'NONE', 0, 'MIRROR', 0, cyc_frames),
}

with open(out_path, "w", encoding="utf-8") as fp:
    json.dump({"easings": easings, "cycles": cycles}, fp)
"""

def main():
    os.makedirs(TESTS_DIR, exist_ok=True)
    env = dict(os.environ, CARGO_NET_OFFLINE="true", TMP=TESTS_DIR, TEMP=TESTS_DIR, PYTHONUTF8="1", PYTHONDONTWRITEBYTECODE="1")
    if os.path.isdir(os.path.join(ROOT, "target", "cargo-home", "registry")):
        env["CARGO_HOME"] = os.path.join(ROOT, "target", "cargo-home")

    with tempfile.TemporaryDirectory(prefix="_w287_anim_", dir=TESTS_DIR) as td:
        script_p = os.path.join(td, "probe.py")
        out_p = os.path.join(td, "bl.json")
        with open(script_p, "w", encoding="utf-8") as fp:
            fp.write(BLENDER_SCRIPT)
        bl = subprocess.run(
            [BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", script_p, "--", out_p],
            capture_output=True, text=True, env=env,
        )
        if bl.returncode != 0:
            print("BLENDER STDERR:\n" + bl.stderr)
            bl.check_returncode()
        bl_data = json.load(open(out_p, "r", encoding="utf-8"))

    ae = subprocess.run(
        ["cargo", "run", "--offline", "--target-dir", TARGET_DIR, "-p", "aether_animation", "--example", "w287_anim", "--quiet"],
        cwd=ROOT, env=env, capture_output=True, text=True, check=True,
    )
    ae_data = json.loads(ae.stdout.strip())

    tol = 1e-5
    tests = []
    for section in ("easings", "cycles"):
        for name, bl_vals in bl_data[section].items():
            ae_vals = ae_data[section][name]
            errs = [abs(a - b) for a, b in zip(ae_vals, bl_vals)]
            mx = max(errs)
            worst_i = errs.index(mx)
            ok = mx <= tol
            rec = {
                "section": section,
                "name": name,
                "samples": len(bl_vals),
                "max_abs_error": mx,
                "tol": tol,
                "pass": ok,
            }
            if not ok:
                rec["worst_index"] = worst_i
                rec["aether"] = ae_vals
                rec["blender"] = bl_vals
            tests.append(rec)

    passed = sum(1 for t in tests if t["pass"])
    max_err = max((t["max_abs_error"] for t in tests), default=0.0)
    report = {
        "wave": 287,
        "domain": "aether_animation",
        "timestamp": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "blender_version": "5.2.2 LTS",
        "blender_hash": "d13f752e3b9c",
        "total": len(tests),
        "passed": passed,
        "failed": len(tests) - passed,
        "max_abs_error": max_err,
        "tests": tests,
    }
    os.makedirs(os.path.dirname(REPORT_PATH), exist_ok=True)
    with open(REPORT_PATH, "w", encoding="utf-8") as fp:
        json.dump(report, fp, indent=2)
    print(f"w287_anim: {passed}/{len(tests)} PASS, max_err={max_err:.3e}")
    for t in tests:
        if not t["pass"]:
            print(f"  FAIL {t['section']}/{t['name']}: err={t['max_abs_error']:.3e} ae={t['aether'][t['worst_index']]} bl={t['blender'][t['worst_index']]}")
    sys.exit(0 if passed == len(tests) else 1)

if __name__ == "__main__":
    main()
