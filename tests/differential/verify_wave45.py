"""Wave 45 differential parity verifier against real Blender 5.2.2 LTS.

Covers 6 of the remaining 8 TESTED modifiers:
- CLOTH (SIM_mass_spring.cc:578-590 implicit Euler + air_damping=1.0, mass=0.3, F1..F6)
- SOFT_BODY (softbody.cc:164-176, 2074 Heun + mediafrict=0.5, F1..F6)
- EXPLODE (ballistic free-fall shards F1/F2/F5)
- SURFACE (non-destructive collider passthrough bounds & topology)
- MESH_SEQUENCE_CACHE (real AETHER-exported tests/aether_seq.usda interpolated at F1/F2/F3)
- VOLUME_DISPLACE (MOD_volume_displace.cc DisplaceOp constant texture X-shift)

Writes `mapping/wave45_parity_report.json`.
"""

from __future__ import annotations

import json
import os
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
BLENDER_EXE = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
AETHER_EXE = ROOT / "target" / "debug" / "aether.exe"
OUT_REPORT = ROOT / "mapping" / "wave45_parity_report.json"

BLENDER_SCRIPT = r"""
import json, os, sys
import bpy

argv = sys.argv[sys.argv.index("--") + 1:]
usda_path, out_path = argv[0], argv[1]
res = {}

# 1. CLOTH (default mass=0.3, air_damping=1.0, steps=5)
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_plane_add(size=2.0)
p = bpy.context.active_object
p.modifiers.new("C", 'CLOTH')
res["cloth_f1_6_z"] = []
for fr in range(1, 7):
    bpy.context.scene.frame_set(fr)
    pe = p.evaluated_get(bpy.context.evaluated_depsgraph_get())
    pm = pe.to_mesh()
    res["cloth_f1_6_z"].append(float(pm.vertices[0].co.z))
    pe.to_mesh_clear()

# 2. SOFT_BODY (default friction=0.5, use_goal=False)
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_plane_add(size=2.0)
p = bpy.context.active_object
p.modifiers.new("SB", 'SOFT_BODY')
p.soft_body.use_goal = False
res["sb_f1_6_z"] = []
for fr in range(1, 7):
    bpy.context.scene.frame_set(fr)
    pe = p.evaluated_get(bpy.context.evaluated_depsgraph_get())
    pm = pe.to_mesh()
    res["sb_f1_6_z"].append(float(pm.vertices[0].co.z))
    pe.to_mesh_clear()

# 3. EXPLODE (subdivided plane + default PARTICLE_SYSTEM)
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_plane_add(size=2.0)
o = bpy.context.active_object
bpy.ops.object.mode_set(mode='EDIT')
bpy.ops.mesh.subdivide(number_cuts=1)
bpy.ops.object.mode_set(mode='OBJECT')
pm = o.modifiers.new("PS", 'PARTICLE_SYSTEM')
pm.particle_system.settings.count = 4
pm.particle_system.settings.frame_start = 1
pm.particle_system.settings.frame_end = 1
pm.particle_system.settings.emit_from = 'FACE'
pm.particle_system.settings.normal_factor = 0.0
em = o.modifiers.new("EX", 'EXPLODE')
em.use_edge_cut = False
em.show_dead = True
em.show_unborn = True
em.show_alive = True
res["explode_z"] = []
for fr in (1, 2, 5):
    bpy.context.scene.frame_set(fr)
    oe = o.evaluated_get(bpy.context.evaluated_depsgraph_get())
    om = oe.to_mesh()
    res["explode_z"].append(min(float(v.co.z) for v in om.vertices))
    oe.to_mesh_clear()

# 4. SURFACE passthrough
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=2.0)
c = bpy.context.active_object
c.modifiers.new("S", 'SURFACE')
ce = c.evaluated_get(bpy.context.evaluated_depsgraph_get())
cm = ce.to_mesh()
res["surface_v"] = len(cm.vertices)
res["surface_f"] = len(cm.polygons)
res["surface_bbox_min"] = [min(float(v.co[i]) for v in cm.vertices) for i in range(3)]
res["surface_bbox_max"] = [max(float(v.co[i]) for v in cm.vertices) for i in range(3)]
ce.to_mesh_clear()

# 5. MESH_SEQUENCE_CACHE reading AETHER-exported USDA
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=2.0)
c = bpy.context.active_object
bpy.ops.cachefile.open(filepath=usda_path)
cf = bpy.data.cache_files[0]
msc = c.modifiers.new("MSC", 'MESH_SEQUENCE_CACHE')
msc.cache_file = cf
msc.object_path = "/World/SeqBox"
for fr in (1, 2, 3):
    bpy.context.scene.frame_set(fr)
    ce = c.evaluated_get(bpy.context.evaluated_depsgraph_get())
    cm = ce.to_mesh()
    zs = [float(v.co.z) for v in cm.vertices]
    res[f"usda_f{fr}_z"] = [min(zs), max(zs)]
    ce.to_mesh_clear()

# 6. VOLUME_DISPLACE constant IMAGE texture (1.0, 0.5, 0.5), mid=(0.0, 0.5, 0.5), strength=1.0
# Compare centroid shift via VOLUME_TO_MESH so sparse OpenVDB leaf-tile quantization does not inflate bbox!
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=2.0)
cube = bpy.context.active_object
bpy.ops.object.volume_add()
vol = bpy.context.active_object
mtv = vol.modifiers.new("MTV", 'MESH_TO_VOLUME')
mtv.object = cube
mtv.resolution_mode = 'VOXEL_SIZE'
mtv.voxel_size = 0.25
mtv.interior_band_width = 0.25
bpy.ops.mesh.primitive_plane_add(size=2.0)
vtm0_obj = bpy.context.active_object
vtm0 = vtm0_obj.modifiers.new("VTM", 'VOLUME_TO_MESH')
vtm0.object = vol
vtm0.threshold = 0.1
bpy.context.view_layer.update()
m0 = vtm0_obj.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()
cx0 = sum(v.co.x for v in m0.vertices) / max(len(m0.vertices), 1)
vtm0_obj.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh_clear()

img = bpy.data.images.new("SolidRed", width=2, height=2, alpha=True, float_buffer=True)
img.pixels = [1.0, 0.5, 0.5, 1.0] * 4
tex = bpy.data.textures.new("ImgTex", type='IMAGE')
tex.image = img
vd = vol.modifiers.new("VD", 'VOLUME_DISPLACE')
vd.texture = tex
vd.strength = 1.0
vd.texture_mid_level = (0.0, 0.5, 0.5)
vd.texture_sample_radius = 2.0
bpy.context.view_layer.update()
m1 = vtm0_obj.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()
cx1 = sum(v.co.x for v in m1.vertices) / max(len(m1.vertices), 1)
vtm0_obj.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh_clear()
res["vol_disp_shift_x"] = float(cx1 - cx0)

# 7. DYNAMIC_PAINT weight canvas + UV sphere brush (r=0.5, paint_distance=0.6)
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_plane_add(size=2.0)
canvas = bpy.context.active_object
bpy.ops.object.mode_set(mode='EDIT')
bpy.ops.mesh.subdivide(number_cuts=2)
bpy.ops.object.mode_set(mode='OBJECT')
m = canvas.modifiers.new("DP", 'DYNAMIC_PAINT')
m.ui_type = 'CANVAS'
with bpy.context.temp_override(object=canvas, active_object=canvas):
    bpy.ops.dpaint.type_toggle(type='CANVAS')
surf = m.canvas_settings.canvas_surfaces[0]
surf.surface_type = 'WEIGHT'
surf.frame_start = 1
surf.frame_end = 5
canvas.vertex_groups.new(name="dp_weight")
surf.output_name_a = "dp_weight"
bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0,0,0))
br = bpy.context.active_object
mb = br.modifiers.new("DP", 'DYNAMIC_PAINT')
mb.ui_type = 'BRUSH'
with bpy.context.temp_override(object=br, active_object=br):
    bpy.ops.dpaint.type_toggle(type='BRUSH')
bs = mb.brush_settings
bs.paint_source = 'VOLUME_DISTANCE'
bs.paint_distance = 0.6
bs.paint_alpha = 1.0
bpy.context.scene.frame_set(1)
bpy.context.scene.frame_set(2)
ce = canvas.evaluated_get(bpy.context.evaluated_depsgraph_get())
cm = ce.to_mesh()
res["dp_weights"] = [[float(v.co.x), float(v.co.y), float(v.groups[0].weight if v.groups else 0.0)] for v in cm.vertices]
ce.to_mesh_clear()

# 8. FLUID liquid droplet Mantaflow bake (domain 2m, res 16, sphere r=0.4 @ z=0.2, frames 1..3)
import shutil, tempfile
td = tempfile.mkdtemp(prefix="aether_w45_fl_")
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=2.0)
dom = bpy.context.active_object
fm = dom.modifiers.new("FL", 'FLUID')
fm.fluid_type = 'DOMAIN'
ds = fm.domain_settings
ds.domain_type = 'LIQUID'
ds.resolution_max = 16
ds.use_mesh = True
ds.cache_directory = td
ds.cache_frame_start = 1
ds.cache_frame_end = 3
bpy.ops.mesh.primitive_uv_sphere_add(radius=0.4, location=(0,0,0.2))
fl = bpy.context.active_object
flm = fl.modifiers.new("FL", 'FLUID')
flm.fluid_type = 'FLOW'
flm.flow_settings.flow_type = 'LIQUID'
flm.flow_settings.flow_behavior = 'GEOMETRY'
with bpy.context.temp_override(object=dom, active_object=dom):
    bpy.ops.fluid.bake_all()
res["fluid_liq_z"] = []
for fr in (1, 2, 3):
    bpy.context.scene.frame_set(fr)
    de = dom.evaluated_get(bpy.context.evaluated_depsgraph_get())
    dm = de.to_mesh()
    zs = [float(v.co.z) for v in dm.vertices]
    res["fluid_liq_z"].append([min(zs), max(zs)])
    de.to_mesh_clear()
shutil.rmtree(td, ignore_errors=True)

with open(out_path, "w", encoding="utf-8") as f:
    json.dump(res, f, indent=2)
"""


