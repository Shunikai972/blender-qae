"""Wave 35 differential parity verifier against real Blender 5.2.2 LTS.

Covers:
- GREASE_PENCIL_OUTLINE (exact 8-pt cyclic capsule, radius=0.01, subdiv=0)
- GREASE_PENCIL_ENVELOPE (exact SEGMENTS mode pairs + radius factor)
- PARTICLE_INSTANCE (Cube on 4-vert Plane emitter -> 32v/24f exact)
- CLOTH (frame 1 -> 2 free-fall downward gravity check vs Blender)
- SOFT_BODY (frame 1 -> 2 free-fall downward gravity check vs Blender)
- COLLISION (repulsion clearance >= distance_min above floor vs Blender)

Writes `mapping/wave35_parity_report.json`.
"""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
BLENDER_EXE = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
AETHER_EXE = ROOT / "target" / "debug" / "aether.exe"
OUT_REPORT = ROOT / "mapping" / "wave35_parity_report.json"

BLENDER_SCRIPT = r"""
import json, sys
import bpy

OUT = sys.argv[sys.argv.index("--") + 1]
def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)

res = {}

# 1. GREASE_PENCIL_OUTLINE
reset()
gp_d = bpy.data.grease_pencils.new("GP"); gp_o = bpy.data.objects.new("GP", gp_d)
bpy.context.scene.collection.objects.link(gp_o)
mat = bpy.data.materials.new("M"); bpy.data.materials.create_gpencil_data(mat); gp_d.materials.append(mat)
lay = gp_d.layers.new("L", set_active=True); fr = lay.frames.new(1)
fr.drawing.add_strokes([3])
for i, p in enumerate([(0,0,0),(1,0,0),(2,0,0)]):
    fr.drawing.strokes[0].points[i].position = p; fr.drawing.strokes[0].points[i].radius = 0.02
bpy.ops.object.camera_add(location=(1,-5,0), rotation=(1.5708,0,0))
bpy.context.scene.camera = bpy.context.active_object
om = gp_o.modifiers.new("Out", "GREASE_PENCIL_OUTLINE"); om.thickness = 20; om.subdivision = 0
bpy.context.view_layer.update(); dr = gp_o.evaluated_get(bpy.context.evaluated_depsgraph_get()).data.layers[0].frames[0].drawing
st = dr.strokes[0]
res["gp_outline_stroke_count"] = len(dr.strokes)
res["gp_outline_cyclic"] = bool(st.cyclic)
res["gp_outline_radius"] = float(st.points[0].radius)
res["gp_outline_pts"] = [[float(p.position[k]) for k in range(3)] for p in st.points]

# 2. GREASE_PENCIL_ENVELOPE (SEGMENTS mode)
reset()
gp_d = bpy.data.grease_pencils.new("GP"); gp_o = bpy.data.objects.new("GP", gp_d)
bpy.context.scene.collection.objects.link(gp_o)
mat = bpy.data.materials.new("M"); bpy.data.materials.create_gpencil_data(mat); gp_d.materials.append(mat)
lay = gp_d.layers.new("L", set_active=True); fr = lay.frames.new(1)
fr.drawing.add_strokes([5])
for i, p in enumerate([(0,0,0),(1,0.5,0),(2,0,0),(3,-0.5,0),(4,0,0)]):
    fr.drawing.strokes[0].points[i].position = p; fr.drawing.strokes[0].points[i].radius = 0.02
em = gp_o.modifiers.new("Env", "GREASE_PENCIL_ENVELOPE"); em.mode = 'SEGMENTS'; em.spread = 2; em.thickness = 2.0
bpy.context.view_layer.update(); dr = gp_o.evaluated_get(bpy.context.evaluated_depsgraph_get()).data.layers[0].frames[0].drawing
res["gp_env_stroke_count"] = len(dr.strokes)
res["gp_env_segments"] = [[[float(p.position[k]) for k in range(3)] for p in s.points] for s in dr.strokes[1:]]
res["gp_env_radii"] = [float(s.points[0].radius) for s in dr.strokes]

# 3. PARTICLE_INSTANCE
reset()
bpy.ops.mesh.primitive_plane_add(size=2.0); em_o = bpy.context.active_object
ps = em_o.modifiers.new("PS", "PARTICLE_SYSTEM"); pset = ps.particle_system.settings
pset.count = 4; pset.emit_from = 'VERT'; pset.use_emit_random = False; pset.frame_start = 1; pset.frame_end = 1
pset.normal_factor = 0.0; pset.physics_type = 'NO'
bpy.ops.mesh.primitive_cube_add(size=0.5); inst = bpy.context.active_object
pi = inst.modifiers.new("PI", "PARTICLE_INSTANCE"); pi.object = em_o
bpy.context.view_layer.update(); ep = inst.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()
res["particle_instance_v"] = len(ep.vertices)
res["particle_instance_f"] = len(ep.polygons)

# 4. CLOTH free fall frame 1 -> 2
reset()
bpy.ops.mesh.primitive_plane_add(size=2.0); pl = bpy.context.active_object
pl.modifiers.new("Cl", "CLOTH")
bpy.context.scene.frame_set(1); bpy.context.view_layer.update()
bpy.context.scene.frame_set(2); bpy.context.view_layer.update()
ecl = pl.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()
res["cloth_f2_z"] = [float(v.co.z) for v in ecl.vertices]

# 5. SOFT_BODY free fall frame 1 -> 2
reset()
bpy.ops.mesh.primitive_plane_add(size=2.0); pl = bpy.context.active_object
sb = pl.modifiers.new("SB", "SOFT_BODY"); sb.settings.use_goal = False
bpy.context.scene.frame_set(1); bpy.context.view_layer.update()
bpy.context.scene.frame_set(2); bpy.context.view_layer.update()
esb = pl.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()
res["soft_body_f2_z"] = [float(v.co.z) for v in esb.vertices]

# 6. COLLISION repulsion above floor z=0
reset()
bpy.ops.mesh.primitive_plane_add(size=4.0, location=(0,0,0)); floor = bpy.context.active_object
floor.modifiers.new("Col", "COLLISION")
bpy.ops.mesh.primitive_plane_add(size=1.0, location=(0,0,0.02)); cloth = bpy.context.active_object
cl = cloth.modifiers.new("Cl", "CLOTH"); cl.collision_settings.distance_min = 0.05
for f in range(1, 6):
    bpy.context.scene.frame_set(f); bpy.context.view_layer.update()
ec = cloth.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()
res["collision_z_min"] = min(float(v.co.z) for v in ec.vertices)

with open(OUT, "w", encoding="utf-8") as f:
    json.dump(res, f, indent=2)
"""


