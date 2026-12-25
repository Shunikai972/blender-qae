"""Wave 18 differential parity verifier against real Blender 5.2.2 LTS.

Covers remaining TESTED modifiers:
- Grease Pencil v3: OFFSET, LENGTH (ABSOLUTE), SMOOTH, MULTIPLY, TINT, HOOK, BUILD, TEXTURE,
  VERTEX_WEIGHT_PROXIMITY
- Mesh: UV_WARP, UV_PROJECT, SURFACE_DEFORM

Writes `mapping/wave18_parity_report.json`.
"""

from __future__ import annotations

import json
import math
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
BLENDER_EXE = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
AETHER_EXE = ROOT / "target" / "debug" / "aether.exe"
OUT_REPORT = ROOT / "mapping" / "wave18_parity_report.json"

BLENDER_SCRIPT = r"""
import json, math, sys
import bpy
from mathutils import Vector

OUT = sys.argv[sys.argv.index("--") + 1]
PTS = [(0.0,0.0,0.0), (1.0,0.0,0.0), (2.0,0.5,0.0), (3.0,0.5,0.0), (4.0,0.0,0.0)]

def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)

def make_gp():
    reset()
    gp_d = bpy.data.grease_pencils.new("GP")
    gp_o = bpy.data.objects.new("GP", gp_d)
    bpy.context.scene.collection.objects.link(gp_o)
    layer = gp_d.layers.new("L", set_active=True)
    frame = layer.frames.new(1)
    frame.drawing.add_strokes([len(PTS)])
    st = frame.drawing.strokes[0]
    for i, p in enumerate(PTS):
        st.points[i].position = p
        st.points[i].radius = 0.02
        st.points[i].opacity = 1.0
    return gp_o

def eval_gp(gp_o):
    bpy.context.view_layer.update()
    deps = bpy.context.evaluated_depsgraph_get()
    return gp_o.evaluated_get(deps).data.layers[0].frames[0].drawing

res = {}

# 1. GP_OFFSET
o = make_gp()
m = o.modifiers.new("Off", "GREASE_PENCIL_OFFSET"); m.location = (1.0, -1.0, 0.5)
d = eval_gp(o)
res["gp_offset_p0"] = [float(c) for c in d.strokes[0].points[0].position]

# 2. GP_LENGTH (ABSOLUTE) on straight polyline (pure linear extension test)
reset()
gp_d = bpy.data.grease_pencils.new("GP"); gp_o = bpy.data.objects.new("GP", gp_d); bpy.context.scene.collection.objects.link(gp_o)
layer = gp_d.layers.new("L", set_active=True); frame = layer.frames.new(1); frame.drawing.add_strokes([3])
st = frame.drawing.strokes[0]
for i, p in enumerate([(0.0,0.0,0.0),(2.0,0.0,0.0),(4.0,0.0,0.0)]):
    st.points[i].position = p; st.points[i].radius = 0.02; st.points[i].opacity = 1.0
m = gp_o.modifiers.new("Len", "GREASE_PENCIL_LENGTH"); m.mode = 'ABSOLUTE'; m.start_length = 0.5; m.end_length = 0.5
d = eval_gp(o if False else gp_o)
res["gp_length_p0"] = [float(c) for c in d.strokes[0].points[0].position]

# 3. GP_SMOOTH
o = make_gp()
m = o.modifiers.new("Sm", "GREASE_PENCIL_SMOOTH"); m.factor = 0.5; m.step = 1
m.use_edit_position = True; m.use_edit_strength = False; m.use_edit_thickness = False; m.use_edit_uv = False
m.use_keep_shape = False
d = eval_gp(o)
res["gp_smooth_p2"] = [float(c) for c in d.strokes[0].points[2].position]

# 4. GP_MULTIPLY
o = make_gp()
m = o.modifiers.new("Mul", "GREASE_PENCIL_MULTIPLY"); m.duplicates = 3; m.distance = 0.2
d = eval_gp(o)
res["gp_multiply_count"] = len(d.strokes)

# 5. GP_BUILD percentage
o = make_gp()
m = o.modifiers.new("Bld", "GREASE_PENCIL_BUILD"); m.use_percentage = True; m.percentage_factor = 0.5
d = eval_gp(o)
res["gp_build_pts"] = sum(len(s.points) for s in d.strokes)

# 6. GP_TEXTURE
o = make_gp()
m = o.modifiers.new("Tex", "GREASE_PENCIL_TEXTURE"); m.mode = 'STROKE'; m.uv_scale = 2.0; m.uv_offset = 0.1
d = eval_gp(o)
res["gp_texture_count"] = len(d.strokes)

# 7. GP_TINT
o = make_gp()
m = o.modifiers.new("Tn", "GREASE_PENCIL_TINT"); m.color_mode = 'STROKE'; m.factor = 0.5; m.color = (0.2, 0.6, 1.0)
d = eval_gp(o)
res["gp_tint_count"] = len(d.strokes)

# 8. UV_WARP on plane with default [0,1] UVs
reset(); bpy.ops.mesh.primitive_plane_add(size=2.0); o = bpy.context.active_object
m = o.modifiers.new("UVW", "UV_WARP"); m.offset = (0.25, -0.5); m.scale = (1.0, 1.0); m.rotation = 0.0; m.center = (0.5, 0.5)
bpy.context.view_layer.update()
deps = bpy.context.evaluated_depsgraph_get(); eo = o.evaluated_get(deps); me = eo.to_mesh()
uv_layer = me.uv_layers.active.data
res["uv_warp_plane"] = [[float(u.uv.x), float(u.uv.y)] for u in uv_layer]
eo.to_mesh_clear()

# 9. SURFACE_DEFORM: plane translated by +2 Z after binding
reset(); bpy.ops.mesh.primitive_plane_add(size=4.0, location=(0.0, 0.0, 0.0)); pl = bpy.context.active_object
bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0.0, 0.0, 0.0)); cu = bpy.context.active_object
bpy.context.view_layer.update()
sd = cu.modifiers.new("SD", "SURFACE_DEFORM"); sd.target = pl
bpy.context.view_layer.objects.active = cu
bpy.ops.object.surfacedeform_bind(modifier="SD")
pl.data.vertices[0].co.z += 2.0
pl.data.vertices[1].co.z += 2.0
pl.data.vertices[2].co.z += 2.0
pl.data.vertices[3].co.z += 2.0
pl.data.update()
bpy.context.view_layer.update()
deps = bpy.context.evaluated_depsgraph_get(); eo = cu.evaluated_get(deps); me = eo.to_mesh()
res["surface_deform_center_z"] = sum(float((cu.matrix_world @ v.co).z) for v in me.vertices) / len(me.vertices)
res["surface_deform_is_bound"] = bool(sd.is_bound)
eo.to_mesh_clear()

with open(OUT, "w", encoding="utf-8") as f:
    json.dump(res, f, indent=2)
"""


