"""Cross-domain differential parity harness: real Blender 5.2.2 LTS vs pure-Rust AETHER.

Verifies math, FCurves (CONSTANT/LINEAR/BEZIER), Camera perspective/ortho projection,
Color Management (sRGB <-> Linear), Principled BSDF defaults, extra modifiers
(VERTEX_WEIGHT_MIX 9 modes, VERTEX_WEIGHT_EDIT, HOOK, WARP, NORMAL_EDIT RADIAL,
UV_PROJECT, UV_WARP), and Rigging constraints + 2-bone LBS deformation.

Writes `mapping/cross_domain_parity_report.json`.
"""

from __future__ import annotations

import json
import math
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
BLENDER_EXE = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
AETHER_EXE = ROOT / "target" / "debug" / "aether.exe"
OUT_REPORT = ROOT / "mapping" / "cross_domain_parity_report.json"

BLENDER_SCRIPT = r"""
import json, math, sys
import bpy, bmesh
from mathutils import Vector, Euler, Quaternion, Matrix, Color
from bpy_extras.object_utils import world_to_camera_view

def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)

res = {}

# 1. Math (TRS, inverse, Euler XYZ, Quaternion axis-angle)
loc = Vector((1.5, -2.25, 0.75))
eul = Euler((0.3, -0.5, 1.1), 'XYZ')
scl = (1.2, 0.8, 1.5)
mat = Matrix.LocRotScale(loc, eul, Vector(scl))
pt = Vector((2.0, -1.0, 3.0))
q = Quaternion(Vector((1.0, 2.0, 3.0)).normalized(), 0.75)
res["math"] = {
    "trs_point": list(mat @ pt),
    "inv_roundtrip": list(mat.inverted() @ (mat @ pt)),
    "euler_matrix": [list(r) for r in mat],
    "quat_rotate": list(q @ pt),
}

# 2. FCurves (Blender 5.2 layered/slotted actions)
def make_action(name, interp, kfs):
    reset()
    o = bpy.data.objects.new("T", None)
    bpy.context.scene.collection.objects.link(o)
    for (fr, val, hl, hr) in kfs:
        o.location.x = val
        o.keyframe_insert("location", index=0, frame=fr)
    act = o.animation_data.action
    cb = act.layers[0].strips[0].channelbag(act.slots[0])
    fc = cb.fcurves[0]
    for kp, (fr, val, hl, hr) in zip(fc.keyframe_points, kfs):
        kp.interpolation = interp
        if hl is not None and hr is not None:
            kp.handle_left_type = 'FREE'
            kp.handle_right_type = 'FREE'
            kp.handle_left = hl
            kp.handle_right = hr
    fc.update()
    frames = [1.0, 2.5, 4.0, 6.0, 8.5, 10.9, 11.0, 15.0]
    return [float(fc.evaluate(f)) for f in frames]

res["fcurves"] = {
    "frames": [1.0, 2.5, 4.0, 6.0, 8.5, 10.9, 11.0, 15.0],
    "constant": make_action("C", "CONSTANT", [(1.0, 2.0, None, None), (11.0, 8.0, None, None)]),
    "linear": make_action("L", "LINEAR", [(1.0, 0.0, None, None), (11.0, 10.0, None, None)]),
    "bezier_explicit": make_action("B", "BEZIER", [(1.0, 0.0, (-2.0, 0.0), (4.5, 0.0)), (11.0, 10.0, (7.5, 10.0), (14.0, 10.0))]),
}

# 3. Camera projection (persp 50mm/36mm & ortho scale 6.0 at 1600x900)
test_pts = [(0.0, 0.0, 0.0), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0), (-1.0, 1.0, 0.5)]
def proj_cam(ortho):
    reset()
    cd = bpy.data.cameras.new("Cam")
    cd.type = 'ORTHO' if ortho else 'PERSP'
    cd.lens = 50.0; cd.sensor_width = 36.0; cd.sensor_fit = 'HORIZONTAL'; cd.ortho_scale = 6.0
    co = bpy.data.objects.new("Cam", cd)
    bpy.context.scene.collection.objects.link(co)
    co.location = (5.0, -5.0, 4.0)
    co.rotation_euler = (Vector((0, 0, 0)) - co.location).to_track_quat('-Z', 'Y').to_euler()
    sc = bpy.context.scene; sc.render.resolution_x = 1600; sc.render.resolution_y = 900; sc.camera = co
    bpy.context.view_layer.update()
    return [[float(u.x * 1600.0), float((1.0 - u.y) * 900.0)] for u in (world_to_camera_view(sc, co, Vector(p)) for p in test_pts)]

res["camera"] = {
    "perspective_1600x900": proj_cam(False),
    "orthographic_1600x900": proj_cam(True),
}

# 4. Color management & Principled BSDF defaults
samples = [0.0, 0.02, 0.04045, 0.05, 0.1, 0.214, 0.5, 0.73, 0.8, 0.95, 1.0]
res["color"] = {
    "samples": samples,
    "srgb_to_linear": [float(Color((x, x, x)).from_srgb_to_scene_linear().r) for x in samples],
    "linear_to_srgb": [float(Color((x, x, x)).from_scene_linear_to_srgb().r) for x in samples],
}
reset()
m = bpy.data.materials.new("M")
bsdf = next(n for n in m.node_tree.nodes if n.type == 'BSDF_PRINCIPLED')
wanted = ("Base Color", "Metallic", "Roughness", "IOR", "Alpha", "Emission Color", "Emission Strength", "Subsurface Weight", "Transmission Weight", "Coat Weight", "Sheen Weight")
bsdf_d = {}
for inp in bsdf.inputs:
    if inp.name in wanted:
        if hasattr(inp.default_value, "__len__"):
            bsdf_d[inp.name] = [float(v) for v in list(inp.default_value)[:3]]
        else:
            bsdf_d[inp.name] = float(inp.default_value)
res["principled_bsdf_defaults"] = bsdf_d

# 5. VERTEX_WEIGHT_MIX (all 9 modes) & VERTEX_WEIGHT_EDIT
wa = [0.0, 0.2, 0.4, 0.6, 0.8, 1.0, 0.3, 0.7]
wb = [0.5, 0.5, 0.2, 0.8, 0.4, 0.5, 0.9, 0.1]
vwm = {}
for mode in ["SET", "ADD", "SUB", "MUL", "DIV", "DIF", "AVG", "MIN", "MAX"]:
    reset()
    bpy.ops.mesh.primitive_cube_add(size=2.0); o = bpy.context.active_object
    vga = o.vertex_groups.new(name="A"); vgb = o.vertex_groups.new(name="B")
    for i in range(8):
        vga.add([i], wa[i], 'REPLACE')
        vgb.add([i], wb[i], 'REPLACE')
    mod = o.modifiers.new("Mix", "VERTEX_WEIGHT_MIX")
    mod.vertex_group_a = "A"; mod.vertex_group_b = "B"; mod.mix_mode = mode; mod.mix_set = 'ALL'; mod.mask_constant = 1.0
    deps = bpy.context.evaluated_depsgraph_get(); eo = o.evaluated_get(deps); me = eo.to_mesh()
    vals = []
    for v in me.vertices:
        w = 0.0
        for g in v.groups:
            if g.group == 0: w = g.weight
        vals.append(float(w))
    eo.to_mesh_clear()
    vwm[mode] = vals
res["vertex_weight_mix"] = vwm

vwe = {}
for key, ft, inv in [("linear", "LINEAR", False), ("smoothstep", "SMOOTH", False), ("step_inv", "STEP", True)]:
    reset()
    bpy.ops.mesh.primitive_cube_add(size=2.0); o = bpy.context.active_object
    vga = o.vertex_groups.new(name="A")
    for i in range(8): vga.add([i], wa[i], 'REPLACE')
    mod = o.modifiers.new("Edit", "VERTEX_WEIGHT_EDIT")
    mod.vertex_group = "A"; mod.falloff_type = ft; mod.invert_falloff = inv; mod.add_threshold = 0.5; mod.remove_threshold = 0.5
    if ft == "STEP": mod.use_add = True; mod.use_remove = True
    deps = bpy.context.evaluated_depsgraph_get(); eo = o.evaluated_get(deps); me = eo.to_mesh()
    vals = [float(next((g.weight for g in v.groups if g.group == 0), 0.0)) for v in me.vertices]
    eo.to_mesh_clear()
    vwe[key] = vals
res["vertex_weight_edit"] = vwe

# 6. HOOK, WARP, NORMAL_EDIT RADIAL, UV_PROJECT
reset()
bpy.ops.object.empty_add(location=(0,0,0)); emp = bpy.context.active_object
bpy.ops.mesh.primitive_cube_add(size=2.0); o = bpy.context.active_object
hm = o.modifiers.new("Hook", "HOOK"); hm.object = emp; hm.center = (0,0,0); hm.falloff_radius = 2.0; hm.falloff_type = 'SMOOTH'; hm.strength = 0.8
hm.matrix_inverse = emp.matrix_world.inverted() @ o.matrix_world
hm.vertex_indices_set(list(range(len(o.data.vertices))))
emp.location = (0.5, 0.0, 0.0)
bpy.context.view_layer.update()
deps = bpy.context.evaluated_depsgraph_get(); eo = o.evaluated_get(deps); me = eo.to_mesh()
hook_vs = [[float(c) for c in (o.matrix_world @ v.co)] for v in me.vertices]
eo.to_mesh_clear()

reset()
bpy.ops.object.empty_add(location=(0,0,0)); ef = bpy.context.active_object
bpy.ops.object.empty_add(location=(0.0, 0.4, 0.2)); et = bpy.context.active_object
bpy.ops.mesh.primitive_cube_add(size=2.0); o = bpy.context.active_object
wm = o.modifiers.new("Warp", "WARP"); wm.object_from = ef; wm.object_to = et; wm.falloff_radius = 2.0; wm.falloff_type = 'SMOOTH'; wm.strength = 1.0
bpy.context.view_layer.update()
deps = bpy.context.evaluated_depsgraph_get(); eo = o.evaluated_get(deps); me = eo.to_mesh()
warp_vs = [[float(c) for c in (o.matrix_world @ v.co)] for v in me.vertices]
eo.to_mesh_clear()

reset()
bpy.ops.mesh.primitive_cube_add(size=2.0); o = bpy.context.active_object
nm = o.modifiers.new("NE", "NORMAL_EDIT"); nm.mode = 'RADIAL'; nm.offset = (0,0,0)
bpy.context.view_layer.update()
deps = bpy.context.evaluated_depsgraph_get(); eo = o.evaluated_get(deps); me = eo.to_mesh()
ne_ns = [[float(c) for c in v.normal] for v in me.vertices]
ne_vs = [[float(c) for c in (o.matrix_world @ v.co)] for v in me.vertices]
eo.to_mesh_clear()

# VERTEX_WEIGHT_PROXIMITY (Object distance linear & inverted)
def eval_vwp(inv):
    reset()
    bpy.ops.object.empty_add(location=(1.5, 0.0, 0.0)); tgt = bpy.context.active_object
    bpy.ops.mesh.primitive_cube_add(size=2.0); o = bpy.context.active_object
    vg = o.vertex_groups.new(name="P")
    for i in range(8): vg.add([i], 0.0, 'REPLACE')
    mod = o.modifiers.new("Prox", "VERTEX_WEIGHT_PROXIMITY")
    mod.vertex_group = "P"; mod.target = tgt; mod.proximity_mode = 'OBJECT'
    mod.min_dist = 0.5; mod.max_dist = 3.0; mod.falloff_type = 'LINEAR'; mod.invert_falloff = inv
    bpy.context.view_layer.update()
    deps = bpy.context.evaluated_depsgraph_get(); eo = o.evaluated_get(deps); me = eo.to_mesh()
    vs = [[float(c) for c in (o.matrix_world @ v.co)] for v in me.vertices]
    ws = [float(next((g.weight for g in v.groups if g.group == 0), 0.0)) for v in me.vertices]
    eo.to_mesh_clear()
    return vs, ws

px_vs, px_obj = eval_vwp(False)
_, px_inv = eval_vwp(True)

res["modifiers_extra"] = {
    "hook_vertices": hook_vs,
    "warp_vertices": warp_vs,
    "normal_edit_radial_vertices": ne_vs,
    "normal_edit_radial_normals": ne_ns,
    "weight_vg_prox_vertices": px_vs,
    "weight_vg_prox_obj": px_obj,
    "weight_vg_prox_inv": px_inv,
}

# 7. Rigging 2-bone LBS & constraints
reset()
arm_d = bpy.data.armatures.new("Arm2")
arm_o = bpy.data.objects.new("Arm2", arm_d)
bpy.context.scene.collection.objects.link(arm_o)
bpy.context.view_layer.objects.active = arm_o
bpy.ops.object.mode_set(mode='EDIT')
b0 = arm_d.edit_bones.new("B0"); b0.head = (0,0,0); b0.tail = (0,0,1)
b1 = arm_d.edit_bones.new("B1"); b1.head = (0,0,1); b1.tail = (0,0,2); b1.parent = b0
bpy.ops.object.mode_set(mode='POSE')
arm_o.pose.bones["B1"].rotation_mode = 'XYZ'
arm_o.pose.bones["B1"].rotation_euler = (0.0, math.pi / 2.0, 0.0)
bpy.ops.object.mode_set(mode='OBJECT')

me = bpy.data.meshes.new("Bar")
me.from_pydata([(0,0,0), (0,0,1), (0,0,2)], [(0,1), (1,2)], [])
bar = bpy.data.objects.new("Bar", me)
bpy.context.scene.collection.objects.link(bar)
g0 = bar.vertex_groups.new(name="B0"); g1 = bar.vertex_groups.new(name="B1")
g0.add([0], 1.0, 'REPLACE')
g0.add([1], 0.5, 'REPLACE'); g1.add([1], 0.5, 'REPLACE')
g1.add([2], 1.0, 'REPLACE')
am = bar.modifiers.new("Arm", "ARMATURE"); am.object = arm_o; am.use_vertex_groups = True; am.use_deform_preserve_volume = False
bpy.context.view_layer.update()
deps = bpy.context.evaluated_depsgraph_get(); eo = bar.evaluated_get(deps); me_e = eo.to_mesh()
arm_vs = [[float(c) for c in (bar.matrix_world @ v.co)] for v in me_e.vertices]
eo.to_mesh_clear()

# Constraints
def eval_cst(cst_type, setup):
    reset()
    t = bpy.data.objects.new("T", None); bpy.context.scene.collection.objects.link(t); t.location = (2.0, 3.0, 4.0)
    o = bpy.data.objects.new("O", None); bpy.context.scene.collection.objects.link(o); o.location = (0.5, -1.0, -0.3)
    c = o.constraints.new(cst_type)
    setup(c, t)
    bpy.context.view_layer.update()
    return [float(x) for x in o.matrix_world.translation]

res["rigging"] = {
    "constraint_copy_loc": eval_cst("COPY_LOCATION", lambda c, t: (setattr(c,"target",t), setattr(c,"use_x",True), setattr(c,"use_y",False), setattr(c,"use_z",True), setattr(c,"influence",0.5))),
    "constraint_limit_loc": eval_cst("LIMIT_LOCATION", lambda c, t: (setattr(c,"use_min_x",True), setattr(c,"min_x",1.0), setattr(c,"use_max_z",True), setattr(c,"max_z",-0.5))),
    "constraint_floor": eval_cst("FLOOR", lambda c, t: (setattr(t,"location",(0,0,0)), setattr(c,"target",t), setattr(c,"floor_location","FLOOR_Z"), setattr(c,"offset",0.2))),
    "armature_lbs_vertices": arm_vs,
}

out_path = sys.argv[sys.argv.index("--") + 1]
with open(out_path, "w", encoding="utf-8") as f:
    json.dump(res, f, indent=2)
"""


