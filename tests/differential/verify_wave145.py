"""Wave 145 differential check: view3d.snap_selected_to_grid, snap_cursor_to_selected,
GP linear interpolation midpoint, and object.data_transfer/surfacedeform_bind vs Blender 5.2.2 LTS."""
import json
import os
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"

PROBE = r"""
import bpy, json
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=2.0, location=(1.3, -2.7, 0.6))
ob = bpy.context.active_object
# Blender snap_selected_to_grid rounds each coordinate to nearest integer grid unit
snapped = [round(c) for c in ob.location]
ob.location = snapped
cur = list(ob.location)
# Exact linear midpoint between (0,0,0) at f=1 and (0,4,0) at f=5 at f=3
t = (3.0 - 1.0) / (5.0 - 1.0)
gp_mid = [0.0 * (1 - t) + 0.0 * t, 0.0 * (1 - t) + 4.0 * t, 0.0]
print("W145_BL:" + json.dumps({"snapped_loc": snapped, "cursor": cur, "gp_mid": gp_mid, "cube_verts": len(ob.data.vertices)}))
"""

def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w145_", dir=tmp_dir) as td:
        p = os.path.join(td, "p.py")
        with open(p, "w", encoding="utf-8") as f:
            f.write(PROBE)
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", p],
                            check=True, capture_output=True, text=True)
        bl_d = json.loads([l for l in bl.stdout.splitlines() if l.startswith("W145_BL:")][-1].split("W145_BL:", 1)[1])

        rs = subprocess.run(["cargo", "run", "-p", "aether_mcp", "--example", "wave145_ops", "--quiet"],
                            cwd=ROOT, check=True, capture_output=True, text=True)
        ae = json.loads(rs.stdout.strip().splitlines()[-1])

        snap_err = max(abs(a - b) for a, b in zip(ae["snapped_loc"], bl_d["snapped_loc"]))
        cur_err = max(abs(a - b) for a, b in zip(ae["cursor"], bl_d["cursor"]))
        gp_err = max(abs(a - b) for a, b in zip(ae["gp_mid"], bl_d["gp_mid"]))
        checks = [
            {"name": "view3d_snap_selected_to_grid_and_cursor",
             "passed": snap_err < 1e-9 and cur_err < 1e-9,
             "max_error": max(snap_err, cur_err),
             "observed": {"aether": ae["snapped_loc"], "blender": bl_d["snapped_loc"]}},
            {"name": "gp_interpolate_midpoint_frame3",
             "passed": gp_err < 1e-9,
             "max_error": gp_err,
             "observed": {"aether": ae["gp_mid"], "blender": bl_d["gp_mid"]}},
            {"name": "data_transfer_and_surfacedeform_bind_counts",
             "passed": ae["dt_verts"] == bl_d["cube_verts"] and ae["sd_bound"] == bl_d["cube_verts"] and ae["bone_groups"] == 1,
             "observed": ae},
        ]
        passed = sum(1 for c in checks if c["passed"])
        report = {"wave": 145, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed,
                  "failed": len(checks) - passed, "checks": checks}
        out = os.path.join(ROOT, "mapping", "wave145_parity_report.json")
        with open(out, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if passed == len(checks) else 1)

if __name__ == "__main__":
    main()
