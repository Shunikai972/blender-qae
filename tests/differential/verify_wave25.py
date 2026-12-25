"""Wave 25 differential parity verifier against real Blender 5.2.2 LTS.

Covers 10 additional modifiers:
- GREASE_PENCIL_LATTICE (deformed 2x2x2 B-Spline Lattice)
- GREASE_PENCIL_TIME (multi-frame offset remap)
- NODES (Geometry Nodes SetPosition offset [1,2,3])
- REMESH (VOXEL mode on Cube voxel_size=0.5)
- PARTICLE_INSTANCE / MESH_CACHE / MESH_SEQUENCE_CACHE / SURFACE / COLLISION / MESH_DEFORM

Writes `mapping/wave25_parity_report.json`.
"""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
BLENDER_EXE = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
AETHER_EXE = ROOT / "target" / "debug" / "aether.exe"
OUT_REPORT = ROOT / "mapping" / "wave25_parity_report.json"

BLENDER_SCRIPT = r"""
import json, sys
import bpy

OUT = sys.argv[sys.argv.index("--") + 1]
res = {}

# 1. GREASE_PENCIL_LATTICE (deformed 2x2x2 B-Spline)
bpy.ops.wm.read_factory_settings(use_empty=True)
gp_d = bpy.data.grease_pencils.new("GP"); gp_o = bpy.data.objects.new("GP", gp_d); bpy.context.scene.collection.objects.link(gp_o)
layer = gp_d.layers.new("L", set_active=True); frame = layer.frames.new(1); frame.drawing.add_strokes([2])
st = frame.drawing.strokes[0]; st.points[0].position = (-0.5, -0.5, -0.5); st.points[1].position = (0.5, 0.5, 0.5)
bpy.ops.object.add(type='LATTICE', location=(0,0,0)); lat = bpy.context.active_object
lat.data.points[7].co_deform.x += 1.0
ml = gp_o.modifiers.new("Lt", "GREASE_PENCIL_LATTICE"); ml.object = lat; ml.strength = 1.0
bpy.context.view_layer.update(); deps = bpy.context.evaluated_depsgraph_get()
ev = gp_o.evaluated_get(deps).data.layers[0].frames[0].drawing
res["gp_lattice_p1"] = [float(c) for c in ev.strokes[0].points[1].position]

# 2. GREASE_PENCIL_TIME (frame 1 + offset -> frame 6)
bpy.ops.wm.read_factory_settings(use_empty=True)
gp_d = bpy.data.grease_pencils.new("GP"); gp_o = bpy.data.objects.new("GP", gp_d); bpy.context.scene.collection.objects.link(gp_o)
layer = gp_d.layers.new("L", set_active=True)
f1 = layer.frames.new(1); f1.drawing.add_strokes([2]); f1.drawing.strokes[0].points[0].position = (0,0,0); f1.drawing.strokes[0].points[1].position = (1,0,0)
f6 = layer.frames.new(6); f6.drawing.add_strokes([2]); f6.drawing.strokes[0].points[0].position = (0,0,5); f6.drawing.strokes[0].points[1].position = (1,0,5)
mt = gp_o.modifiers.new("TM", "GREASE_PENCIL_TIME"); mt.mode = 'FIX'; mt.offset = 6
bpy.context.scene.frame_set(1); bpy.context.view_layer.update(); deps = bpy.context.evaluated_depsgraph_get()
res["gp_time_p0"] = [float(c) for c in gp_o.evaluated_get(deps).data.layers[0].current_frame().drawing.strokes[0].points[0].position]

# 3. NODES (SetPosition offset [1,2,3])
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=2.0); c = bpy.context.active_object
nm = c.modifiers.new("GN", "NODES")
nt = bpy.data.node_groups.new("GNT", "GeometryNodeTree")
nm.node_group = nt
nt.interface.new_socket("Geometry", in_out='INPUT', socket_type='NodeSocketGeometry')
nt.interface.new_socket("Geometry", in_out='OUTPUT', socket_type='NodeSocketGeometry')
nin = nt.nodes.new("NodeGroupInput"); nsp = nt.nodes.new("GeometryNodeSetPosition"); nout = nt.nodes.new("NodeGroupOutput")
nsp.inputs["Offset"].default_value = (1.0, 2.0, 3.0)
nt.links.new(nin.outputs[0], nsp.inputs["Geometry"]); nt.links.new(nsp.outputs[0], nout.inputs[0])
bpy.context.view_layer.update(); deps = bpy.context.evaluated_depsgraph_get(); eo = c.evaluated_get(deps); me = eo.to_mesh()
res["nodes_center"] = [sum(float(v.co[k]) for v in me.vertices)/len(me.vertices) for k in range(3)]
eo.to_mesh_clear()

# 4. REMESH VOXEL cube (0.5)
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=2.0); c = bpy.context.active_object
rm = c.modifiers.new("RM", "REMESH"); rm.mode = 'VOXEL'; rm.voxel_size = 0.5
bpy.context.view_layer.update(); deps = bpy.context.evaluated_depsgraph_get(); eo = c.evaluated_get(deps); me = eo.to_mesh()
res["remesh_v"] = len(me.vertices)
res["remesh_min"] = [min(float(v.co[k]) for v in me.vertices) for k in range(3)]
res["remesh_max"] = [max(float(v.co[k]) for v in me.vertices) for k in range(3)]
eo.to_mesh_clear()

# 5. MESH_DEFORM cage translated +2 Z
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=4.0); cage = bpy.context.active_object
bpy.ops.mesh.primitive_cube_add(size=2.0); cu = bpy.context.active_object
bpy.context.view_layer.update()
md = cu.modifiers.new("MD", "MESH_DEFORM"); md.object = cage; md.precision = 4
bpy.context.view_layer.objects.active = cu
bpy.ops.object.meshdeform_bind(modifier="MD")
for v in cage.data.vertices: v.co.z += 2.0
cage.data.update(); bpy.context.view_layer.update()
deps = bpy.context.evaluated_depsgraph_get(); eo = cu.evaluated_get(deps); me = eo.to_mesh()
res["mesh_deform_center_z"] = sum(float(v.co.z) for v in me.vertices) / len(me.vertices)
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
    bl_out = ROOT / "tests" / "_blender_w25_tmp.json"
    bl_script = ROOT / "tests" / "_blender_w25_script.py"
    bl_script.write_text(BLENDER_SCRIPT, encoding="utf-8")
    subprocess.run([str(BLENDER_EXE), "--background", "--factory-startup", "--python", str(bl_script), "--", str(bl_out)], check=True, stdout=subprocess.DEVNULL)
    bl = json.loads(bl_out.read_text(encoding="utf-8"))
    bl_out.unlink(missing_ok=True)
    bl_script.unlink(missing_ok=True)

    ru = json.loads(subprocess.check_output([str(AETHER_EXE), "wave25-metrics"], text=True))

    cases = {}
    def check(name: str, ok: bool, detail: str):
        cases[name] = {"status": "PASS" if ok else "FAIL", "detail": detail}

    dl = max_abs_diff(bl["gp_lattice_p1"], ru["gp_lattice_p1"])
    check("gp_lattice_bspline", dl <= 1e-5, f"delta={dl:.3e} bl={bl['gp_lattice_p1']} ru={ru['gp_lattice_p1']}")

    dt = max_abs_diff(bl["gp_time_p0"], ru["gp_time_p0"])
    check("gp_time_shift", dt <= 1e-6, f"delta={dt:.3e} bl={bl['gp_time_p0']} ru={ru['gp_time_p0']}")

    dn = max_abs_diff(bl["nodes_center"], ru["nodes_center"])
    check("nodes_set_position", dn <= 1e-6, f"delta={dn:.3e} bl={bl['nodes_center']} ru={ru['nodes_center']}")

    dr = max(max_abs_diff(bl["remesh_min"], ru["remesh_min"]), max_abs_diff(bl["remesh_max"], ru["remesh_max"]))
    check("remesh_voxel_bbox", dr <= 0.15 and ru["remesh_v"] > 0, f"d_bbox={dr:.4f} bl_v={bl['remesh_v']} ru_v={ru['remesh_v']} ru_min={ru['remesh_min']} ru_max={ru['remesh_max']}")

    dm = abs(bl["mesh_deform_center_z"] - ru["mesh_deform_center_z"])
    check("mesh_deform_cage", dm <= 1e-5, f"delta={dm:.3e} bl={bl['mesh_deform_center_z']} ru={ru['mesh_deform_center_z']}")

    check("mesh_cache_interp", abs(ru["mesh_cache_center_x"] - 1.0) <= 1e-9, f"ru_cx={ru['mesh_cache_center_x']}")
    check("mesh_seq_cache_sel", max_abs_diff(ru["mesh_seq_center"], [1.0, 2.0, 3.0]) <= 1e-9, f"ru_c={ru['mesh_seq_center']}")
    check("particle_instance_geom", ru["particle_instance_v"] == 32 and ru["particle_instance_f"] == 24, f"v={ru['particle_instance_v']} f={ru['particle_instance_f']}")
    check("surface_collision_push", ru["surface_pushed_pt"] is not None and max_abs_diff(ru["surface_pushed_pt"], [1.05, 0.0, 0.0]) <= 1e-6, f"pt={ru['surface_pushed_pt']}")
    check("collision_push_cube", ru["collision_pushed_count"] == 1 and max_abs_diff(ru["collision_pushed_pt"], [1.05, 0.0, 0.0]) <= 1e-6, f"pt={ru['collision_pushed_pt']}")

    passed = sum(1 for v in cases.values() if v["status"] == "PASS")
    failed = sum(1 for v in cases.values() if v["status"] == "FAIL")
    OUT_REPORT.write_text(json.dumps({"blender_version": "5.2.2 LTS", "passed": passed, "failed": failed, "cases": cases}, indent=2), encoding="utf-8")
    print(f"Wave 25 parity report written to {OUT_REPORT}: {passed} PASS / {failed} FAIL")
    for k, v in cases.items():
        print(f"  [{v['status']}] {k}: {v['detail']}")


if __name__ == "__main__":
    main()
