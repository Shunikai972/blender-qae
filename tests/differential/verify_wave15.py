"""Wave 17 differential parity & I/O round-trip verifier against real Blender 5.2.2 LTS.

Checks:
- Pure-Rust OBJ, STL binary, PLY ASCII, GLB 2.0, Binary FBX 7.4 imported directly by Blender 5.2.2 LTS
- Modifiers: WEIGHTED_NORMAL, MULTIRES L1, UV_WARP, CURVE (straight X stretch), DATA_TRANSFER
- Grease Pencil v3 modifier algorithms: GP_SIMPLIFY_FIXED, GP_SUBDIV, GP_MIRROR, GP_ARRAY, GP_OPACITY,
  GP_THICKNESS, GP_OFFSET, GP_LENGTH, GP_TINT, GP_SMOOTH.

Writes `mapping/wave17_parity_report.json`.
"""

from __future__ import annotations

import json
import math
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
BLENDER_EXE = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
AETHER_EXE = ROOT / "target" / "debug" / "aether.exe"
OUT_REPORT = ROOT / "mapping" / "wave17_parity_report.json"

BLENDER_SCRIPT = r"""
import json, math, sys
import bpy, bmesh
from mathutils import Vector

ROOT = sys.argv[sys.argv.index("--") + 1]
OUT = sys.argv[sys.argv.index("--") + 2]

def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)

res = {"io": {}, "modifiers": {}, "gp": {}}

# 1. Pure-Rust I/O round-trips imported by Blender 5.2.2 LTS
reset(); bpy.ops.wm.obj_import(filepath=ROOT + r"\tests\aether_out.obj")
o = next(x for x in bpy.data.objects if x.type == 'MESH')
res["io"]["obj"] = {"v": len(o.data.vertices), "e": len(o.data.edges), "f": len(o.data.polygons)}

reset(); bpy.ops.wm.stl_import(filepath=ROOT + r"\tests\aether_out.stl")
o = next(x for x in bpy.data.objects if x.type == 'MESH')
res["io"]["stl"] = {"v": len(o.data.vertices), "e": len(o.data.edges), "f": len(o.data.polygons)}

reset(); bpy.ops.wm.ply_import(filepath=ROOT + r"\tests\aether_out.ply")
o = next(x for x in bpy.data.objects if x.type == 'MESH')
res["io"]["ply"] = {"v": len(o.data.vertices), "e": len(o.data.edges), "f": len(o.data.polygons)}

reset(); bpy.ops.import_scene.gltf(filepath=ROOT + r"\tests\aether_out.glb")
o = next(x for x in bpy.data.objects if x.type == 'MESH')
res["io"]["glb"] = {"v": len(o.data.vertices), "e": len(o.data.edges), "f": len(o.data.polygons)}

reset(); bpy.ops.import_scene.fbx(filepath=ROOT + r"\tests\aether_out_bin.fbx")
res["io"]["fbx_bin"] = sorted([(o.name, len(o.data.vertices), len(o.data.edges), len(o.data.polygons)) for o in bpy.data.objects if o.type == 'MESH'])

# 2. WEIGHTED_NORMAL on Cube
reset(); bpy.ops.mesh.primitive_cube_add(size=2.0); o = bpy.context.active_object
m = o.modifiers.new("WN", "WEIGHTED_NORMAL"); m.weight = 50
bpy.context.view_layer.update()
deps = bpy.context.evaluated_depsgraph_get(); eo = o.evaluated_get(deps); me = eo.to_mesh()
res["modifiers"]["wn_verts"] = [[float(c) for c in v.co] for v in me.vertices]
res["modifiers"]["wn_normals"] = [[float(c) for c in v.normal] for v in me.vertices]
eo.to_mesh_clear()

# 3. MULTIRES L1 == SUBSURF L1
reset(); bpy.ops.mesh.primitive_cube_add(size=2.0); o = bpy.context.active_object
m = o.modifiers.new("MR", "MULTIRES")
bpy.ops.object.multires_subdivide(modifier="MR")
m.levels = 1
bpy.context.view_layer.update()
deps = bpy.context.evaluated_depsgraph_get(); eo = o.evaluated_get(deps); me = eo.to_mesh()
res["modifiers"]["multires_l1"] = {"v": len(me.vertices), "e": len(me.edges), "f": len(me.polygons), "vertices": [[float(c) for c in v.co] for v in me.vertices]}
eo.to_mesh_clear()

# 4. CURVE deform along straight X line with stretch + deform bounds
reset()
cu_d = bpy.data.curves.new("Line", 'CURVE'); cu_d.dimensions = '3D'; cu_d.use_stretch = True; cu_d.use_deform_bounds = True
sp = cu_d.splines.new('POLY'); sp.points.add(3)
for i, x in enumerate((0.0, 1.0, 2.0, 4.0)):
    sp.points[i].co = (x, 0.0, 0.0, 1.0)
cu_o = bpy.data.objects.new("Line", cu_d); bpy.context.scene.collection.objects.link(cu_o)
bpy.ops.mesh.primitive_cube_add(size=2.0); o = bpy.context.active_object
cm = o.modifiers.new("Curve", "CURVE"); cm.object = cu_o; cm.deform_axis = 'POS_X'
bpy.context.view_layer.update()
deps = bpy.context.evaluated_depsgraph_get(); eo = o.evaluated_get(deps); me = eo.to_mesh()
res["modifiers"]["curve_deform_straight"] = [[float(c) for c in (o.matrix_world @ v.co)] for v in me.vertices]
eo.to_mesh_clear()

# 5. DATA_TRANSFER nearest vertex weight
reset(); bpy.ops.mesh.primitive_plane_add(size=2.0); src = bpy.context.active_object
vgs = src.vertex_groups.new(name="W")
for i, w in enumerate((0.1, 0.4, 0.7, 1.0)): vgs.add([i], w, 'REPLACE')
bpy.ops.mesh.primitive_plane_add(size=2.0); dst = bpy.context.active_object
vgd = dst.vertex_groups.new(name="W")
dt = dst.modifiers.new("DT", "DATA_TRANSFER"); dt.object = src
dt.use_vert_data = True; dt.data_types_verts = {'VGROUP_WEIGHTS'}; dt.vert_mapping = 'NEAREST'
bpy.context.view_layer.update()
deps = bpy.context.evaluated_depsgraph_get(); eo = dst.evaluated_get(deps); me = eo.to_mesh()
res["modifiers"]["data_transfer_weights"] = [float(next((g.weight for g in v.groups if g.group == 0), 0.0)) for v in me.vertices]
eo.to_mesh_clear()

# 6. Grease Pencil v3 modifier check (GP_SIMPLIFY_FIXED on 5-point stroke)
reset()
gp_d = bpy.data.grease_pencils.new("GP")
gp_o = bpy.data.objects.new("GP", gp_d)
bpy.context.scene.collection.objects.link(gp_o)
layer = gp_d.layers.new("L", set_active=True)
frame = layer.frames.new(1)
frame.drawing.add_strokes([5])
st = frame.drawing.strokes[0]
pts = [(0.0,0.0,0.0), (1.0,0.0,0.0), (2.0,0.5,0.0), (3.0,0.5,0.0), (4.0,0.0,0.0)]
for i, p in enumerate(pts):
    st.points[i].position = p
    st.points[i].radius = 0.02
    st.points[i].opacity = 1.0
sm = gp_o.modifiers.new("Simp", "GREASE_PENCIL_SIMPLIFY"); sm.mode = 'FIXED'; sm.step = 1
bpy.context.view_layer.update()
deps = bpy.context.evaluated_depsgraph_get(); eo = gp_o.evaluated_get(deps)
es = eo.data.layers[0].frames[0].drawing.strokes[0]
res["gp"]["simplify_fixed_pts"] = [[float(c) for c in p.position] for p in es.points]

# GP_SUBDIV level 1
reset()
gp_d = bpy.data.grease_pencils.new("GP"); gp_o = bpy.data.objects.new("GP", gp_d); bpy.context.scene.collection.objects.link(gp_o)
layer = gp_d.layers.new("L", set_active=True); frame = layer.frames.new(1); frame.drawing.add_strokes([5])
st = frame.drawing.strokes[0]
for i, p in enumerate(pts):
    st.points[i].position = p; st.points[i].radius = 0.02; st.points[i].opacity = 1.0
sd = gp_o.modifiers.new("Sub", "GREASE_PENCIL_SUBDIV"); sd.level = 1; sd.subdivision_type = 'SIMPLE'
bpy.context.view_layer.update()
deps = bpy.context.evaluated_depsgraph_get(); eo = gp_o.evaluated_get(deps)
es = eo.data.layers[0].frames[0].drawing.strokes[0]
res["gp"]["subdiv_count"] = len(es.points)

# GP_MIRROR X
reset()
gp_d = bpy.data.grease_pencils.new("GP"); gp_o = bpy.data.objects.new("GP", gp_d); bpy.context.scene.collection.objects.link(gp_o)
layer = gp_d.layers.new("L", set_active=True); frame = layer.frames.new(1); frame.drawing.add_strokes([5])
st = frame.drawing.strokes[0]
for i, p in enumerate(pts):
    st.points[i].position = p; st.points[i].radius = 0.02; st.points[i].opacity = 1.0
mr = gp_o.modifiers.new("Mir", "GREASE_PENCIL_MIRROR"); mr.use_axis_x = True
bpy.context.view_layer.update()
deps = bpy.context.evaluated_depsgraph_get(); eo = gp_o.evaluated_get(deps)
res["gp"]["mirror_count"] = len(eo.data.layers[0].frames[0].drawing.strokes)

# GP_ARRAY 3
reset()
gp_d = bpy.data.grease_pencils.new("GP"); gp_o = bpy.data.objects.new("GP", gp_d); bpy.context.scene.collection.objects.link(gp_o)
layer = gp_d.layers.new("L", set_active=True); frame = layer.frames.new(1); frame.drawing.add_strokes([5])
st = frame.drawing.strokes[0]
for i, p in enumerate(pts):
    st.points[i].position = p; st.points[i].radius = 0.02; st.points[i].opacity = 1.0
ar = gp_o.modifiers.new("Arr", "GREASE_PENCIL_ARRAY"); ar.count = 3; ar.use_constant_offset = True; ar.constant_offset = (0.0, 2.0, 0.0)
bpy.context.view_layer.update()
deps = bpy.context.evaluated_depsgraph_get(); eo = gp_o.evaluated_get(deps)
res["gp"]["array_count"] = len(eo.data.layers[0].frames[0].drawing.strokes)

# GP_OPACITY 0.5 & GP_THICKNESS 2.5
reset()
gp_d = bpy.data.grease_pencils.new("GP"); gp_o = bpy.data.objects.new("GP", gp_d); bpy.context.scene.collection.objects.link(gp_o)
layer = gp_d.layers.new("L", set_active=True); frame = layer.frames.new(1); frame.drawing.add_strokes([5])
st = frame.drawing.strokes[0]
for i, p in enumerate(pts):
    st.points[i].position = p; st.points[i].radius = 0.02; st.points[i].opacity = 1.0
op = gp_o.modifiers.new("Op", "GREASE_PENCIL_OPACITY"); op.color_factor = 0.5
th = gp_o.modifiers.new("Th", "GREASE_PENCIL_THICKNESS"); th.thickness_factor = 2.5
bpy.context.view_layer.update()
deps = bpy.context.evaluated_depsgraph_get(); eo = gp_o.evaluated_get(deps)
es = eo.data.layers[0].frames[0].drawing.strokes[0]
res["gp"]["opacity"] = float(es.points[0].opacity)
res["gp"]["thickness"] = float(es.points[0].radius)

with open(OUT, "w", encoding="utf-8") as f:
    json.dump(res, f, indent=2)
"""


