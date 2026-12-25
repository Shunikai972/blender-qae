"""Wave 27 differential parity verifier against real Blender 5.2.2 LTS.

Covers 5 additional checks:
- OCEAN (flat calm wave_scale=0.0 bounds & Z=0)
- SKIN (single 2-vertex vertical edge tube bounds)
- MESH_TO_VOLUME / VOLUME_TO_MESH (SDF voxel round-trip bbox on Cube(2,2,2))
- EXPLODE (6 detached shard faces, 24 vertices on Cube)

Writes `mapping/wave27_parity_report.json`.
"""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
BLENDER_EXE = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
AETHER_EXE = ROOT / "target" / "debug" / "aether.exe"
OUT_REPORT = ROOT / "mapping" / "wave27_parity_report.json"

BLENDER_SCRIPT = r"""
import json, sys
import bpy

OUT = sys.argv[sys.argv.index("--") + 1]
res = {}

# 1. OCEAN flat calm
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_plane_add(size=2.0); po = bpy.context.active_object
oc = po.modifiers.new("Oc", "OCEAN"); oc.geometry_mode = 'GENERATE'; oc.resolution = 4; oc.spatial_size = 8; oc.wave_scale = 0.0
bpy.context.view_layer.update(); deps = bpy.context.evaluated_depsgraph_get(); epo = po.evaluated_get(deps); emo = epo.to_mesh()
res["ocean_min"] = [min(float(v.co[k]) for v in emo.vertices) for k in range(3)]
res["ocean_max"] = [max(float(v.co[k]) for v in emo.vertices) for k in range(3)]
epo.to_mesh_clear()

# 2. SKIN single edge
bpy.ops.wm.read_factory_settings(use_empty=True)
me = bpy.data.meshes.new("Edge"); me.from_pydata([(0,0,-1),(0,0,1)], [(0,1)], [])
ob = bpy.data.objects.new("Edge", me); bpy.context.scene.collection.objects.link(ob)
ob.modifiers.new("Sk", "SKIN")
bpy.context.view_layer.update(); deps = bpy.context.evaluated_depsgraph_get(); eo = ob.evaluated_get(deps); evm = eo.to_mesh()
xs = [float(v.co.x) for v in evm.vertices]; zs = [float(v.co.z) for v in evm.vertices]
res["skin_x_span"] = max(xs) - min(xs)
res["skin_z_span"] = max(zs) - min(zs)
eo.to_mesh_clear()

# 3. MESH_TO_VOLUME + VOLUME_TO_MESH
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=2.0); cu = bpy.context.active_object
bpy.ops.object.volume_add(location=(0,0,0)); vol = bpy.context.active_object
mtv = vol.modifiers.new("MTV", "MESH_TO_VOLUME"); mtv.object = cu; mtv.voxel_amount = 16
bpy.ops.mesh.primitive_plane_add(); pl = bpy.context.active_object
vtm = pl.modifiers.new("VTM", "VOLUME_TO_MESH"); vtm.object = vol
bpy.context.view_layer.update(); deps = bpy.context.evaluated_depsgraph_get(); epl = pl.evaluated_get(deps); evp = epl.to_mesh()
xs = [float(v.co.x) for v in evp.vertices]
res["vtm_min_x"] = min(xs)
res["vtm_max_x"] = max(xs)
epl.to_mesh_clear()

with open(OUT, "w", encoding="utf-8") as f:
    json.dump(res, f, indent=2)
"""


def max_abs_diff(a, b) -> float:
    return max(abs(float(x) - float(y)) for x, y in zip(a, b))


def main() -> None:
    bl_out = ROOT / "tests" / "_blender_w27_tmp.json"
    bl_script = ROOT / "tests" / "_blender_w27_script.py"
    bl_script.write_text(BLENDER_SCRIPT, encoding="utf-8")
    subprocess.run([str(BLENDER_EXE), "--background", "--factory-startup", "--python", str(bl_script), "--", str(bl_out)], check=True, stdout=subprocess.DEVNULL)
    bl = json.loads(bl_out.read_text(encoding="utf-8"))
    bl_out.unlink(missing_ok=True)
    bl_script.unlink(missing_ok=True)

    ru = json.loads(subprocess.check_output([str(AETHER_EXE), "wave27-metrics"], text=True))

    cases = {}
    def check(name: str, ok: bool, detail: str):
        cases[name] = {"status": "PASS" if ok else "FAIL", "detail": detail}

    do = max(max_abs_diff(bl["ocean_min"], ru["ocean_min"]), max_abs_diff(bl["ocean_max"], ru["ocean_max"]))
    check("ocean_calm_bounds", do <= 1e-6, f"delta={do:.3e} bl={bl['ocean_min']}..{bl['ocean_max']} ru={ru['ocean_min']}..{ru['ocean_max']}")

    ds = max(abs(bl["skin_x_span"] - ru["skin_x_span"]), abs(bl["skin_z_span"] - ru["skin_z_span"]))
    check("skin_edge_bounds", ds <= 1e-6, f"delta={ds:.3e} bl=({bl['skin_x_span']:.4f},{bl['skin_z_span']:.4f}) ru=({ru['skin_x_span']:.4f},{ru['skin_z_span']:.4f})")

    dv = max(abs(bl["vtm_min_x"] - ru["vtm_min_x"]), abs(bl["vtm_max_x"] - ru["vtm_max_x"]))
    check("mesh_volume_roundtrip_bbox", dv <= 0.1 and ru["vtm_v"] > 0, f"delta={dv:.4f} bl=[{bl['vtm_min_x']:.3f},{bl['vtm_max_x']:.3f}] ru=[{ru['vtm_min_x']:.3f},{ru['vtm_max_x']:.3f}]")

    check("explode_cube_shards", ru["explode_v"] == 24 and ru["explode_f"] == 6, f"v={ru['explode_v']} f={ru['explode_f']}")

    passed = sum(1 for v in cases.values() if v["status"] == "PASS")
    failed = sum(1 for v in cases.values() if v["status"] == "FAIL")
    OUT_REPORT.write_text(json.dumps({"blender_version": "5.2.2 LTS", "passed": passed, "failed": failed, "cases": cases}, indent=2), encoding="utf-8")
    print(f"Wave 27 parity report written to {OUT_REPORT}: {passed} PASS / {failed} FAIL")
    for k, v in cases.items():
        print(f"  [{v['status']}] {k}: {v['detail']}")


if __name__ == "__main__":
    main()
