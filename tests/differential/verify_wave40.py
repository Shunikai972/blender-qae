"""Wave 40 differential parity verifier for `.pc2` (`MOD_meshcache_pc2.cc`) vs Blender 5.2.2 LTS."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
BLENDER_EXE = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
AETHER_EXE = ROOT / "target" / "debug" / "aether.exe"
OUT_REPORT = ROOT / "mapping" / "wave40_parity_report.json"

BLENDER_SCRIPT = r"""
import json, sys
import bpy

pc2_path = sys.argv[sys.argv.index("--") + 1]
out_path = sys.argv[sys.argv.index("--") + 2]

bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=2.0)
cu = bpy.context.active_object
mc = cu.modifiers.new("MC", "MESH_CACHE")
mc.cache_format = 'PC2'
mc.filepath = pc2_path
mc.frame_start = 1.0
mc.interpolation = 'LINEAR'
mc.forward_axis = 'POS_Y'
mc.up_axis = 'POS_Z'
bpy.context.scene.frame_set(1, subframe=0.5)
bpy.context.view_layer.update()
ev = cu.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()
with open(out_path, "w", encoding="utf-8") as f:
    json.dump({"f05_verts": [[float(v.co[k]) for k in range(3)] for v in ev.vertices]}, f)
"""


def main() -> None:
    ru = json.loads(subprocess.check_output([str(AETHER_EXE), "write-pc2-test"], text=True))
    pc2_path = str((ROOT / "tests" / "aether_cache.pc2").resolve())
    bl_out = ROOT / "tests" / "_blender_w40_tmp.json"
    bl_script = ROOT / "tests" / "_blender_w40_script.py"
    bl_script.write_text(BLENDER_SCRIPT, encoding="utf-8")
    subprocess.run([str(BLENDER_EXE), "--background", "--factory-startup", "--python", str(bl_script), "--", pc2_path, str(bl_out)], check=True, stdout=subprocess.DEVNULL)
    bl = json.loads(bl_out.read_text(encoding="utf-8"))
    bl_out.unlink(missing_ok=True)
    bl_script.unlink(missing_ok=True)

    max_d = max(
        min(max(abs(rv[k] - bv[k]) for k in range(3)) for bv in bl["f05_verts"])
        for rv in ru["f05_verts"]
    )
    ok = max_d <= 1e-5
    cases = {"pc2_mesh_cache_interp": {"status": "PASS" if ok else "FAIL", "detail": f"max_vertex_delta={max_d:.3e} bytes={ru['bytes']}"}}
    OUT_REPORT.write_text(json.dumps({"blender_version": "5.2.2 LTS", "passed": int(ok), "failed": int(not ok), "cases": cases}, indent=2), encoding="utf-8")
    print(f"Wave 40 parity report written to {OUT_REPORT}: {int(ok)} PASS / {int(not ok)} FAIL")
    for k, v in cases.items():
        print(f"  [{v['status']}] {k}: {v['detail']}")


if __name__ == "__main__":
    main()
