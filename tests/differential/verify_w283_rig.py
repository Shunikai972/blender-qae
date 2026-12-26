"""Wave 283 differential parity vs Blender 5.2.2 LTS constraints:
DampedTrack, LockedTrack, StretchTo, CopyTransforms, ChildOf, LimitRotation.
"""
import json, os, subprocess, sys, tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"

BL_SCRIPT = r"""
import bpy, json, mathutils

assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"

def mat_rows(m):
    return [float(m[r][c]) for r in range(4) for c in range(4)]

def run_case(setup_fn, owner_loc=(1.0,2.0,0.5), owner_rot=(0.2,-0.3,0.4), owner_scale=(1.2,0.8,1.5)):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    own = bpy.data.objects.new("O", None)
    own.location = owner_loc
    own.rotation_euler = owner_rot
    own.scale = owner_scale
    bpy.context.collection.objects.link(own)
    tar = bpy.data.objects.new("T", None)
    tar.location = (3.5, 4.0, 2.5)
    tar.rotation_euler = (0.5, 0.25, -0.6)
    tar.scale = (1.1, 1.3, 0.9)
    bpy.context.collection.objects.link(tar)
    setup_fn(own, tar)
    dg = bpy.context.evaluated_depsgraph_get()
    return mat_rows(own.evaluated_get(dg).matrix_world)

def c_dt(track, inf):
    def f(o, t):
        c = o.constraints.new('DAMPED_TRACK'); c.target = t; c.track_axis = track; c.influence = inf
    return f

def c_lt(track, lock):
    def f(o, t):
        c = o.constraints.new('LOCKED_TRACK'); c.target = t; c.track_axis = track; c.lock_axis = lock
    return f

def c_st(rest, bulge, umin, bmin, umax, bmax, bsmooth, vol, plane, inf):
    def f(o, t):
        c = o.constraints.new('STRETCH_TO'); c.target = t
        c.rest_length = rest; c.bulge = bulge
        c.use_bulge_min = umin; c.bulge_min = bmin
        c.use_bulge_max = umax; c.bulge_max = bmax
        c.bulge_smooth = bsmooth
        c.volume = vol; c.keep_axis = plane; c.influence = inf
    return f

def c_ct(mix):
    def f(o, t):
        c = o.constraints.new('COPY_TRANSFORMS'); c.target = t; c.mix_mode = mix
    return f

def c_co(o, t):
    c = o.constraints.new('CHILD_OF'); c.target = t
    inv = mathutils.Matrix.LocRotScale((-0.5, 0.3, 0.1), mathutils.Euler((0.1, -0.2, 0.15), 'XYZ'), (1.0, 1.0, 1.0))
    c.inverse_matrix = inv

def c_lr(o, t):
    c = o.constraints.new('LIMIT_ROTATION')
    c.use_limit_x = c.use_limit_y = c.use_limit_z = True
    c.min_x, c.max_x = -0.3, 0.4
    c.min_y, c.max_y = -0.2, 0.5
    c.min_z, c.max_z = -0.5, 0.6
    c.owner_space = 'WORLD'

res = {
    "damped_track_y": run_case(c_dt('TRACK_Y', 1.0)),
    "damped_track_negz_06": run_case(c_dt('TRACK_NEGATIVE_Z', 0.6)),
    "locked_track_y_lockx": run_case(c_lt('TRACK_Y', 'LOCK_X')),
    "locked_track_negz_locky": run_case(c_lt('TRACK_NEGATIVE_Z', 'LOCK_Y')),
    "stretch_to_xz_swingy": run_case(c_st(2.0, 1.0, False, 0.5, False, 2.0, 0.0, 'VOLUME_XZX', 'SWING_Y', 1.0)),
    "stretch_to_x_planex_clamp": run_case(c_st(1.5, 1.4, True, 0.6, True, 1.8, 0.5, 'VOLUME_X', 'PLANE_X', 1.0)),
    "stretch_to_none_planez_075": run_case(c_st(3.0, 0.8, False, 0.0, False, 1.0, 0.0, 'NO_VOLUME', 'PLANE_Z', 0.75)),
    "copy_transforms_replace": run_case(c_ct('REPLACE')),
    "copy_transforms_before": run_case(c_ct('BEFORE_FULL')),
    "copy_transforms_after": run_case(c_ct('AFTER_FULL')),
    "child_of_full": run_case(c_co),
    "limit_rotation_xyz": run_case(c_lr, owner_loc=(0,0,0), owner_rot=(0.9,-0.7,1.2), owner_scale=(1.0,1.2,0.8)),
}
print("BL_W283:" + json.dumps(res))
"""

def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w283_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(BL_SCRIPT)
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", ps],
                            capture_output=True, text=True)
        if bl.returncode != 0:
            print("BLENDER STDERR:\n" + bl.stderr)
            bl.check_returncode()
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W283:")][0]
        bl_data = json.loads(bl_line.split("BL_W283:", 1)[1])

    env = dict(os.environ, CARGO_NET_OFFLINE="true", TMP=tmp_dir, TEMP=tmp_dir)
    if os.path.isdir(os.path.join(ROOT, "target", "cargo-home", "registry")):
        env["CARGO_HOME"] = os.path.join(ROOT, "target", "cargo-home")
    ae = subprocess.run(
        ["cargo", "run", "--offline", "--target-dir", "target/sub_io_rig", "-p", "aether_rigging",
         "--example", "w283_rig", "--quiet"],
        cwd=ROOT, env=env, check=True, capture_output=True, text=True,
    )
    ae_data = json.loads(ae.stdout.strip())

    tests = []
    tol = 1e-5
    for name, bl_m in bl_data.items():
        ae_m = ae_data[name]
        err = max(abs(ae_m[i] - bl_m[i]) for i in range(16))
        tests.append({"name": name, "max_abs_error": err, "tol": tol, "pass": err <= tol,
                      "aether": ae_m if err > tol else None, "blender": bl_m if err > tol else None})
    passed = sum(1 for t in tests if t["pass"])
    report = {"wave": 283, "blender_version": "5.2.2 LTS", "blender_hash": "d13f752e3b9c",
              "total": len(tests), "passed": passed, "failed": len(tests) - passed, "tests": tests}
    with open(os.path.join(ROOT, "mapping", "w283_rig_parity_report.json"), "w", encoding="utf-8") as f:
        json.dump(report, f, indent=2)
    print(json.dumps(report, indent=2))
    sys.exit(0 if passed == len(tests) else 1)

if __name__ == "__main__":
    main()
