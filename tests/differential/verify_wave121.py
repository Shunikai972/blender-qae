"""Wave 121 differential parity vs Blender 5.2.2 LTS:
Pure-Rust Blosc1 (LZ4 + byte-shuffle) OpenVDB v225 decoder on default Mantaflow caches,
cross-checked against ZIP decoding of the exact same simulation!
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
    ("ZIP", "32", "zip32.vdb"),
    ("BLOSC", "32", "blosc32.vdb"),
    ("BLOSC", "16", "blosc16.vdb"),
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
    bpy.ops.mesh.primitive_uv_sphere_add(radius=0.4, location=(0, 0, 0.7))
    flow = bpy.context.active_object
    bpy.ops.object.modifier_add(type='FLUID')
    flow.modifiers["Fluid"].fluid_type = 'FLOW'
    flow.modifiers["Fluid"].flow_settings.flow_type = 'SMOKE'
    flow.modifiers["Fluid"].flow_settings.flow_behavior = 'INFLOW'
    flow.modifiers["Fluid"].flow_settings.use_initial_velocity = True
    flow.modifiers["Fluid"].flow_settings.velocity_coord = (1.5, 0.5, 2.0)
    bpy.context.view_layer.objects.active = dom
    bpy.ops.fluid.bake_all()
    vdbs = sorted(glob.glob(cdir + "/**/*.vdb", recursive=True))
    shutil.copy2(vdbs[-1], os.path.join(out_dir, fname))
"""

def main():
    tmp_dir = os.path.join(ROOT, "tests")
    fd, probe_path = tempfile.mkstemp(prefix="_probe_w121_", suffix=".py", dir=tmp_dir)
    out_dir = tempfile.mkdtemp(prefix="_out_w121_", dir=tmp_dir)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            f.write(PROBE_PY)
        subprocess.run(
            [BLENDER, "--background", "--factory-startup", "--python", probe_path, "--", out_dir],
            capture_output=True, text=True, check=True,
        )
        res = {}
        for key in ("zip32", "blosc32", "blosc16"):
            r = subprocess.run(
                ["cargo", "run", "-p", "aether_io", "--example", "wave121_blosc", "--quiet", "--", os.path.join(out_dir, f"{key}.vdb")],
                cwd=ROOT, capture_output=True, text=True, check=True,
            )
            res[key] = json.loads(r.stdout.strip().splitlines()[-1])

        z, b32, b16 = res["zip32"], res["blosc32"], res["blosc16"]
        c1 = b32.get("decoded") is True and b32["nonzero"] == z["nonzero"] and abs(b32["max_mag"] - z["max_mag"]) < 1e-4
        c2 = b16.get("decoded") is True and b16["nonzero"] == z["nonzero"] and abs(b16["max_mag"] - z["max_mag"]) < 5e-3
        cases = [
            {"name": "openvdb_v225_blosc_lz4_shuffle_f32_matches_zip", "blosc32": b32, "zip32": z, "passed": c1},
            {"name": "openvdb_v225_blosc_lz4_shuffle_f16_matches_zip", "blosc16": b16, "zip32": z, "passed": c2},
        ]
        passed = sum(1 for c in cases if c["passed"])
        report = {
            "wave": 121,
            "blender_version": "5.2.2 LTS",
            "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
            "total": len(cases),
            "passed": passed,
            "failed": len(cases) - passed,
            "cases": cases,
        }
        with open(os.path.join(ROOT, "mapping", "wave121_parity_report.json"), "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if passed == len(cases) else 1)
    finally:
        try:
            os.remove(probe_path)
        except OSError:
            pass
        shutil.rmtree(out_dir, ignore_errors=True)

if __name__ == "__main__":
    main()