def max_diff_pts(a, b) -> float:
    return max(abs(float(a[i][k]) - float(b[i][k])) for i in range(len(a)) for k in range(3))


def main() -> None:
    bl_out = ROOT / "tests" / "_blender_w35_tmp.json"
    bl_script = ROOT / "tests" / "_blender_w35_script.py"
    bl_script.write_text(BLENDER_SCRIPT, encoding="utf-8")
    subprocess.run([str(BLENDER_EXE), "--background", "--factory-startup", "--python", str(bl_script), "--", str(bl_out)], check=True, stdout=subprocess.DEVNULL)
    bl = json.loads(bl_out.read_text(encoding="utf-8"))
    bl_out.unlink(missing_ok=True)
    bl_script.unlink(missing_ok=True)

    ru = json.loads(subprocess.check_output([str(AETHER_EXE), "wave35-metrics"], text=True))

    cases = {}
    def check(name: str, ok: bool, detail: str):
        cases[name] = {"status": "PASS" if ok else "FAIL", "detail": detail}

    dp_out = max_diff_pts(bl["gp_outline_pts"], ru["gp_outline_pts"]) if len(bl["gp_outline_pts"]) == len(ru["gp_outline_pts"]) else 999.0
    dr_out = abs(bl["gp_outline_radius"] - ru["gp_outline_radius"])
    check("gp_outline_exact", bl["gp_outline_stroke_count"] == ru["gp_outline_stroke_count"] and bl["gp_outline_cyclic"] == ru["gp_outline_cyclic"] and dp_out <= 1e-5 and dr_out <= 1e-6,
          f"pts_delta={dp_out:.3e} r_delta={dr_out:.3e} n={len(bl['gp_outline_pts'])}/{len(ru['gp_outline_pts'])}")

    env_seg_d = max(max_diff_pts(bl["gp_env_segments"][i], ru["gp_env_segments"][i]) for i in range(len(bl["gp_env_segments"]))) if len(bl["gp_env_segments"]) == len(ru["gp_env_segments"]) else 999.0
    env_rad_d = max(abs(float(x) - float(y)) for x, y in zip(bl["gp_env_radii"], ru["gp_env_radii"]))
    check("gp_envelope_segments_exact", bl["gp_env_stroke_count"] == ru["gp_env_stroke_count"] and env_seg_d <= 1e-6 and env_rad_d <= 1e-6,
          f"seg_delta={env_seg_d:.3e} rad_delta={env_rad_d:.3e} strokes={bl['gp_env_stroke_count']}/{ru['gp_env_stroke_count']}")

    check("particle_instance_counts", bl["particle_instance_v"] == ru["particle_instance_v"] and bl["particle_instance_f"] == ru["particle_instance_f"],
          f"bl=({bl['particle_instance_v']}v,{bl['particle_instance_f']}f) ru=({ru['particle_instance_v']}v,{ru['particle_instance_f']}f)")

    bl_cz = sum(bl["cloth_f2_z"]) / 4.0
    ru_cz = sum(ru["cloth_f2_z"]) / 4.0
    check("cloth_gravity_step", bl_cz < 0.0 and ru_cz < 0.0 and abs(bl_cz - ru_cz) <= 0.02,
          f"bl_z={bl_cz:.6f} ru_z={ru_cz:.6f}")

    bl_sz = sum(bl["soft_body_f2_z"]) / 4.0
    ru_sz = sum(ru["soft_body_f2_z"]) / 4.0
    check("soft_body_gravity_step", bl_sz < 0.0 and ru_sz < 0.0 and abs(bl_sz - ru_sz) <= 0.02,
          f"bl_z={bl_sz:.6f} ru_z={ru_sz:.6f}")

    check("collision_floor_clearance", bl["collision_z_min"] >= 0.049 and ru["collision_z_min"] >= 0.049 and ru["collision_pushed_count"] > 0,
          f"bl_z_min={bl['collision_z_min']:.5f} ru_z_min={ru['collision_z_min']:.5f} pushed={ru['collision_pushed_count']}")

    passed = sum(1 for v in cases.values() if v["status"] == "PASS")
    failed = sum(1 for v in cases.values() if v["status"] == "FAIL")
    OUT_REPORT.write_text(json.dumps({"blender_version": "5.2.2 LTS", "passed": passed, "failed": failed, "cases": cases}, indent=2), encoding="utf-8")
    print(f"Wave 35 parity report written to {OUT_REPORT}: {passed} PASS / {failed} FAIL")
    for k, v in cases.items():
        print(f"  [{v['status']}] {k}: {v['detail']}")


if __name__ == "__main__":
    main()
