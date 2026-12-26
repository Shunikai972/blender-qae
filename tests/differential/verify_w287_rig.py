#!/usr/bin/env python3
"""Wave 287 differential parity verification for `aether_rigging` vs Blender 5.2.2 LTS pose bones:
- CHILD_OF: per-channel flags, inverse_matrix, partial influence
- COPY_TRANSFORMS: all 7 live Blender 5.2.2 LTS mix_modes (+ Aligned alias) & partial influence
- LIMIT_ROTATION: all 6 Euler orders (XYZ/XZY/YXZ/YZX/ZXY/ZYX), WORLD/POSE/LOCAL owner_space,
  cyclic vs legacy clamping, partial influence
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
REPORT_PATH = os.path.join(ROOT, "mapping", "w287_rig_parity_report.json")
TESTS_DIR = os.path.join(ROOT, "tests")

BLENDER_SCRIPT = r"""
import bpy, json, mathutils, sys

assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"
out_path = sys.argv[sys.argv.index("--") + 1]

def mat_rows(m):
    return [float(m[r][c]) for r in range(4) for c in range(4)]

def make_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    arm_data = bpy.data.armatures.new("Arm")
    arm_ob = bpy.data.objects.new("Arm", arm_data)
    arm_ob.location = (1.0, -0.5, 0.75)
    arm_ob.rotation_mode = 'XYZ'
    arm_ob.rotation_euler = (0.15, -0.2, 0.35)
    arm_ob.scale = (1.0, 1.0, 1.0)
    bpy.context.collection.objects.link(arm_ob)

    bpy.context.view_layer.objects.active = arm_ob
    bpy.ops.object.mode_set(mode='EDIT')
    eb_root = arm_data.edit_bones.new("Root")
    eb_root.head = (0.0, 0.0, 0.0)
    eb_root.tail = (0.0, 1.0, 0.0)
    eb_root.roll = 0.0
    eb_child = arm_data.edit_bones.new("Child")
    eb_child.head = (0.0, 1.0, 0.0)
    eb_child.tail = (0.0, 2.0, 0.0)
    eb_child.roll = 0.0
    eb_child.parent = eb_root
    eb_child.use_connect = False
    bpy.ops.object.mode_set(mode='OBJECT')

    pb_root = arm_ob.pose.bones["Root"]
    pb_root.rotation_mode = 'XYZ'
    pb_root.location = (0.3, 0.1, -0.2)
    pb_root.rotation_euler = (0.25, -0.35, 0.4)
    pb_root.scale = (1.0, 1.0, 1.0)

    pb_child = arm_ob.pose.bones["Child"]
    pb_child.rotation_mode = 'XYZ'
    pb_child.location = (0.2, -0.3, 0.4)
    pb_child.rotation_euler = (0.95, -0.75, 1.25)
    pb_child.scale = (1.2, 0.85, 1.35)

    tar = bpy.data.objects.new("Tar", None)
    tar.location = (3.2, -1.4, 2.1)
    tar.rotation_mode = 'XYZ'
    tar.rotation_euler = (0.45, 0.3, -0.55)
    tar.scale = (1.15, 1.4, 0.8)
    bpy.context.collection.objects.link(tar)
    return arm_ob, pb_root, pb_child, tar

def eval_bone(arm_ob, bone_name):
    dg = bpy.context.evaluated_depsgraph_get()
    return mat_rows(arm_ob.evaluated_get(dg).pose.bones[bone_name].matrix)

inv_m = mathutils.Matrix.LocRotScale(
    (-0.4, 0.25, 0.15),
    mathutils.Euler((0.1, -0.2, 0.18), 'XYZ'),
    (1.0, 1.0, 1.0),
)

res = {}

# 1. CHILD_OF cases on Child pose bone (explicit WORLD owner_space + default POSE owner_space)
def run_child_of(ul, ur, us, inf, owner_space='WORLD'):
    arm_ob, _, pb, tar = make_scene()
    c = pb.constraints.new('CHILD_OF')
    c.target = tar
    c.owner_space = owner_space
    c.target_space = 'WORLD'
    c.inverse_matrix = inv_m
    c.use_location_x, c.use_location_y, c.use_location_z = ul
    c.use_rotation_x, c.use_rotation_y, c.use_rotation_z = ur
    c.use_scale_x, c.use_scale_y, c.use_scale_z = us
    c.influence = inf
    return eval_bone(arm_ob, "Child")

res["child_of_all_1"] = run_child_of((True, True, True), (True, True, True), (True, True, True), 1.0)
res["child_of_all_045"] = run_child_of((True, True, True), (True, True, True), (True, True, True), 0.45)
res["child_of_loc_xz"] = run_child_of((True, False, True), (False, False, False), (False, False, False), 1.0)
res["child_of_rot_yz"] = run_child_of((False, False, False), (False, True, True), (False, False, False), 1.0)
res["child_of_scale_xy"] = run_child_of((False, False, False), (False, False, False), (True, True, False), 1.0)
res["child_of_mixed_07"] = run_child_of((True, False, True), (False, True, False), (True, False, True), 0.7)
res["child_of_pose_space_all_1"] = run_child_of((True, True, True), (True, True, True), (True, True, True), 1.0, owner_space='POSE')

