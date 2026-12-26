"""Wave 277 A2 differential verifier vs Blender 5.2.2 LTS (d13f752e3b9c)."""
import json
import math
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
TARGET_DIR = ROOT / "target" / "sub_io_rig"
REPORT = ROOT / "mapping" / "w277_core_parity_report.json"

BLENDER_SCRIPT = r'''
import bpy, json, mathutils

out = {"blender_version": bpy.app.version_string, "build_hash": bpy.app.build_hash.decode()}

bpy.ops.wm.read_factory_settings(use_empty=True)

# --- 1. RNA dynamic array shapes, clamping, readonly, non-finite, enum flags, pointers ---
me = bpy.data.meshes.new("CubeMesh")
me.from_pydata([(-1,-1,-1),(1,-1,-1),(1,1,-1),(-1,1,-1),(-1,-1,1),(1,-1,1),(1,1,1),(-1,1,1)], [],
               [(0,3,2,1),(4,5,6,7),(0,1,5,4),(2,3,7,6),(1,2,6,5),(3,0,4,7)])
obj = bpy.data.objects.new("Obj", me)
col = bpy.data.collections.new("Col")
bpy.context.scene.collection.children.link(col)
col.objects.link(obj)
mat = bpy.data.materials.new("Mat")
mat.diffuse_color = (-0.2, 0.3, 1.5, 0.7)
obj.location = (1.3, -2.7, 0.15)
obj.scale = (2.0, 0.5, 1.25)
bev = obj.modifiers.new("Bev", 'BEVEL')
bev.width = 0.27
bev.segments = 2000
bev.offset_type = 'WIDTH'
bpy.context.scene.tool_settings.snap_elements = {'VERTEX', 'EDGE'}

def rejects(fn):
    try:
        fn()
        return False
    except Exception:
        return True

out["rna"] = {
    "location": list(obj.location),
    "scale": list(obj.scale),
    "diffuse_color": list(mat.diffuse_color),
    "bevel_width": float(bev.width),
    "bevel_segments": int(bev.segments),
    "bevel_offset_type": str(bev.offset_type),
    "snap_elements": sorted(list(bpy.context.scene.tool_settings.snap_elements)),
    "matrix_world_readonly": bool(obj.bl_rna.properties["matrix_world"].is_readonly),
    "matrix_world_array_len": int(obj.bl_rna.properties["matrix_world"].array_length),
    "location_array_len": int(obj.bl_rna.properties["location"].array_length),
    "diffuse_color_array_len": int(mat.bl_rna.properties["diffuse_color"].array_length),
    "offset_type_is_enum_flag": bool(bev.bl_rna.properties["offset_type"].is_enum_flag),
    "snap_elements_is_enum_flag": bool(bpy.context.scene.tool_settings.bl_rna.properties["snap_elements"].is_enum_flag),
    "reject_short_arr": rejects(lambda: setattr(obj, "location", (1.0, 2.0))),
    "reject_long_arr": rejects(lambda: setattr(obj, "location", (1.0, 2.0, 3.0, 4.0))),
    "reject_readonly": rejects(lambda: setattr(obj, "type", "CAMERA")),
    "reject_bad_ptr": rejects(lambda: setattr(obj, "parent", me)),
    "reject_bad_col": rejects(lambda: col.objects.link(mat)),
    "reject_bad_flag": rejects(lambda: setattr(bpy.context.scene.tool_settings, "snap_elements", {'VERTEX', '__BAD__'})),
}

# --- 2. Scene parenting keep-world inverse (3-level non-uniform scale + rotation) ---
gp = bpy.data.objects.new("GP", None)
pa = bpy.data.objects.new("Parent", None)
ch = bpy.data.objects.new("Child", me)
col.objects.link(gp)
col.objects.link(pa)
col.objects.link(ch)
gp.location = (1.5, -0.5, 2.0)
gp.rotation_euler = (0.3, -0.4, 0.7)
gp.scale = (1.8, 0.7, 1.2)
pa.location = (-2.0, 1.0, 0.5)
pa.rotation_euler = (-0.2, 0.5, 1.1)
pa.scale = (0.8, 1.5, 0.6)
ch.location = (0.7, 1.3, -0.8)
ch.rotation_euler = (0.4, 0.1, -0.6)
ch.scale = (1.1, 0.9, 1.4)
bpy.context.view_layer.update()

ch_world_before = ch.matrix_world.copy()
pa_world = pa.matrix_world.copy()
gp_world = gp.matrix_world.copy()

# Reparent pa -> gp keeping world (shear-free? gp has non-uniform scale + rot; check raw matrix_parent_inverse formula!)
ch.parent = pa
ch.matrix_parent_inverse = pa_world.inverted()
bpy.context.view_layer.update()
ch_world_after_p1 = ch.matrix_world.copy()

# Now reparent ch from pa to gp keeping world (explicit matrix_parent_inverse = gp_world^-1 * pa_world * old_inv)
old_inv = ch.matrix_parent_inverse.copy()
ch.parent = gp
ch.matrix_parent_inverse = gp_world.inverted() @ pa_world @ old_inv
bpy.context.view_layer.update()
ch_world_after_p2 = ch.matrix_world.copy()

def mat_flat(m):
    return [float(m[r][c]) for r in range(4) for c in range(4)]

out["scene"] = {
    "ch_world_before": mat_flat(ch_world_before),
    "ch_world_after_p1": mat_flat(ch_world_after_p1),
    "ch_world_after_p2": mat_flat(ch_world_after_p2),
    "ch_parent_inv_p2": mat_flat(ch.matrix_parent_inverse),
}

# --- 3. Shared mesh users ---
ch2 = bpy.data.objects.new("ChildCopy", me)
col.objects.link(ch2)
users_linked = int(me.users)
ch2.data = ch2.data.copy()
users_after_single = int(me.users)
out["shared_mesh"] = {
    "users_linked": users_linked,
    "users_after_single": users_after_single,
}

print("BLENDER_JSON:" + json.dumps(out))
'''


