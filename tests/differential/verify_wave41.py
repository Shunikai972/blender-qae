"""Wave 41 differential parity verifier against real Blender 5.2.2 LTS.

Covers:
- LAPLACIANDEFORM (3x1 grid, anchored x=-1@z=0 and x=+1@z=1 -> middle z=0.5 exact)
- PARTICLE_SYSTEM (4-vert Plane emitter, ballistic free-fall F1/F2/F5 exact)

Writes `mapping/wave41_parity_report.json`.
"""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
BLENDER_EXE = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
AETHER_EXE = ROOT / "target" / "debug" / "aether.exe"
OUT_REPORT = ROOT / "mapping" / "wave41_parity_report.json"

BLENDER_SCRIPT = r"""
import json, sys
import bpy

out_path = sys.argv[sys.argv.index("--") + 1]
res = {}

# 1. LAPLACIANDEFORM
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_grid_add(x_subdivisions=2, y_subdivisions=1, size=2.0)
gr = bpy.context.active_object
vg = gr.vertex_groups.new(name="Anchors")
pin = [v.index for v in gr.data.vertices if abs(abs(v.co.x) - 1.0) < 1e-4]
for i in pin: vg.add([i], 1.0, 'REPLACE')
ld = gr.modifiers.new("LD", "LAPLACIANDEFORM"); ld.vertex_group = "Anchors"; ld.iterations = 1
bpy.context.view_layer.update()
bpy.ops.object.laplaciandeform_bind(modifier="LD")
for v in gr.data.vertices:
    if v.co.x > 0.5: v.co.z += 1.0
bpy.context.view_layer.update()
ev = gr.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()
res["lapdeform_mid_z"] = [float(v.co.z) for v in ev.vertices if abs(v.co.x) < 1e-3]

# 2. PARTICLE_SYSTEM
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_plane_add(size=2.0); pl = bpy.context.active_object
ps = pl.modifiers.new("PS", "PARTICLE_SYSTEM"); pset = ps.particle_system.settings
pset.count = 4; pset.emit_from = 'VERT'; pset.use_emit_random = False; pset.frame_start = 1; pset.frame_end = 1
pset.normal_factor = 0.0
for f in (1, 2, 5):
    bpy.context.scene.frame_set(f); bpy.context.view_layer.update()
    evp = pl.evaluated_get(bpy.context.evaluated_depsgraph_get()).particle_systems[0]
    res[f"particles_f{f}_z"] = float(evp.particles[0].location.z)
    res["particles_count"] = len(evp.particles)

with open(out_path, "w", encoding="utf-8") as f:
    json.dump(res, f, indent=2)
"""


def main() -> None:
    bl_out = ROOT / "tests" / "_blender_w41_tmp.json"
    bl_script = ROOT / "tests" / "_blender_w41_script.py"
    bl_script.write_text(BLENDER_SCRIPT, encoding="utf-8")
    subprocess.run([str(BLENDER_EXE), "--background", "--factory-startup", "--python", str(bl_script), "--", str(bl_out)], check=True, stdout=subprocess.DEVNULL)
    bl = json.loads(bl_out.read_text(encoding="utf-8"))
    bl_out.unlink(missing_ok=True)
    bl_script.unlink(missing_ok=True)

    ru = json.loads(subprocess.check_output([str(AETHER_EXE), "wave41-metrics"], text=True))

    cases = {}
    def check(name: str, ok: bool, detail: str):
        cases[name] = {"status": "PASS" if ok else "FAIL", "detail": detail}

    dl = max(abs(b - r) for b, r in zip(bl["lapdeform_mid_z"], ru["lapdeform_mid_z"]))
    check("laplaciandeform_mid_z", dl <= 1e-5, f"max_delta={dl:.3e} bl={bl['lapdeform_mid_z']} ru={ru['lapdeform_mid_z']}")

    dp = max(abs(bl[f"particles_f{f}_z"] - ru[f"particles_f{f}_z"]) for f in (1, 2, 5))
    check("particle_system_ballistic", bl["particles_count"] == ru["particles_count"] and dp <= 1e-5,
          f"max_delta={dp:.3e} bl=({bl['particles_f1_z']:.5f},{bl['particles_f2_z']:.5f},{bl['particles_f5_z']:.5f}) ru=({ru['particles_f1_z']:.5f},{ru['particles_f2_z']:.5f},{ru['particles_f5_z']:.5f})")

    passed = sum(1 for v in cases.values() if v["status"] == "PASS")
    failed = sum(1 for v in cases.values() if v["status"] == "FAIL")
    OUT_REPORT.write_text(json.dumps({"blender_version": "5.2.2 LTS", "passed": passed, "failed": failed, "cases": cases}, indent=2), encoding="utf-8")
    print(f"Wave 41 parity report written to {OUT_REPORT}: {passed} PASS / {failed} FAIL")
    for k, v in cases.items():
        print(f"  [{v['status']}] {k}: {v['detail']}")


if __name__ == "__main__":
    main()