# 2. COPY_TRANSFORMS all mix modes
def run_ct(mix, inf=1.0):
    arm_ob, _, pb, tar = make_scene()
    c = pb.constraints.new('COPY_TRANSFORMS')
    c.target = tar
    c.mix_mode = mix
    c.influence = inf
    return eval_bone(arm_ob, "Child")

res["ct_replace"] = run_ct('REPLACE')
res["ct_before"] = run_ct('BEFORE')
res["ct_after"] = run_ct('AFTER')
res["ct_aligned"] = run_ct('BEFORE')
res["ct_before_full"] = run_ct('BEFORE_FULL')
res["ct_after_full"] = run_ct('AFTER_FULL')
res["ct_before_split"] = run_ct('BEFORE_SPLIT')
res["ct_after_split"] = run_ct('AFTER_SPLIT')
res["ct_before_split_06"] = run_ct('BEFORE_SPLIT', 0.6)

# 3. LIMIT_ROTATION across all 6 Euler orders + spaces + legacy/influence
min_r = (-0.35, -0.25, -0.45)
max_r = (0.40, 0.35, 0.55)
def run_lr(order, space, ul=(True, True, True), mn=min_r, mx=max_r, legacy=False, utl=True, inf=1.0):
    arm_ob, _, pb, _ = make_scene()
    c = pb.constraints.new('LIMIT_ROTATION')
    c.euler_order = order
    c.owner_space = space
    c.use_limit_x, c.use_limit_y, c.use_limit_z = ul
    c.min_x, c.min_y, c.min_z = mn
    c.max_x, c.max_y, c.max_z = mx
    c.use_legacy_behavior = legacy
    c.use_transform_limit = utl
    c.influence = inf
    return eval_bone(arm_ob, "Child")

for order in ('XYZ', 'XZY', 'YXZ', 'YZX', 'ZXY', 'ZYX'):
    res[f"lr_world_{order}"] = run_lr(order, 'WORLD')
res["lr_yxz_POSE"] = run_lr('YXZ', 'POSE')
res["lr_yxz_LOCAL"] = run_lr('YXZ', 'LOCAL')
res["lr_zxy_local_065"] = run_lr('ZXY', 'LOCAL', ul=(True, False, True), inf=0.65)

# Root bone cyclic wrap vs legacy clamp
def run_root_wrap(mn, mx, legacy):
    arm_ob, pb_root, _, _ = make_scene()
    pb_root.location = (0.0, 0.0, 0.0)
    pb_root.rotation_euler = (2.9, -0.5, 0.2)
    pb_root.scale = (1.0, 1.0, 1.0)
    c = pb_root.constraints.new('LIMIT_ROTATION')
    c.euler_order = 'XYZ'
    c.owner_space = 'POSE'
    c.use_limit_x, c.use_limit_y, c.use_limit_z = (True, False, False)
    c.min_x, c.max_x = mn, mx
    c.use_legacy_behavior = legacy
    c.use_transform_limit = False
    c.influence = 1.0
    return eval_bone(arm_ob, "Root")

res["lr_cyclic_wrap"] = run_root_wrap(2.4, 3.6, False)
res["lr_legacy_clamp"] = run_root_wrap(-0.5, 0.5, True)

with open(out_path, "w", encoding="utf-8") as fp:
    json.dump(res, fp)
"""

def main():
    os.makedirs(TESTS_DIR, exist_ok=True)
    env = dict(os.environ, CARGO_NET_OFFLINE="true", TMP=TESTS_DIR, TEMP=TESTS_DIR, PYTHONUTF8="1", PYTHONDONTWRITEBYTECODE="1")
    if os.path.isdir(os.path.join(ROOT, "target", "cargo-home", "registry")):
        env["CARGO_HOME"] = os.path.join(ROOT, "target", "cargo-home")

    with tempfile.TemporaryDirectory(prefix="_w287_rig_", dir=TESTS_DIR) as td:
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
        ["cargo", "run", "--offline", "--target-dir", TARGET_DIR, "-p", "aether_rigging", "--example", "w287_rig", "--quiet"],
        cwd=ROOT, env=env, capture_output=True, text=True, check=True,
    )
    ae_data = json.loads(ae.stdout.strip())

    tol = 1e-5
    tests = []
    for name, bl_m in bl_data.items():
        ae_m = ae_data[name]
        err = max(abs(a - b) for a, b in zip(ae_m, bl_m))
        rec = {"name": name, "max_abs_error": err, "tol": tol, "pass": err <= tol}
        if err > tol:
            rec["aether"] = ae_m
            rec["blender"] = bl_m
        tests.append(rec)

    passed = sum(1 for t in tests if t["pass"])
    max_err = max((t["max_abs_error"] for t in tests), default=0.0)
    report = {
        "wave": 287,
        "domain": "aether_rigging",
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
    print(f"w287_rig: {passed}/{len(tests)} PASS, max_err={max_err:.3e}")
    for t in tests:
        if not t["pass"]:
            print(f"  FAIL {t['name']}: err={t['max_abs_error']:.3e}")
            print(f"    ae={[round(x, 6) for x in t['aether']]}")
            print(f"    bl={[round(x, 6) for x in t['blender']]}")
    sys.exit(0 if passed == len(tests) else 1)

if __name__ == "__main__":
    main()