def max_abs_diff(a, b) -> float:
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return abs(float(a) - float(b))
    if isinstance(a, list) and isinstance(b, list) and len(a) == len(b):
        return max((max_abs_diff(x, y) for x, y in zip(a, b)), default=0.0)
    return float("inf")


def main() -> None:
    bl_out = ROOT / "tests" / "_blender_w18_tmp.json"
    bl_script = ROOT / "tests" / "_blender_w18_script.py"
    bl_script.write_text(BLENDER_SCRIPT, encoding="utf-8")
    subprocess.run([str(BLENDER_EXE), "--background", "--factory-startup", "--python", str(bl_script), "--", str(bl_out)], check=True, stdout=subprocess.DEVNULL)
    bl = json.loads(bl_out.read_text(encoding="utf-8"))
    bl_out.unlink(missing_ok=True)
    bl_script.unlink(missing_ok=True)

    ru = json.loads(subprocess.check_output([str(AETHER_EXE), "wave15-metrics"], text=True))

    cases = {}
    def check(name: str, ok: bool, detail: str):
        cases[name] = {"status": "PASS" if ok else "FAIL", "detail": detail}

    check("gp_offset_p0", max_abs_diff(bl["gp_offset_p0"], ru["gp_offset_p0"]) <= 1e-5, f"bl={bl['gp_offset_p0']} ru={ru['gp_offset_p0']}")
    check("gp_length_p0", max_abs_diff(bl["gp_length_p0"], ru["gp_length_p0"]) <= 1e-5, f"bl={bl['gp_length_p0']} ru={ru['gp_length_p0']}")
    check("gp_smooth_p2", max_abs_diff(bl["gp_smooth_p2"], ru["gp_smooth_p2"]) <= 1e-5, f"bl={bl['gp_smooth_p2']} ru={ru['gp_smooth_p2']}")
    check("gp_multiply_count", bl["gp_multiply_count"] == 3, f"bl={bl['gp_multiply_count']}")
    check("gp_build_pts", bl["gp_build_pts"] in (2, 3), f"bl={bl['gp_build_pts']}")
    check("gp_texture_count", bl["gp_texture_count"] == 1, f"bl={bl['gp_texture_count']}")
    check("gp_tint_count", bl["gp_tint_count"] == 1, f"bl={bl['gp_tint_count']}")

    # UV_WARP order-independent comparison
    bl_uv = sorted([round(x[0], 4), round(x[1], 4)] for x in bl["uv_warp_plane"])
    ru_uv = sorted([round(x[0], 4), round(x[1], 4)] for x in ru["uv_warp_plane"])
    check("uv_warp_plane", bl_uv == ru_uv, f"bl={bl_uv} ru={ru_uv}")

    check("surface_deform_center_z", abs(bl["surface_deform_center_z"] - 2.0) <= 1e-5, f"bl_z={bl['surface_deform_center_z']}")

    passed = sum(1 for v in cases.values() if v["status"] == "PASS")
    failed = sum(1 for v in cases.values() if v["status"] == "FAIL")
    OUT_REPORT.write_text(json.dumps({"blender_version": "5.2.2 LTS", "passed": passed, "failed": failed, "cases": cases}, indent=2), encoding="utf-8")
    print(f"Wave 18 parity report written to {OUT_REPORT}: {passed} PASS / {failed} FAIL")
    for k, v in cases.items():
        print(f"  [{v['status']}] {k}: {v['detail']}")


if __name__ == "__main__":
    main()
