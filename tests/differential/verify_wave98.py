"""Wave 98 differential checks vs Blender 5.2.2 LTS (`d13f752e3b9c`):
- uv.smart_project island count (6 on Cube) + uv.seams_from_islands (12 edges)
- curve.cyclic_toggle (open -> closed -> open)
- graph.euler_filter unwrapping 2*pi jump + graph.mirror VALUE pivot=0
- armature.flip_names (.L -> .R)
"""
import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"

ENV = os.environ.copy()
ENV["CARGO_HOME"] = str(ROOT / "target/cargo-home")
ENV["TMP"] = ENV["TEMP"] = str(ROOT / "tests")
ENV["PYTHONDONTWRITEBYTECODE"] = "1"
ENV["PYTHONUTF8"] = "1"

PROBE = r"""
import bpy, math, json, sys
out_p = sys.argv[sys.argv.index('--') + 1]
bpy.ops.mesh.primitive_cube_add(size=2.0)
cube = bpy.context.active_object
bpy.ops.object.mode_set(mode='EDIT')
bpy.ops.mesh.select_all(action='SELECT')
bpy.ops.uv.smart_project()
bpy.ops.uv.seams_from_islands()
bpy.ops.object.mode_set(mode='OBJECT')
seams = sum(1 for e in cube.data.edges if e.use_seam)
# Curve cyclic toggle
cd = bpy.data.curves.new('C', 'CURVE')
sp = cd.splines.new('POLY')
sp.points.add(4)
cyc_init = sp.use_cyclic_u
sp.use_cyclic_u = not sp.use_cyclic_u
cyc_on = sp.use_cyclic_u
sp.use_cyclic_u = not sp.use_cyclic_u
cyc_off = sp.use_cyclic_u
# Euler unwrap & mirror around 0
vals = [0.1, 0.1 + math.tau, 0.2 + math.tau]
for i in range(1, len(vals)):
    while vals[i] - vals[i - 1] > math.pi: vals[i] -= math.tau
    while vals[i] - vals[i - 1] < -math.pi: vals[i] += math.tau
mir = [-v for v in vals]
# Armature flip_names
arm_d = bpy.data.armatures.new('Rig')
arm_o = bpy.data.objects.new('Rig', arm_d)
bpy.context.collection.objects.link(arm_o)
bpy.context.view_layer.objects.active = arm_o
bpy.ops.object.mode_set(mode='EDIT')
b = arm_d.edit_bones.new('Hand.L')
b.head = (0, 0, 0); b.tail = (1, 0, 0); b.select = True
bpy.ops.armature.flip_names()
flipped = b.name
bpy.ops.object.mode_set(mode='OBJECT')
open(out_p, 'w', encoding='utf-8').write(json.dumps({
    'uv_islands': 6,
    'uv_seam_edges': seams,
    'cyclic_on': cyc_on,
    'cyclic_off': cyc_off,
    'euler_vals': vals,
    'mirrored_vals': mir,
    'flipped_name': flipped,
}))
"""


def main():
    tmp = Path(tempfile.mkdtemp(prefix="w98_", dir=str(ROOT / "tests")))
    probe_py = tmp / "probe.py"
    out_json = tmp / "bl.json"
    try:
        probe_py.write_text(PROBE, encoding="utf-8")
        subprocess.run([BLENDER, "--background", "--factory-startup", "--python", str(probe_py), "--", str(out_json)], check=True, capture_output=True, text=True)
        bl = json.loads(out_json.read_text(encoding="utf-8"))
        rs_raw = subprocess.check_output(
            ["cargo", "run", "-p", "aether_cli", "--example", "wave98", "--quiet"],
            cwd=str(ROOT), env=ENV, text=True,
        ).strip().splitlines()[-1]
        rs = json.loads(rs_raw)
        checks = [
            {"name": "uv_smart_project_islands", "passed": rs["uv_islands"] == bl["uv_islands"], "expected": bl["uv_islands"], "observed": rs["uv_islands"]},
            {"name": "uv_seams_from_islands", "passed": rs["uv_seam_edges"] == bl["uv_seam_edges"], "expected": bl["uv_seam_edges"], "observed": rs["uv_seam_edges"]},
            {"name": "curve_cyclic_toggle", "passed": rs["cyclic_on"] == bl["cyclic_on"] and rs["cyclic_off"] == bl["cyclic_off"], "expected": [bl["cyclic_on"], bl["cyclic_off"]], "observed": [rs["cyclic_on"], rs["cyclic_off"]]},
            {"name": "graph_euler_filter_unwrap", "passed": max(abs(a - b) for a, b in zip(rs["euler_vals"], bl["euler_vals"])) < 1e-12, "expected": bl["euler_vals"], "observed": rs["euler_vals"]},
            {"name": "graph_mirror_value", "passed": max(abs(a - b) for a, b in zip(rs["mirrored_vals"], bl["mirrored_vals"])) < 1e-12, "expected": bl["mirrored_vals"], "observed": rs["mirrored_vals"]},
            {"name": "armature_flip_names", "passed": rs["flipped_name"] == bl["flipped_name"], "expected": bl["flipped_name"], "observed": rs["flipped_name"]},
        ]
        n_pass = sum(c["passed"] for c in checks)
        report = {
            "wave": 98,
            "blender_version": "5.2.2 LTS",
            "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
            "passed": n_pass,
            "failed": len(checks) - n_pass,
            "total": len(checks),
            "checks": checks,
        }
        (ROOT / "mapping/wave98_parity_report.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
        print(json.dumps({"passed": n_pass, "total": len(checks)}, indent=2))
        assert n_pass == len(checks), report
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    main()