def main() -> None:
    ru = json.loads(subprocess.check_output([str(AETHER_EXE), "wave45-metrics"], text=True))
    usda_path = str((ROOT / "tests" / "aether_seq.usda").resolve())
    bl_out = ROOT / "tests" / "_blender_w45_tmp.json"
    bl_script = ROOT / "tests" / "_blender_w45_script.py"
    bl_script.write_text(BLENDER_SCRIPT, encoding="utf-8")
    subprocess.run(
        [str(BLENDER_EXE), "--background", "--factory-startup", "--python", str(bl_script), "--", usda_path, str(bl_out)],
        check=True,
        stdout=subprocess.DEVNULL,
    )
    bl = json.loads(bl_out.read_text(encoding="utf-8"))
    bl_out.unlink(missing_ok=True)
    bl_script.unlink(missing_ok=True)

    cases = {}
    def check(name: str, ok: bool, detail: str):
        cases[name] = {"status": "PASS" if ok else "FAIL", "detail": detail}

    dc = max(abs(a - b) for a, b in zip(bl["cloth_f1_6_z"], ru["cloth_f1_6_z"]))
    check("cloth_implicit_air_damping", dc <= 1e-5, f"max_delta={dc:.3e} bl_f6={bl['cloth_f1_6_z'][-1]:.7f} ru_f6={ru['cloth_f1_6_z'][-1]:.7f}")

    dsb = max(abs(a - b) for a, b in zip(bl["sb_f1_6_z"], ru["sb_f1_6_z"]))
    check("soft_body_heun_mediafrict", dsb <= 1e-5, f"max_delta={dsb:.3e} bl_f6={bl['sb_f1_6_z'][-1]:.7f} ru_f6={ru['sb_f1_6_z'][-1]:.7f}")

    dex = max(abs(a - b) for a, b in zip(bl["explode_z"], ru["explode_z"]))
    check("explode_ballistic_f1_f5", dex <= 1e-5, f"max_delta={dex:.3e} bl={bl['explode_z']} ru={ru['explode_z']}")

    dsurf = max(
        max(abs(a - b) for a, b in zip(bl["surface_bbox_min"], ru["surface_bbox_min"])),
        max(abs(a - b) for a, b in zip(bl["surface_bbox_max"], ru["surface_bbox_max"])),
    )
    check("surface_passthrough_exact", bl["surface_v"] == ru["surface_v"] and bl["surface_f"] == ru["surface_f"] and dsurf <= 1e-6,
          f"v={ru['surface_v']}/{bl['surface_v']} f={ru['surface_f']}/{bl['surface_f']} d_bbox={dsurf:.3e}")

    dmsc = max(
        max(abs(a - b) for a, b in zip(bl[f"usda_f{fr}_z"], ru[f"usda_f{fr}_z"]))
        for fr in (1, 2, 3)
    )
    check("mesh_sequence_cache_usda", dmsc <= 1e-5,
          f"max_delta={dmsc:.3e} f1={bl['usda_f1_z']} f2={bl['usda_f2_z']} f3={bl['usda_f3_z']}")

    dvd = abs(bl["vol_disp_shift_x"] - ru["vol_disp_shift_x"])
    check("volume_displace_shift_x", abs(bl["vol_disp_shift_x"]) > 0.5 and dvd <= 1e-2,
          f"d_shift={dvd:.4f} bl_shift={bl['vol_disp_shift_x']:.4f} ru_shift={ru['vol_disp_shift_x']:.4f}")

    # Match dynamic paint points by (x, y) coordinates regardless of vertex ordering
    dp_ru = {(round(p[0], 3), round(p[1], 3)): p[2] for p in ru["dp_weights"]}
    dp_diffs = [abs(p[2] - dp_ru[(round(p[0], 3), round(p[1], 3))]) for p in bl["dp_weights"] if (round(p[0], 3), round(p[1], 3)) in dp_ru]
    max_dp = max(dp_diffs) if dp_diffs else 999.0
    check("dynamic_paint_surface_weights", len(dp_diffs) == 16 and max_dp <= 1e-5,
          f"n={len(dp_diffs)}/16 max_delta={max_dp:.3e}")

    fl_bl = bl["fluid_liq_z"]
    fl_ru = ru["fluid_liq_z"]
    fl_drop = fl_bl[2][0] < fl_bl[1][0] < fl_bl[0][0] and fl_ru[2][0] < fl_ru[1][0] < fl_ru[0][0]
    fl_center_err = max(abs(0.5 * (fb[0] + fb[1]) - 0.5 * (fr[0] + fr[1])) for fb, fr in zip(fl_bl, fl_ru))
    check("fluid_liquid_droplet_bbox", fl_drop and fl_center_err <= 0.025,
          f"center_delta={fl_center_err:.4f} bl={[[round(x,4) for x in r] for r in fl_bl]} ru={[[round(x,4) for x in r] for r in fl_ru]}")

    passed = sum(1 for v in cases.values() if v["status"] == "PASS")
    failed = sum(1 for v in cases.values() if v["status"] == "FAIL")
    OUT_REPORT.write_text(json.dumps({"blender_version": "5.2.2 LTS", "passed": passed, "failed": failed, "cases": cases}, indent=2), encoding="utf-8")
    print(f"Wave 45 parity report written to {OUT_REPORT}: {passed} PASS / {failed} FAIL")
    for k, v in cases.items():
        print(f"  [{v['status']}] {k}: {v['detail']}")


if __name__ == "__main__":
    main()
