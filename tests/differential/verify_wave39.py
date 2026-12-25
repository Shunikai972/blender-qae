"""Wave 39 differential parity verifier for `.mdd` (`MOD_meshcache_mdd.cc`) & `MESH_CACHE`."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
BLENDER_EXE = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
AETHER_EXE = ROOT / "target" / "debug" / "aether.exe"
OUT_REPORT = ROOT / "mapping" / "wave39_parity_report.json"

BLENDER_SCRIPT = r"""
import json, sys
import bpy

mdd_path = sys.argv[sys.argv.index("--") + 1]
out_path = sys.argv[sys.argv.index("--") + 2]

bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=2.0)
cu = bpy.context.active_object
mc = cu.modifiers.new("MC", "MESH_CACHE")
mc.cache_format = 'MDD'
mc.filepath = mdd_path
mc.frame_start = 1.0
mc.interpolation = 'LINEAR'
mc.forward_axis = 'POS_Y'
mc.up_axis = 'POS_Z'
bpy.context.scene.frame_set(1, subframe=0.5)
bpy.context.view_layer.update()
deps = bpy.context.evaluated_depsgraph_get()
ev = cu.evaluated_get(deps).to_mesh()
pts = [[float(v.co[k]) for k in range(3)] for v in ev.vertices]
with open(out_path, "w", encoding="utf-8") as f:
    json.dump({"f05_verts": pts}, f)
"""


def main() -> None:
    ru = json.loads(subprocess.check_output([str(AETHER_EXE), "write-mdd-test"], text=True))
    mdd_path = str((ROOT / "tests" / "aether_cache.mdd").resolve())
    bl_out = ROOT / "tests" / "_blender_w39_tmp.json"
    bl_script = ROOT / "tests" / "_blender_w39_script.py"
    bl_script.write_text(BLENDER_SCRIPT, encoding="utf-8")
    subprocess.run([str(BLENDER_EXE), "--background", "--factory-startup", "--python", str(bl_script), "--", mdd_path, str(bl_out)], check=True, stdout=subprocess.DEVNULL)
    bl = json.loads(bl_out.read_text(encoding="utf-8"))
    bl_out.unlink(missing_ok=True)
    bl_script.unlink(missing_ok=True)

    # Compare vertex sets independent of corner ordering
    max_d = 0.0
    for rv in ru["f05_verts"]:
        best = min(max(abs(rv[k] - bv[k]) for k in range(3)) for bv in bl["f05_verts"])
        max_d = max(max_d, best)

    ok = max_d <= 1e-5
    cases = {
        "mdd_mesh_cache_interp": {
            "status": "PASS" if ok else "FAIL",
            "detail": f"max_vertex_delta={max_d:.3e} bytes={ru['bytes']} bl_v0={bl['f05_verts'][0]}",
        }
    }
    passed = 1 if ok else 0
    failed = 0 if ok else 1
    OUT_REPORT.write_text(json.dumps({"blender_version": "5.2.2 LTS", "passed": passed, "failed": failed, "cases": cases}, indent=2), encoding="utf-8")
    print(f"Wave 39 parity report written to {OUT_REPORT}: {passed} PASS / {failed} FAIL")
    for k, v in cases.items():
        print(f"  [{v['status']}] {k}: {v['detail']}")


if __name__ == "__main__":
    main()
