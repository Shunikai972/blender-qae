"""Wave 32 differential parity verifier against real Blender 5.2.2 LTS.

Covers:
- GREASE_PENCIL_NOISE (exact Jenkins Lookup3 BLI_hash_int_2d/BLI_hash_string position, radius, opacity)
- GREASE_PENCIL_ARMATURE (2-bone LBS with explicit vertex weights)
- BMesh bridge_edge_loops (2 parallel square loops -> 4 quads)
- BMesh loop_cut_face (1 quad -> 2 quads, area preserved)
- BMesh dissolve_face_pair (2 adjacent quads -> 1 quad, area preserved)
- BMesh knife_bisect_edges (Cube cut by z=0 plane)

Writes `mapping/wave32_parity_report.json`.
"""

from __future__ import annotations

import json
import math
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
BLENDER_EXE = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
AETHER_EXE = ROOT / "target" / "debug" / "aether.exe"
OUT_REPORT = ROOT / "mapping" / "wave32_parity_report.json"

BLENDER_SCRIPT = r"""
import json, math, sys
import bpy, bmesh
from mathutils import Vector

OUT = sys.argv[sys.argv.index("--") + 1]
PTS = [(0.0,0.0,0.0), (1.0,0.1,0.0), (2.0,0.0,0.0), (3.0,-0.1,0.0), (4.0,0.0,0.0)]

def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)

def make_gp():
    reset()
    gp_d = bpy.data.grease_pencils.new("GP")
    gp_o = bpy.data.objects.new("GP", gp_d)
    bpy.context.scene.collection.objects.link(gp_o)
    mat = bpy.data.materials.new("GpMat")
    bpy.data.materials.create_gpencil_data(mat)
    gp_d.materials.append(mat)
    layer = gp_d.layers.new("L", set_active=True)
    frame = layer.frames.new(1)
    frame.drawing.add_strokes([len(PTS)])
    st = frame.drawing.strokes[0]
    for i, p in enumerate(PTS):
        st.points[i].position = p
        st.points[i].radius = 0.02
        st.points[i].opacity = 1.0
    return gp_o, frame.drawing

def eval_gp(gp_o):
    bpy.context.view_layer.update()
    deps = bpy.context.evaluated_depsgraph_get()
    return gp_o.evaluated_get(deps).data.layers[0].frames[0].drawing

res = {}

# 1. GREASE_PENCIL_NOISE (exact Jenkins Lookup3)
o, _ = make_gp()
m = o.modifiers.new("Noise", "GREASE_PENCIL_NOISE")
m.seed = 7
m.factor = 0.5
m.factor_thickness = 0.5
m.factor_strength = 0.5
m.noise_scale = 0.5
m.noise_offset = 0.0
m.use_random = False
d = eval_gp(o)
st = d.strokes[0]
res["gp_noise_pts"] = [[float(p.position[k]) for k in range(3)] for p in st.points]
res["gp_noise_radii"] = [float(p.radius) for p in st.points]
res["gp_noise_opacities"] = [float(p.opacity) for p in st.points]

# 2. GREASE_PENCIL_ARMATURE (2-bone LBS, explicit vertex weights)
o, dr = make_gp()
bpy.ops.object.armature_add(location=(0,0,0))
arm_o = bpy.context.active_object
bpy.ops.object.mode_set(mode='EDIT')
ebs = arm_o.data.edit_bones
ebs[0].name = "B0"
ebs[0].head = (0,0,0); ebs[0].tail = (2,0,0)
b1 = ebs.new("B1")
b1.head = (2,0,0); b1.tail = (4,0,0); b1.parent = ebs[0]
bpy.ops.object.mode_set(mode='POSE')
pb1 = arm_o.pose.bones["B1"]
pb1.rotation_mode = 'XYZ'
pb1.rotation_euler = (0.0, 0.0, math.pi / 2.0)
bpy.ops.object.mode_set(mode='OBJECT')

# Assign vertex groups via GPv3 Drawing.vertex_group_assign
vg0 = o.vertex_groups.new(name="B0")
vg1 = o.vertex_groups.new(name="B1")
try:
    dr.vertex_group_assign("B0", [0, 1], 1.0)
    dr.vertex_group_assign("B0", [2], 0.5)
    dr.vertex_group_assign("B1", [2], 0.5)
    dr.vertex_group_assign("B1", [3, 4], 1.0)
    res["gp_arm_vg_method"] = "vertex_group_assign"
except Exception as e:
    res["gp_arm_vg_err"] = str(e)

am = o.modifiers.new("Arm", "GREASE_PENCIL_ARMATURE")
am.object = arm_o
am.use_vertex_groups = True
da = eval_gp(o)
res["gp_arm_pts"] = [[float(p.position[k]) for k in range(3)] for p in da.strokes[0].points]

# 3. BMesh bridge_edge_loops
reset()
me = bpy.data.meshes.new("Br")
bm = bmesh.new()
l0 = [bm.verts.new(p) for p in [(-1,-1,0),(1,-1,0),(1,1,0),(-1,1,0)]]
l1 = [bm.verts.new(p) for p in [(-1,-1,2),(1,-1,2),(1,1,2),(-1,1,2)]]
e0 = [bm.edges.new((l0[i], l0[(i+1)%4])) for i in range(4)]
e1 = [bm.edges.new((l1[i], l1[(i+1)%4])) for i in range(4)]
bmesh.ops.bridge_loops(bm, edges=e0 + e1)
bm.to_mesh(me); bm.free()
res["bridge_v"] = len(me.vertices)
res["bridge_f"] = len(me.polygons)
res["bridge_area"] = sum(p.area for p in me.polygons)

# 4. BMesh loop_cut (subdivide 2 opposite edges of a quad)
reset()
me = bpy.data.meshes.new("LC")
bm = bmesh.new()
vs = [bm.verts.new(p) for p in [(-1,-1,0),(1,-1,0),(1,1,0),(-1,1,0)]]
bm.faces.new(vs)
bm.edges.ensure_lookup_table()
opp = [e for e in bm.edges if abs(e.verts[0].co.y - e.verts[1].co.y) < 1e-6]
bmesh.ops.subdivide_edges(bm, edges=opp, cuts=1, use_grid_fill=True)
bm.to_mesh(me); bm.free()
res["loopcut_v"] = len(me.vertices)
res["loopcut_f"] = len(me.polygons)
res["loopcut_area"] = sum(p.area for p in me.polygons)

# 5. BMesh dissolve_faces (merge 2 adjacent quads into 1)
reset()
me = bpy.data.meshes.new("Dis")
bm = bmesh.new()
vs = [bm.verts.new(p) for p in [(-1,-1,0),(0,-1,0),(1,-1,0),(1,1,0),(0,1,0),(-1,1,0)]]
bm.faces.new([vs[0],vs[1],vs[4],vs[5]])
bm.faces.new([vs[1],vs[2],vs[3],vs[4]])
bm.edges.ensure_lookup_table()
mid = [e for e in bm.edges if len(e.link_faces) == 2]
bmesh.ops.dissolve_edges(bm, edges=mid, use_verts=False)
bm.to_mesh(me); bm.free()
res["dissolve_v"] = len(me.vertices)
res["dissolve_f"] = len(me.polygons)
res["dissolve_area"] = sum(p.area for p in me.polygons)

# 6. BMesh bisect_plane (Cube z=0)
reset()
me = bpy.data.meshes.new("Kn")
bm = bmesh.new()
bmesh.ops.create_cube(bm, size=2.0)
bmesh.ops.bisect_plane(bm, geom=list(bm.verts)+list(bm.edges)+list(bm.faces), plane_co=(0,0,0), plane_no=(0,0,1))
bm.to_mesh(me); bm.free()
res["knife_v"] = len(me.vertices)
res["knife_f"] = len(me.polygons)

with open(OUT, "w", encoding="utf-8") as f:
    json.dump(res, f, indent=2)
"""


