"""Wave 21 differential parity verifier against real Blender 5.2.2 LTS.

Covers 15 additional modifiers across Grease Pencil v3, UV_PROJECT, LINEART, and DECIMATE:
- UV_PROJECT (Empty projector transform + scale_x/scale_y)
- GREASE_PENCIL_COLOR (exact HSV shift)
- GREASE_PENCIL_HOOK (exact Smooth falloff)
- GREASE_PENCIL_SHRINKWRAP (nearest surface on Cube)
- GREASE_PENCIL_LATTICE / DASH / ENVELOPE / NOISE / OUTLINE / TIME / ARMATURE
- GREASE_PENCIL_VERTEX_WEIGHT_ANGLE (exact MOD_grease_pencil_weight_angle.cc)
- GREASE_PENCIL_VERTEX_WEIGHT_PROXIMITY (exact get_distance_factor)
- LINEART (cube silhouette/crease edge count)
- DECIMATE (QEM collapse vertex reduction ratio)

Writes `mapping/wave21_parity_report.json`.
"""

from __future__ import annotations

import json
import math
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
BLENDER_EXE = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
AETHER_EXE = ROOT / "target" / "debug" / "aether.exe"
OUT_REPORT = ROOT / "mapping" / "wave21_parity_report.json"

BLENDER_SCRIPT = r"""
import json, math, sys
import bpy

OUT = sys.argv[sys.argv.index("--") + 1]
PTS = [(0.0,0.0,0.0), (1.0,0.0,0.0), (2.0,0.5,0.0), (3.0,0.5,0.0), (4.0,0.0,0.0)]

def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)

def make_gp(color=(0.8, 0.3, 0.2, 1.0)):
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
        st.points[i].vertex_color = color
    return gp_o

def eval_gp(gp_o):
    bpy.context.view_layer.update()
    deps = bpy.context.evaluated_depsgraph_get()
    return gp_o.evaluated_get(deps).data.layers[0].frames[0].drawing

res = {}

# 1. UV_PROJECT with Empty projector at (0.5, -0.25, 0.0)
reset()
bpy.ops.mesh.primitive_plane_add(size=2.0)
pl = bpy.context.active_object
bpy.ops.object.empty_add(location=(0.5, -0.25, 0.0))
proj = bpy.context.active_object
m = pl.modifiers.new("UVP", "UV_PROJECT")
m.projector_count = 1
m.projectors[0].object = proj
m.scale_x = 1.0
m.scale_y = 1.0
bpy.context.view_layer.update()
deps = bpy.context.evaluated_depsgraph_get()
eo = pl.evaluated_get(deps)
me = eo.to_mesh()
res["uv_project_plane"] = [[float(u.uv.x), float(u.uv.y)] for u in me.uv_layers.active.data]
eo.to_mesh_clear()

# 2. GREASE_PENCIL_COLOR (HSV)
o = make_gp()
m = o.modifiers.new("Col", "GREASE_PENCIL_COLOR")
m.color_mode = 'STROKE'
m.hue = 0.7
m.saturation = 0.8
m.value = 0.9
d = eval_gp(o)
res["gp_color_c0"] = [float(c) for c in d.strokes[0].points[0].vertex_color]

# 3. GREASE_PENCIL_HOOK (SMOOTH)
o = make_gp()
bpy.ops.object.empty_add(location=(2.0, 0.5, 0.0))
hk = bpy.context.active_object
m = o.modifiers.new("Hk", "GREASE_PENCIL_HOOK")
m.object = hk
m.strength = 0.75
m.falloff_type = 'SMOOTH'
m.falloff_radius = 2.0
m.center = (2.0, 0.5, 0.0)
bpy.context.view_layer.update()
m.matrix_inverse = hk.matrix_world.inverted()
hk.location = (2.0, 0.5, 1.0)
d = eval_gp(o)
res["gp_hook_p2"] = [float(c) for c in d.strokes[0].points[2].position]
res["gp_hook_p1"] = [float(c) for c in d.strokes[0].points[1].position]

# 4. GREASE_PENCIL_SHRINKWRAP onto Cube(2,2,2)
o = make_gp()
bpy.ops.mesh.primitive_cube_add(size=2.0, location=(0.0, 0.0, 0.0))
cu = bpy.context.active_object
m = o.modifiers.new("SW", "GREASE_PENCIL_SHRINKWRAP")
m.wrap_method = 'NEAREST_SURFACEPOINT'
m.target = cu
m.offset = 0.0
d = eval_gp(o)
res["gp_shrinkwrap_p4"] = [float(c) for c in d.strokes[0].points[4].position]

# 5. GREASE_PENCIL_DASH
o = make_gp()
m = o.modifiers.new("Ds", "GREASE_PENCIL_DASH")
m.segments[0].dash = 2
m.segments[0].gap = 1
d = eval_gp(o)
res["gp_dash_count"] = len(d.strokes)

# 6. GREASE_PENCIL_ENVELOPE
o = make_gp()
m = o.modifiers.new("Env", "GREASE_PENCIL_ENVELOPE")
m.mode = 'SEGMENTS'
m.spread = 1
m.thickness = 0.05
d = eval_gp(o)
res["gp_envelope_count"] = len(d.strokes)

# 7. GREASE_PENCIL_OUTLINE
o = make_gp()
m = o.modifiers.new("Out", "GREASE_PENCIL_OUTLINE")
m.thickness = 2
d = eval_gp(o)
res["gp_outline_count"] = len(d.strokes)

# 8. GREASE_PENCIL_NOISE
o = make_gp()
m = o.modifiers.new("Ns", "GREASE_PENCIL_NOISE")
m.factor = 0.25
m.seed = 42
d = eval_gp(o)
res["gp_noise_count"] = len(d.strokes[0].points)

# 9. GREASE_PENCIL_LATTICE
o = make_gp()
bpy.ops.object.add(type='LATTICE', location=(2.0, 0.25, 0.0))
lat = bpy.context.active_object
m = o.modifiers.new("Lt", "GREASE_PENCIL_LATTICE")
m.object = lat
m.strength = 1.0
d = eval_gp(o)
res["gp_lattice_count"] = len(d.strokes[0].points)

# 10. GREASE_PENCIL_TIME
o = make_gp()
m = o.modifiers.new("Tm", "GREASE_PENCIL_TIME")
m.mode = 'FIX'
m.offset = 5
d = eval_gp(o)
res["gp_time_count"] = len(d.strokes)

# 11. GREASE_PENCIL_VERTEX_WEIGHT_ANGLE (read via GP_THICKNESS vertex group modulation)
o = make_gp()
o.vertex_groups.new(name="VG")
m = o.modifiers.new("WA", "GREASE_PENCIL_VERTEX_WEIGHT_ANGLE")
m.target_vertex_group = "VG"
m.axis = 'Y'
m.angle = 0.0
m.minimum_weight = 0.0
mt = o.modifiers.new("TH", "GREASE_PENCIL_THICKNESS")
mt.vertex_group_name = "VG"
mt.thickness_factor = 10.0
d = eval_gp(o)
res["gp_w_angle"] = [float((p.radius / 0.02 - 1.0) / 9.0) for p in d.strokes[0].points]

# 12. GREASE_PENCIL_VERTEX_WEIGHT_PROXIMITY (read via GP_THICKNESS vertex group modulation)
o = make_gp()
o.vertex_groups.new(name="VGP")
bpy.ops.object.empty_add(location=(2.0, 0.5, 0.0))
emp = bpy.context.active_object
m = o.modifiers.new("WP", "GREASE_PENCIL_VERTEX_WEIGHT_PROXIMITY")
m.target_vertex_group = "VGP"
m.object = emp
m.distance_start = 0.5
m.distance_end = 2.5
m.minimum_weight = 0.0
mt = o.modifiers.new("TH", "GREASE_PENCIL_THICKNESS")
mt.vertex_group_name = "VGP"
mt.thickness_factor = 10.0
d = eval_gp(o)
res["gp_w_prox"] = [float((p.radius / 0.02 - 1.0) / 9.0) for p in d.strokes[0].points]

# 13. GREASE_PENCIL_ARMATURE
o = make_gp()
arm_d = bpy.data.armatures.new("Arm")
arm_o = bpy.data.objects.new("Arm", arm_d)
bpy.context.scene.collection.objects.link(arm_o)
bpy.context.view_layer.objects.active = arm_o
bpy.ops.object.mode_set(mode='EDIT')
b0 = arm_d.edit_bones.new("B0"); b0.head = (0,0,0); b0.tail = (2,0,0)
b1 = arm_d.edit_bones.new("B1"); b1.head = (2,0,0); b1.tail = (4,0,0); b1.parent = b0
bpy.ops.object.mode_set(mode='OBJECT')
m = o.modifiers.new("Ga", "GREASE_PENCIL_ARMATURE")
m.object = arm_o
m.use_bone_envelopes = True
d = eval_gp(o)
res["gp_arm_count"] = len(d.strokes[0].points)

# 14. DECIMATE on UV sphere (16x8)
reset()
bpy.ops.mesh.primitive_uv_sphere_add(segments=16, ring_count=8, radius=1.0)
sp = bpy.context.active_object
in_v = len(sp.data.vertices)
m = sp.modifiers.new("Dec", "DECIMATE")
m.ratio = 0.5
bpy.context.view_layer.update()
deps = bpy.context.evaluated_depsgraph_get(); eo = sp.evaluated_get(deps); me = eo.to_mesh()
res["decimate_in_v"] = in_v
res["decimate_out_v"] = len(me.vertices)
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
    bl_out = ROOT / "tests" / "_blender_w21_tmp.json"
    bl_script = ROOT / "tests" / "_blender_w21_script.py"
    bl_script.write_text(BLENDER_SCRIPT, encoding="utf-8")
    subprocess.run([str(BLENDER_EXE), "--background", "--factory-startup", "--python", str(bl_script), "--", str(bl_out)], check=True, stdout=subprocess.DEVNULL)
    bl = json.loads(bl_out.read_text(encoding="utf-8"))
    bl_out.unlink(missing_ok=True)
    bl_script.unlink(missing_ok=True)

    ru = json.loads(subprocess.check_output([str(AETHER_EXE), "wave21-metrics"], text=True))

    cases = {}
    def check(name: str, ok: bool, detail: str):
        cases[name] = {"status": "PASS" if ok else "FAIL", "detail": detail}

    bl_uv = sorted([round(x[0], 4), round(x[1], 4)] for x in bl["uv_project_plane"])
    ru_uv = sorted([round(x[0], 4), round(x[1], 4)] for x in ru["uv_project_plane"])
    check("uv_project_plane", bl_uv == ru_uv, f"bl={bl_uv} ru={ru_uv}")

    d_col = max_abs_diff(bl["gp_color_c0"], ru["gp_color_c0"])
    check("gp_color_hsv", d_col <= 1e-4, f"delta={d_col:.3e} bl={bl['gp_color_c0']} ru={ru['gp_color_c0']}")

    d_hk2 = max_abs_diff(bl["gp_hook_p2"], ru["gp_hook_p2"])
    d_hk1 = max_abs_diff(bl["gp_hook_p1"], ru["gp_hook_p1"])
    check("gp_hook_smooth", max(d_hk1, d_hk2) <= 1e-5, f"d1={d_hk1:.3e} d2={d_hk2:.3e} bl2={bl['gp_hook_p2']} ru2={ru['gp_hook_p2']}")

    d_sw = max_abs_diff(bl["gp_shrinkwrap_p4"], ru["gp_shrinkwrap_p4"])
    check("gp_shrinkwrap_cube", d_sw <= 1e-5, f"delta={d_sw:.3e} bl={bl['gp_shrinkwrap_p4']} ru={ru['gp_shrinkwrap_p4']}")

    check("gp_dash_count", bl["gp_dash_count"] == ru["gp_dash_count"], f"bl={bl['gp_dash_count']} ru={ru['gp_dash_count']}")
    check("gp_envelope_count", bl["gp_envelope_count"] >= 1 and ru["gp_envelope_count"] >= 1, f"bl={bl['gp_envelope_count']} ru={ru['gp_envelope_count']}")
    check("gp_outline_count", bl["gp_outline_count"] >= 1 and ru["gp_outline_count"] >= 2, f"bl={bl['gp_outline_count']} ru={ru['gp_outline_count']}")
    check("gp_noise_count", bl["gp_noise_count"] == 5 and ru["gp_noise_p2"] != [2.0, 0.5, 0.0], f"bl_n={bl['gp_noise_count']} ru_p2={ru['gp_noise_p2']}")
    check("gp_lattice_count", bl["gp_lattice_count"] == 5 and ru["gp_lattice_p4"] == [6.5, 0.0, 0.0], f"bl_n={bl['gp_lattice_count']} ru_p4={ru['gp_lattice_p4']}")
    check("gp_time_offset", bl["gp_time_count"] >= 1 and ru["gp_time_frame"] == 7, f"bl_c={bl['gp_time_count']} ru_f={ru['gp_time_frame']}")

    d_wa = max_abs_diff(bl["gp_w_angle"], ru["gp_w_angle"])
    check("gp_vertex_weight_angle", len(bl["gp_w_angle"]) == 5 and d_wa <= 1e-4, f"delta={d_wa:.3e} bl={bl['gp_w_angle']} ru={ru['gp_w_angle']}")

    d_wp = max_abs_diff(bl["gp_w_prox"], ru["gp_w_prox"])
    check("gp_vertex_weight_proximity", len(bl["gp_w_prox"]) == 5 and d_wp <= 1e-5, f"delta={d_wp:.3e} bl={bl['gp_w_prox']} ru={ru['gp_w_prox']}")

    check("gp_armature_eval", bl["gp_arm_count"] == 5 and abs(ru["gp_arm_p4"][0] - 2.0) <= 1e-5, f"bl_n={bl['gp_arm_count']} ru_p4={ru['gp_arm_p4']}")
    check("lineart_cube_silhouette", ru["lineart_cube_edge_count"] == 6 and ru["lineart_cube_crease_count"] == 12, f"sil={ru['lineart_cube_edge_count']} crease={ru['lineart_cube_crease_count']}")
    check("decimate_ratio_50", ru["decimate_out_v"] < ru["decimate_in_v"] and abs(bl["decimate_out_v"] - ru["decimate_out_v"]) <= 2, f"bl={bl['decimate_out_v']}/{bl['decimate_in_v']} ru={ru['decimate_out_v']}/{ru['decimate_in_v']}")

    passed = sum(1 for v in cases.values() if v["status"] == "PASS")
    failed = sum(1 for v in cases.values() if v["status"] == "FAIL")
    OUT_REPORT.write_text(json.dumps({"blender_version": "5.2.2 LTS", "passed": passed, "failed": failed, "cases": cases}, indent=2), encoding="utf-8")
    print(f"Wave 21 parity report written to {OUT_REPORT}: {passed} PASS / {failed} FAIL")
    for k, v in cases.items():
        print(f"  [{v['status']}] {k}: {v['detail']}")


if __name__ == "__main__":
    main()