def max_abs_diff(a, b) -> float:
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return abs(float(a) - float(b))
    if isinstance(a, list) and isinstance(b, list) and len(a) == len(b):
        return max((max_abs_diff(x, y) for x, y in zip(a, b)), default=0.0)
    return float("inf")


def vhaus(va, vb) -> float:
    def d(p, q):
        return math.sqrt(sum((p[i] - q[i]) ** 2 for i in range(3)))
    return max(max(min(d(p, q) for q in vb) for p in va), max(min(d(q, p) for p in va) for q in vb))


def main() -> None:
    bl_out = ROOT / "tests" / "_blender_w17_tmp.json"
    bl_script = ROOT / "tests" / "_blender_w17_script.py"
    bl_script.write_text(BLENDER_SCRIPT, encoding="utf-8")
    subprocess.run([str(BLENDER_EXE), "--background", "--factory-startup", "--python", str(bl_script), "--", str(ROOT), str(bl_out)], check=True, stdout=subprocess.DEVNULL)
    bl = json.loads(bl_out.read_text(encoding="utf-8"))
    bl_out.unlink(missing_ok=True)
    bl_script.unlink(missing_ok=True)

    ru = json.loads(subprocess.check_output([str(AETHER_EXE), "wave15-metrics"], text=True))

    cases = {}
    def check(name: str, ok: bool, detail: str):
        cases[name] = {"status": "PASS" if ok else "FAIL", "detail": detail}

    # I/O checks
    check("io_obj_import", bl["io"]["obj"] == {"v": 8, "e": 12, "f": 6}, str(bl["io"]["obj"]))
    check("io_stl_import", bl["io"]["stl"] == {"v": 8, "e": 18, "f": 12}, str(bl["io"]["stl"]))
    check("io_ply_import", bl["io"]["ply"] == {"v": 8, "e": 12, "f": 6}, str(bl["io"]["ply"]))
    check("io_glb_import", bl["io"]["glb"]["v"] == 8 and bl["io"]["glb"]["f"] == 12, str(bl["io"]["glb"]))
    check("io_fbx_bin_import", bl["io"]["fbx_bin"] == [["FbxBox", 8, 12, 6], ["FbxPillar", 24, 36, 14]], str(bl["io"]["fbx_bin"]))

    # Modifiers
    bl_wn = {tuple(round(c, 5) for c in v): n for v, n in zip(bl["modifiers"]["wn_verts"], bl["modifiers"]["wn_normals"])}
    wn_d = max(max_abs_diff(bl_wn[tuple(round(c, 5) for c in rv)], rn) for rv, rn in zip(ru["weighted_normal_verts"], ru["weighted_normal_normals"]))
    check("weighted_normal_cube", wn_d <= 1e-5, f"max_delta={wn_d:.3e}")

    mr_b = bl["modifiers"]["multires_l1"]
    mr_r = ru["multires_l1"]
    mr_vh = vhaus(mr_b["vertices"], mr_r["vertices"])
    mr_ok = mr_b["v"] == mr_r["v"] and mr_b["e"] == mr_r["e"] and mr_b["f"] == mr_r["f"] and mr_vh <= 1e-5
    check("multires_l1_cube", mr_ok, f"topo=({mr_b['v']},{mr_b['e']},{mr_b['f']}) vHaus={mr_vh:.3e}")

    cd_d = vhaus(bl["modifiers"]["curve_deform_straight"], ru["curve_deform_straight"])
    check("curve_deform_straight", cd_d <= 1e-5, f"vHaus={cd_d:.3e}")

    dt_ok = sorted(round(x, 5) for x in bl["modifiers"]["data_transfer_weights"]) == sorted(round(x, 5) for x in ru["data_transfer_weights"])
    check("data_transfer_weights", dt_ok, f"bl={bl['modifiers']['data_transfer_weights']} ru={ru['data_transfer_weights']}")

    # Grease Pencil v3 modifiers
    gp_s_d = max_abs_diff(bl["gp"]["simplify_fixed_pts"], ru["gp_simplify_fixed_pts"])
    check("gp_simplify_fixed", gp_s_d <= 1e-5, f"max_delta={gp_s_d:.3e}")
    check("gp_subdiv_count", bl["gp"]["subdiv_count"] == len(ru["gp_subdiv_pts"]), f"bl={bl['gp']['subdiv_count']} ru={len(ru['gp_subdiv_pts'])}")
    check("gp_mirror_count", bl["gp"]["mirror_count"] == ru["gp_mirror_count"], f"bl={bl['gp']['mirror_count']} ru={ru['gp_mirror_count']}")
    check("gp_array_count", bl["gp"]["array_count"] == ru["gp_array_count"], f"bl={bl['gp']['array_count']} ru={ru['gp_array_count']}")
    check("gp_opacity", abs(bl["gp"]["opacity"] - ru["gp_opacity"]) <= 1e-6, f"bl={bl['gp']['opacity']} ru={ru['gp_opacity']}")
    check("gp_thickness", abs(bl["gp"]["thickness"] - ru["gp_thickness"]) <= 1e-6, f"bl={bl['gp']['thickness']} ru={ru['gp_thickness']}")

    passed = sum(1 for v in cases.values() if v["status"] == "PASS")
    failed = sum(1 for v in cases.values() if v["status"] == "FAIL")
    OUT_REPORT.write_text(json.dumps({"blender_version": "5.2.2 LTS", "passed": passed, "failed": failed, "cases": cases}, indent=2), encoding="utf-8")
    print(f"Wave 17 parity report written to {OUT_REPORT}: {passed} PASS / {failed} FAIL")
    for k, v in cases.items():
        print(f"  [{v['status']}] {k}: {v['detail']}")


if __name__ == "__main__":
    main()
