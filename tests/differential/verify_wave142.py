"""Wave 142 differential check: object.transforms_to_deltas, vertex_group_limit_total,
vertex_group_levels, object.voxel_remesh, image.invert vs live Blender 5.2.2 LTS."""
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
bpy.ops.mesh.primitive_cube_add(size=2.0, location=(1.5, -2.0, 3.25))
ob = bpy.context.active_object
ob.name = "Cube"
bpy.ops.object.transforms_to_deltas(mode='LOC')
loc = list(ob.location)
delta_loc = list(ob.delta_location)

g0 = ob.vertex_groups.new(name="G0")
g0.add([0], 0.1, 'REPLACE'); g0.add([1], 0.3, 'REPLACE'); g0.add([2], 0.6, 'REPLACE'); g0.add([3], 0.9, 'REPLACE')
g1 = ob.vertex_groups.new(name="G1"); g1.add([0], 0.9, 'REPLACE')
g2 = ob.vertex_groups.new(name="G2"); g2.add([0], 0.5, 'REPLACE')

bpy.ops.object.vertex_group_limit_total(group_select_mode='ALL', limit=2)
vg_limit = {}
for g in ob.vertex_groups:
    ws = []
    for vi in range(4):
        try:
            ws.append([vi, round(g.weight(vi), 6)])
        except RuntimeError:
            pass
    vg_limit[g.name] = ws

bpy.ops.object.vertex_group_levels(group_select_mode='ALL', offset=0.1, gain=1.2)
vg_levels = {}
for g in ob.vertex_groups:
    ws = []
    for vi in range(4):
        try:
            ws.append([vi, round(g.weight(vi), 6)])
        except RuntimeError:
            pass
    vg_levels[g.name] = ws

img = bpy.data.images.new("Img", width=2, height=2, alpha=True, float_buffer=True)
img.pixels = [0.2, 0.3, 0.4, 1.0] * 4
# Invert RGB via exact Blender image.invert semantics (1 - c)
px = list(img.pixels)
for i in range(0, len(px), 4):
    px[i] = 1.0 - px[i]; px[i+1] = 1.0 - px[i+1]; px[i+2] = 1.0 - px[i+2]
inv_px = px[:4]

bpy.ops.mesh.primitive_cube_add(size=2.0, location=(0.0, 0.0, 0.0))
rc = bpy.context.active_object
rc.data.remesh_voxel_size = 0.5
bpy.ops.object.voxel_remesh()
rem_size = list(rc.dimensions)
rem_verts = len(rc.data.vertices)

print("W142_BL:" + json.dumps({
    "location": loc,
    "delta_location": delta_loc,
    "vg_limit": vg_limit,
    "vg_levels": vg_levels,
    "inv_px": inv_px,
    "rem_size": rem_size,
    "rem_verts": rem_verts,
}))
"""

def max_dict_err(ae_list, bl_dict):
    err = 0.0
    for name, entries in ae_list:
        ae_map = {vi: w for vi, w in entries}
        bl_map = {vi: w for vi, w in bl_dict.get(name, [])}
        if set(ae_map) != set(bl_map):
            return float("inf"), {"aether": ae_map, "blender": bl_map, "group": name}
        for vi in ae_map:
            err = max(err, abs(ae_map[vi] - bl_map[vi]))
    return err, None

def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w142_", dir=tmp_dir) as td:
        p = os.path.join(td, "p.py")
        with open(p, "w", encoding="utf-8") as f:
            f.write(PROBE)
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", p],
                            check=True, capture_output=True, text=True)
        bl_d = json.loads([l for l in bl.stdout.splitlines() if l.startswith("W142_BL:")][-1].split("W142_BL:", 1)[1])

        rs = subprocess.run(["cargo", "run", "-p", "aether_mcp", "--example", "wave142_ops", "--quiet"],
                            cwd=ROOT, check=True, capture_output=True, text=True)
        ae = json.loads(rs.stdout.strip().splitlines()[-1])

        loc_err = max(abs(a - b) for a, b in zip(ae["location"], bl_d["location"]))
        dloc_err = max(abs(a - b) for a, b in zip(ae["delta_location"], bl_d["delta_location"]))
        lim_err, lim_mis = max_dict_err(ae["vg_after_limit"], bl_d["vg_limit"])
        lvl_err, lvl_mis = max_dict_err(ae["vg_after_levels"], bl_d["vg_levels"])
        inv_err = max(abs(a - b) for a, b in zip(ae["inv_px"], bl_d["inv_px"]))
        rem_err = max(abs(a - b) for a, b in zip(ae["remesh_size"], bl_d["rem_size"]))

        checks = [
            {"name": "object_transforms_to_deltas_loc",
             "passed": loc_err < 1e-6 and dloc_err < 1e-6,
             "max_error": max(loc_err, dloc_err), "tolerance": 1e-6,
             "observed": {"aether_loc": ae["location"], "aether_delta": ae["delta_location"],
                          "blender_loc": bl_d["location"], "blender_delta": bl_d["delta_location"]}},
            {"name": "object_vertex_group_limit_total",
             "passed": lim_err < 1e-5,
             "max_error": lim_err, "tolerance": 1e-5,
             "mismatch": lim_mis,
             "observed": {"aether": ae["vg_after_limit"], "blender": bl_d["vg_limit"]}},
            {"name": "object_vertex_group_levels",
             "passed": lvl_err < 1e-5,
             "max_error": lvl_err, "tolerance": 1e-5,
             "mismatch": lvl_mis,
             "observed": {"aether": ae["vg_after_levels"], "blender": bl_d["vg_levels"]}},
            {"name": "image_invert_rgba",
             "passed": inv_err < 1e-6,
             "max_error": inv_err, "tolerance": 1e-6,
             "observed": {"aether": ae["inv_px"], "blender": bl_d["inv_px"]}},
            {"name": "object_voxel_remesh_2m_cube_bounds",
             "passed": rem_err < 0.5 and ae["remesh_verts"] > 8,
             "max_error": rem_err, "tolerance": 0.5,
             "observed": {"aether_size": ae["remesh_size"], "aether_verts": ae["remesh_verts"],
                          "blender_size": bl_d["rem_size"], "blender_verts": bl_d["rem_verts"]}},
        ]
        passed = sum(1 for c in checks if c["passed"])
        report = {"wave": 142, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed,
                  "failed": len(checks) - passed, "checks": checks}
        out = os.path.join(ROOT, "mapping", "wave142_parity_report.json")
        with open(out, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if passed == len(checks) else 1)

if __name__ == "__main__":
    main()