def max_diff_2d(a, b) -> float:
    return max(abs(float(a[i][k]) - float(b[i][k])) for i in range(len(a)) for k in range(3))


def max_diff_1d(a, b) -> float:
    return max(abs(float(x) - float(y)) for x, y in zip(a, b))


def main() -> None:
    bl_out = ROOT / "tests" / "_blender_w32_tmp.json"
    bl_script = ROOT / "tests" / "_blender_w32_script.py"
    bl_script.write_text(BLENDER_SCRIPT, encoding="utf-8")
    subprocess.run([str(BLENDER_EXE), "--background", "--factory-startup", "--python", str(bl_script), "--", str(bl_out)], check=True, stdout=subprocess.DEVNULL)
    bl = json.loads(bl_out.read_text(encoding="utf-8"))
    bl_out.unlink(missing_ok=True)
    bl_script.unlink(missing_ok=True)

    ru = json.loads(subprocess.check_output([str(AETHER_EXE), "wave32-metrics"], text=True))

    cases = {}
    def check(name: str, ok: bool, detail: str):
        cases[name] = {"status": "PASS" if ok else "FAIL", "detail": detail}

    dr = max_diff_1d(bl["gp_noise_radii"], ru["gp_noise_radii"])
    do = max_diff_1d(bl["gp_noise_opacities"], ru["gp_noise_opacities"])
    dp = max_diff_2d(bl["gp_noise_pts"], ru["gp_noise_pts"])
    check("gp_noise_radii_exact", dr <= 1e-6, f"max_delta={dr:.3e} bl={bl['gp_noise_radii']} ru={ru['gp_noise_radii']}")
    check("gp_noise_opacities_exact", do <= 1e-6, f"max_delta={do:.3e} bl={bl['gp_noise_opacities']} ru={ru['gp_noise_opacities']}")
    check("gp_noise_positions_exact", dp <= 1e-5, f"max_delta={dp:.3e}")

    da = max_diff_2d(bl["gp_arm_pts"], ru["gp_arm_pts"])
    check("gp_armature_weighted", da <= 1e-5, f"max_delta={da:.3e} bl_p4={bl['gp_arm_pts'][4]} ru_p4={ru['gp_arm_pts'][4]} err={bl.get('gp_arm_vg_err')}")

    check("bmesh_bridge_loops", bl["bridge_v"] == ru["bridge_v"] and bl["bridge_f"] == ru["bridge_f"] and abs(bl["bridge_area"] - ru["bridge_area"]) <= 1e-6,
          f"bl=({bl['bridge_v']}v,{bl['bridge_f']}f,area={bl['bridge_area']:.4f}) ru=({ru['bridge_v']}v,{ru['bridge_f']}f,area={ru['bridge_area']:.4f})")
    check("bmesh_loop_cut_quad", bl["loopcut_v"] == ru["loopcut_v"] and bl["loopcut_f"] == ru["loopcut_f"] and abs(bl["loopcut_area"] - ru["loopcut_area"]) <= 1e-6,
          f"bl=({bl['loopcut_v']}v,{bl['loopcut_f']}f,area={bl['loopcut_area']:.4f}) ru=({ru['loopcut_v']}v,{ru['loopcut_f']}f,area={ru['loopcut_area']:.4f})")
    check("bmesh_dissolve_faces", bl["dissolve_v"] == ru["dissolve_v"] and bl["dissolve_f"] == ru["dissolve_f"] and abs(bl["dissolve_area"] - ru["dissolve_area"]) <= 1e-6,
          f"bl=({bl['dissolve_v']}v,{bl['dissolve_f']}f,area={bl['dissolve_area']:.4f}) ru=({ru['dissolve_v']}v,{ru['dissolve_f']}f,area={ru['dissolve_area']:.4f})")
    check("bmesh_knife_bisect_cube", bl["knife_v"] == ru["knife_v"] and bl["knife_f"] == ru["knife_f"],
          f"bl=({bl['knife_v']}v,{bl['knife_f']}f) ru=({ru['knife_v']}v,{ru['knife_f']}f)")

    passed = sum(1 for v in cases.values() if v["status"] == "PASS")
    failed = sum(1 for v in cases.values() if v["status"] == "FAIL")
    OUT_REPORT.write_text(json.dumps({"blender_version": "5.2.2 LTS", "passed": passed, "failed": failed, "cases": cases}, indent=2), encoding="utf-8")
    print(f"Wave 32 parity report written to {OUT_REPORT}: {passed} PASS / {failed} FAIL")
    for k, v in cases.items():
        print(f"  [{v['status']}] {k}: {v['detail']}")


if __name__ == "__main__":
    main()