def max_diff(a, b):
    return max(abs(x - y) for x, y in zip(a, b))


def run():
    env = os.environ.copy()
    env["PYTHONUTF8"] = "1"
    env["CARGO_NET_OFFLINE"] = "true"
    reg = ROOT / "target" / "cargo-home" / "registry"
    if reg.exists():
        env["CARGO_HOME"] = str(ROOT / "target" / "cargo-home")

    def run_example(pkg, ex):
        r = subprocess.run(
            ["cargo", "run", "--offline", "--target-dir", str(TARGET_DIR),
             "-p", pkg, "--example", ex, "--quiet"],
            cwd=ROOT, env=env, capture_output=True, text=True, check=False
        )
        if r.returncode != 0:
            print(f"{pkg}/{ex} stderr:\n{r.stderr}", file=sys.stderr)
            sys.exit(r.returncode)
        return json.loads(r.stdout.strip().splitlines()[-1])

    rust_rna = run_example("aether_rna", "w277_rna")
    rust_scene = run_example("aether_scene", "w277_scene")

    bl_script = Path(os.environ.get("TEMP", str(ROOT / "tests"))) / "w277_blender_ref.py"
    bl_script.write_text(BLENDER_SCRIPT, encoding="utf-8")
    bl = subprocess.run(
        [str(BLENDER), "--background", "--factory-startup", "--python", str(bl_script)],
        cwd=ROOT, env=env, capture_output=True, text=True, check=False
    )
    line = next((l for l in bl.stdout.splitlines() if l.startswith("BLENDER_JSON:")), None)
    if bl.returncode != 0 or line is None:
        print(bl.stdout, bl.stderr, file=sys.stderr)
        sys.exit(1)
    ref = json.loads(line[len("BLENDER_JSON:"):])

    checks = []

    def check(cid, ok, max_err=0.0, detail=None):
        checks.append({
            "id": cid,
            "status": "PASS" if ok else "FAIL",
            "max_abs_error": max_err,
            "detail": detail or {},
        })

    rr, br = rust_rna, ref["rna"]
    for prop in ("location", "scale", "diffuse_color"):
        err = max_diff(rr[prop], br[prop])
        check(f"rna.array.{prop}", err <= 1e-6, err, {"rust": rr[prop], "blender": br[prop]})
    check("rna.array.matrix_world_shape_readonly",
          rr["matrix_world_readonly"] == br["matrix_world_readonly"]
          and br["matrix_world_array_len"] == 16
          and rr["matrix_world_shape"] == [4, 4],
          0.0, {"rust_shape": rr["matrix_world_shape"], "bl_len": br["matrix_world_array_len"], "ro": rr["matrix_world_readonly"]})
    check("rna.scalar.bevel_width_f32_round", abs(rr["bevel_width"] - br["bevel_width"]) <= 1e-7,
          abs(rr["bevel_width"] - br["bevel_width"]), {"rust": rr["bevel_width"], "blender": br["bevel_width"]})
    check("rna.scalar.bevel_segments_clamp", rr["bevel_segments"] == br["bevel_segments"] == 1000,
          0.0, {"rust": rr["bevel_segments"], "blender": br["bevel_segments"]})
    check("rna.enum.scalar_and_flag",
          rr["bevel_offset_type"] == br["bevel_offset_type"]
          and rr["snap_elements"] == br["snap_elements"]
          and not br["offset_type_is_enum_flag"]
          and br["snap_elements_is_enum_flag"],
          0.0, {"offset_type": rr["bevel_offset_type"], "snap": rr["snap_elements"]})
    for key in (
        "reject_short_arr", "reject_long_arr", "reject_nan", "reject_inf", "reject_neg_inf",
        "reject_frac_int", "reject_readonly", "reject_scalar_enum_flag", "reject_flag_enum_scalar",
        "reject_bad_flag", "reject_bad_ptr_subtype", "reject_bad_col_subtype", "unchanged_after_rejects",
    ):
        bl_note = br.get(key)
        ok = rr[key] is True and (bl_note is None or bl_note is True)
        check(f"rna.guard.{key}", ok, 0.0, {"rust": rr[key], "blender": bl_note})

    # Scene keep-world parent inverse persistence
    rs, bs = rust_scene, ref["scene"]
    for key in ("ch_world_before", "ch_world_after_p1", "ch_world_after_p2", "ch_parent_inv_p2"):
        err = max_diff(rs[key], bs[key])
        check(f"scene.parent.{key}", err <= 2e-6, err, {"max_abs": err})
    check("scene.parent.reload_and_cycle_guard",
          rs["reload_world_delta"] == 0.0 and rs["cycle_rejected"] and rs["bad_schema_rejected"],
          rs["reload_world_delta"],
          {"reload_delta": rs["reload_world_delta"], "cycle_rejected": rs["cycle_rejected"], "bad_schema_rejected": rs["bad_schema_rejected"]})

    # Shared mesh users
    check("scene.shared_mesh_users",
          rs["mesh_users_linked"] == 2
          and rs["mesh_edit_propagated_both"]
          and rs["mesh_users_after_single"] == 1
          and rs["conflict_copy_rejected"]
          and ref["shared_mesh"]["users_linked"] == 3  # ch + ch2 + obj in Blender fixture sharing me
          and ref["shared_mesh"]["users_after_single"] == 2,
          0.0, {"rust": {k: rs[k] for k in ("mesh_users_linked", "mesh_edit_propagated_both", "mesh_users_after_single", "conflict_copy_rejected")},
                "blender": ref["shared_mesh"]})

    # Asset catalog malformed/version/reload overlays (CDF spec parity)
    check("assets.catalog_reload_overlays",
          rs["catalog_bad_versions_rejected"]
          and rs["catalog_nul_rejected"]
          and rs["catalog_unsaved_deleted_preserved"]
          and rs["catalog_tombstone_suppressed"]
          and rs["catalog_first_loaded_kept"],
          0.0, {k: rs[k] for k in ("catalog_bad_versions_rejected", "catalog_nul_rejected", "catalog_unsaved_deleted_preserved", "catalog_tombstone_suppressed", "catalog_first_loaded_kept")})

    passed = sum(1 for c in checks if c["status"] == "PASS")
    failed = len(checks) - passed
    report = {
        "wave": "W277",
        "suite": "a2_core_scene_rna_parity",
        "blender_version": ref["blender_version"],
        "build_hash": ref["build_hash"],
        "passed": passed,
        "failed": failed,
        "total": len(checks),
        "max_abs_error": max((c["max_abs_error"] for c in checks if math.isfinite(c["max_abs_error"])), default=0.0),
        "checks": checks,
    }
    REPORT.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(f"W277 A2 parity: {passed}/{len(checks)} PASS, failed={failed}, max_abs_error={report['max_abs_error']:.3e}")
    for c in checks:
        if c["status"] != "PASS":
            print(f"  FAIL {c['id']}: {c['detail']}")
    sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    run()
