"""Wave 220 differential verification: velocity-aligned capsule splats & screen-space
tile binning over a real Blender 5.2.2 LTS Mantaflow liquid PointDataGrid archive."""
import json
import os
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
OUT_JSON = ROOT / "mapping" / "wave220_parity_report.json"

BLENDER_SCRIPT = r"""
import bpy, json, sys
from pathlib import Path

d = Path(sys.argv[sys.argv.index("--") + 1])
bpy.ops.wm.read_factory_settings(use_empty=True)
s = bpy.context.scene
s.render.fps = 24; s.frame_start = 1; s.frame_end = 2

def box(name, loc, dims):
    bpy.ops.mesh.primitive_cube_add(size=1, location=loc)
    ob = bpy.context.object; ob.name = name; ob.dimensions = dims
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    return ob

dom = box("Domain", (1.5, 1.5, 1.5), (3.0, 3.0, 3.0))
md = dom.modifiers.new("Fluid", "FLUID"); md.fluid_type = "DOMAIN"; s.frame_set(1)
st = md.domain_settings; st.domain_type = "LIQUID"
st.openvdb_cache_compress_type = "NONE"; st.openvdb_data_depth = "32"
st.resolution_max = 16; st.cache_frame_start = 1; st.cache_frame_end = 2
st.cache_type = "MODULAR"; st.cache_data_format = "OPENVDB"
st.cache_directory = str(d / "cache"); st.use_mesh = False
if hasattr(st, "use_flip_particles"): st.use_flip_particles = True

src = box("Liquid", (1.5, 1.5, 1.9), (0.85, 0.85, 0.85))
mf = src.modifiers.new("Source", "FLUID"); mf.fluid_type = "FLOW"; s.frame_set(1)
fs = mf.flow_settings; fs.flow_type = "LIQUID"; fs.flow_behavior = "GEOMETRY"; fs.surface_distance = 0.0

bpy.ops.object.select_all(action="DESELECT"); dom.select_set(True)
bpy.context.view_layer.objects.active = dom; s.frame_set(1)
bpy.ops.fluid.bake_data()

p2 = d / "cache" / "data" / "fluid_data_0002.vdb"
(d / "bl.json").write_text(json.dumps({"path2": str(p2)}))
"""

def main():
    tmp_root = ROOT / "tests"; tmp_root.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w220_", dir=tmp_root) as td:
        td_p = pathlib.Path(td)
        ps = td_p / "gen.py"; ps.write_text(BLENDER_SCRIPT, encoding="utf-8")
        subprocess.run([BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(ps), "--", str(td_p)], check=True)
        bl = json.loads((td_p / "bl.json").read_text(encoding="utf-8"))
        env = os.environ.copy(); env["TMP"] = env["TEMP"] = str(tmp_root)
        ch = ROOT / "target" / "cargo-home"
        if (ch / "registry").exists(): env["CARGO_HOME"] = str(ch)
        raw = subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave220_sparse_capsules", "--quiet", "--", bl["path2"]],
            cwd=ROOT, env=env, check=True, capture_output=True, text=True,
        ).stdout.strip()
        ae = json.loads(raw)

    checks = [
        {"name": "capsules_zero_shutter_match_spheres", "passed": ae["max_err_zero_shutter"] < 1e-5, "max_error": ae["max_err_zero_shutter"], "tol": 1e-5},
        {"name": "mantaflow_velocity_streak_elongation", "passed": ae["hits1"] > ae["hits0"] and ae["max_speed"] > 0.5, "hits0": ae["hits0"], "hits1": ae["hits1"], "max_speed": ae["max_speed"]},
        {"name": "capsules_bvh_sun_shadow_occluded", "passed": ae["max_shadow"] == 0.0, "max_shadow": ae["max_shadow"], "tol": 0.0},
        {"name": "capsules_depth_composite_fg_and_bg", "passed": ae["fg_err"] == 0.0 and ae["bg_err"] == 0.0, "fg_err": ae["fg_err"], "bg_err": ae["bg_err"], "tol": 0.0},
        {"name": "capsules_tile_ref_budget_rejected", "passed": ae["budget_rejected"] is True, "total_refs0": ae["total_refs0"], "total_refs1": ae["total_tile_refs1"] if "total_tile_refs1" in ae else ae["total_refs1"], "gpu_bytes": ae["gpu_bytes1"]},
    ]
    passed = sum(int(c["passed"]) for c in checks)
    report = {"wave": 220, "blender_version": "5.2.2 LTS", "passed": passed, "total": len(checks), "failed": len(checks) - passed, "metrics": ae, "checks": checks}
    OUT_JSON.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(json.dumps(report, indent=2))
    sys.exit(0 if passed == len(checks) else 1)

if __name__ == "__main__":
    main()