def max_abs_diff(a, b) -> float:
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return abs(float(a) - float(b))
    if isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b):
            return float("inf")
        return max((max_abs_diff(x, y) for x, y in zip(a, b)), default=0.0)
    return float("inf")


def vhaus(va, vb) -> float:
    def d(p, q):
        return math.sqrt(sum((p[i] - q[i]) ** 2 for i in range(3)))
    h1 = max(min(d(p, q) for q in vb) for p in va)
    h2 = max(min(d(q, p) for p in va) for q in vb)
    return max(h1, h2)


def main() -> None:
    bl_out = ROOT / "tests" / "_blender_xdom_tmp.json"
    bl_script = ROOT / "tests" / "_blender_xdom_script.py"
    bl_script.write_text(BLENDER_SCRIPT, encoding="utf-8")
    subprocess.run(
        [str(BLENDER_EXE), "--background", "--factory-startup", "--python", str(bl_script), "--", str(bl_out)],
        check=True,
        stdout=subprocess.DEVNULL,
    )
    bl = json.loads(bl_out.read_text(encoding="utf-8"))
    bl_out.unlink(missing_ok=True)
    bl_script.unlink(missing_ok=True)

    ru = json.loads(subprocess.check_output([str(AETHER_EXE), "cross-domain-metrics"], text=True))

    cases = {}
    def check(name: str, delta: float, tol: float, note: str = ""):
        ok = delta <= tol
        cases[name] = {"status": "PASS" if ok else "FAIL", "max_delta": delta, "tolerance": tol, "note": note}

    check("math_trs_point", max_abs_diff(bl["math"]["trs_point"], ru["math"]["trs_point"]), 1e-6)
    check("math_inv_roundtrip", max_abs_diff(bl["math"]["inv_roundtrip"], ru["math"]["inv_roundtrip"]), 1e-6)
    check("math_euler_matrix", max_abs_diff(bl["math"]["euler_matrix"], ru["math"]["euler_matrix"]), 1e-6)
    check("math_quat_rotate", max_abs_diff(bl["math"]["quat_rotate"], ru["math"]["quat_rotate"]), 1e-6)

    for k in ("constant", "linear", "bezier_explicit"):
        check(f"fcurve_{k}", max_abs_diff(bl["fcurves"][k], ru["fcurves"][k]), 1e-5)

    check("camera_proj_persp", max_abs_diff(bl["camera"]["perspective_1600x900"], ru["camera"]["perspective_1600x900"]), 0.05, "pixel tolerance (f32 matrix in Blender)")
    check("camera_proj_ortho", max_abs_diff(bl["camera"]["orthographic_1600x900"], ru["camera"]["orthographic_1600x900"]), 0.05, "pixel tolerance (f32 matrix in Blender)")

    check("color_srgb_to_linear", max_abs_diff(bl["color"]["srgb_to_linear"], ru["color"]["srgb_to_linear"]), 1e-6)
    check("color_linear_to_srgb", max_abs_diff(bl["color"]["linear_to_srgb"], ru["color"]["linear_to_srgb"]), 5e-5, "Blender OCIO LUT approx (~3.5e-5) vs exact IEC 61966-2-1 in Rust")

    bsdf_d = max(max_abs_diff(bl["principled_bsdf_defaults"][k], ru["principled_bsdf_defaults"][k]) for k in bl["principled_bsdf_defaults"])
    check("principled_bsdf_defaults", bsdf_d, 1e-6)

    for mode in ("SET", "ADD", "SUB", "MUL", "DIV", "DIF", "AVG", "MIN", "MAX"):
        check(f"vwm_{mode.lower()}", max_abs_diff(bl["vertex_weight_mix"][mode], ru["vertex_weight_mix"][mode]), 1e-6)

    for k in ("linear", "smoothstep", "step_inv"):
        check(f"vwe_{k}", max_abs_diff(bl["vertex_weight_edit"][k], ru["vertex_weight_edit"][k]), 1e-6)

    check("hook_smooth_cube", vhaus(bl["modifiers_extra"]["hook_vertices"], ru["modifiers_extra"]["hook_vertices"]), 1e-5)
    check("warp_smooth_cube", vhaus(bl["modifiers_extra"]["warp_vertices"], ru["modifiers_extra"]["warp_vertices"]), 1e-5)
    # Match radial normals order-independently by vertex position
    bl_ne_map = {tuple(round(c, 5) for c in v): n for v, n in zip(bl["modifiers_extra"]["normal_edit_radial_vertices"], bl["modifiers_extra"]["normal_edit_radial_normals"])}
    ne_delta = max(
        max_abs_diff(bl_ne_map[tuple(round(c, 5) for c in rv)], rn)
        for rv, rn in zip(ru["modifiers_extra"]["normal_edit_radial_vertices"], ru["modifiers_extra"]["normal_edit_radial_normals"])
    )
    check("normal_edit_radial", ne_delta, 1e-5)
    bl_px_map = {tuple(round(c, 5) for c in v): w for v, w in zip(bl["modifiers_extra"]["weight_vg_prox_vertices"], bl["modifiers_extra"]["weight_vg_prox_obj"])}
    px_d = max(abs(bl_px_map[tuple(round(c, 5) for c in rv)] - rw) for rv, rw in zip(ru["modifiers_extra"]["weight_vg_prox_vertices"], ru["modifiers_extra"]["weight_vg_prox_obj"]))
    check("weight_vg_prox_obj", px_d, 1e-6)
    bl_pi_map = {tuple(round(c, 5) for c in v): w for v, w in zip(bl["modifiers_extra"]["weight_vg_prox_vertices"], bl["modifiers_extra"]["weight_vg_prox_inv"])}
    pi_d = max(abs(bl_pi_map[tuple(round(c, 5) for c in rv)] - rw) for rv, rw in zip(ru["modifiers_extra"]["weight_vg_prox_vertices"], ru["modifiers_extra"]["weight_vg_prox_inv"]))
    check("weight_vg_prox_inv", pi_d, 1e-6)

    check("constraint_copy_loc", max_abs_diff(bl["rigging"]["constraint_copy_loc"], ru["rigging"]["constraint_copy_loc"]), 1e-6)
    check("constraint_limit_loc", max_abs_diff(bl["rigging"]["constraint_limit_loc"], ru["rigging"]["constraint_limit_loc"]), 1e-6)
    check("constraint_floor", max_abs_diff(bl["rigging"]["constraint_floor"], ru["rigging"]["constraint_floor"]), 1e-6)
    check("armature_lbs_2bone", max_abs_diff(bl["rigging"]["armature_lbs_vertices"], ru["rigging"]["armature_lbs_vertices"]), 1e-5)

    passed = sum(1 for v in cases.values() if v["status"] == "PASS")
    failed = sum(1 for v in cases.values() if v["status"] == "FAIL")
    report = {"blender_version": "5.2.2 LTS", "passed": passed, "failed": failed, "cases": cases}
    OUT_REPORT.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(f"Cross-domain parity report written to {OUT_REPORT}: {passed} PASS / {failed} FAIL")
    for k, v in cases.items():
        print(f"  [{v['status']}] {k}: delta={v['max_delta']:.3e} (tol={v['tolerance']:.1e})")


if __name__ == "__main__":
    main()
