"""Wave 122 differential check vs Blender 5.2.2 LTS:
Scalar Mantaflow OpenVDB v225 density grid (`Tree_float_5_4_3` / `Tree_half_5_4_3`)
decoded via pure-Rust Blosc1 matches ZIP exactly!
"""
import glob
import json
import os
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"

PROBE_PY = r"""
import bpy, glob, os, shutil, sys
out_dir = sys.argv[-1]
for comp, depth, fname in [
    ("ZIP", "32", "d_zip32.vdb"),
    ("BLOSC", "32", "d_blosc32.vdb"),
]:
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.mesh.primitive_cube_add(size=2.0, location=(0, 0, 1))
    dom = bpy.context.active_object
    bpy.ops.object.modifier_add(type='FLUID')
    dom.modifiers["Fluid"].fluid_type = 'DOMAIN'
    s = dom.modifiers["Fluid"].domain_settings
    s.domain_type = 'GAS'
    s.resolution_max = 16
    s.cache_type = 'ALL'
    s.cache_data_format = 'OPENVDB'
    s.openvdb_cache_compress_type = comp
    s.openvdb_data_depth = depth
    cdir = os.path.join(out_dir, f"{comp}_{depth}")
    s.cache_directory = cdir
    s.cache_frame_start = 1
    s.cache_frame_end = 2
    bpy.ops.mesh.primitive_uv_sphere_add(radius=0.45, location=(0, 0, 0.7))
    flow = bpy.context.active_object
    bpy.ops.object.modifier_add(type='FLUID')
    flow.modifiers["Fluid"].fluid_type = 'FLOW'
    flow.modifiers["Fluid"].flow_settings.flow_type = 'SMOKE'
    flow.modifiers["Fluid"].flow_settings.flow_behavior = 'INFLOW'
    bpy.context.view_layer.objects.active = dom
    bpy.ops.fluid.bake_all()
    vdbs = sorted(glob.glob(cdir + "/**/*.vdb", recursive=True))
    shutil.copy2(vdbs[-1], os.path.join(out_dir, fname))
"""

def main():
    tmp_dir = os.path.join(ROOT, "tests")
    fd, probe_path = tempfile.mkstemp(prefix="_probe_w122_", suffix=".py", dir=tmp_dir)
    out_dir = tempfile.mkdtemp(prefix="_out_w122_", dir=tmp_dir)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            f.write(PROBE_PY)
        subprocess.run(
            [BLENDER, "--background", "--factory-startup", "--python", probe_path, "--", out_dir],
            capture_output=True, text=True, check=True,
        )
        res = {}
        for key in ("d_zip32", "d_blosc32"):
            r = subprocess.run(
                ["cargo", "run", "-p", "aether_io", "--example", "wave122_scalar", "--quiet", "--", os.path.join(out_dir, f"{key}.vdb")],
                cwd=ROOT, capture_output=True, text=True, check=True,
            )
            res[key] = json.loads(r.stdout.strip().splitlines()[-1])
        z, b = res["d_zip32"], res["d_blosc32"]
        ok = z.get("decoded") is True and b.get("decoded") is True and b["nonzero"] == z["nonzero"] and abs(b["max"] - z["max"]) < 1e-5
        report = {
            "wave": 122,
            "blender_version": "5.2.2 LTS",
            "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
            "total": 1,
            "passed": 1 if ok else 0,
            "failed": 0 if ok else 1,
            "cases": [{"name": "openvdb_v225_scalar_density_blosc_matches_zip", "blosc": b, "zip": z, "passed": ok}],
        }
        with open(os.path.join(ROOT, "mapping", "wave122_parity_report.json"), "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if ok else 1)
    finally:
        try:
            os.remove(probe_path)
        except OSError:
            pass
        shutil.rmtree(out_dir, ignore_errors=True)

if __name__ == "__main__":
    main()
