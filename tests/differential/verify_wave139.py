"""Wave 139 differential check: armature.autoside_names, pose.rotation_mode_set, font/brush/action/curves vs Blender 5.2.2 LTS."""
import json
import os
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"

PROBE = r"""
import bpy, json
bpy.ops.wm.read_factory_settings(use_empty=True)
ad = bpy.data.armatures.new("Rig")
ao = bpy.data.objects.new("Rig", ad)
bpy.context.collection.objects.link(ao)
bpy.context.view_layer.objects.active = ao
bpy.ops.object.mode_set(mode='EDIT')
b1 = ad.edit_bones.new("Arm"); b1.head = (0.5, 0, 0); b1.tail = (1.0, 0, 0); b1.select = True
b2 = ad.edit_bones.new("Leg"); b2.head = (-0.5, 0, 0); b2.tail = (-1.0, 0, 0); b2.select = True
bpy.ops.armature.autoside_names(type='XAXIS')
names = [b.name for b in ad.edit_bones]
bpy.ops.object.mode_set(mode='POSE')
for pb in ao.pose.bones:
    pb.select = True
bpy.ops.pose.rotation_mode_set(type='QUATERNION')
modes = {pb.name: pb.rotation_mode for pb in ao.pose.bones}
print("W139_BL:" + json.dumps({"bones": names, "rot_modes": modes}))
"""

def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w139_", dir=tmp_dir) as td:
        p = os.path.join(td, "p.py")
        open(p, "w", encoding="utf-8").write(PROBE)
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", p],
                            check=True, capture_output=True, text=True)
        bl_d = json.loads([l for l in bl.stdout.splitlines() if l.startswith("W139_BL:")][-1].split("W139_BL:", 1)[1])

        rs = subprocess.run(["cargo", "run", "-p", "aether_mcp", "--example", "wave139_ops", "--quiet"],
                            cwd=ROOT, check=True, capture_output=True, text=True)
        ae = json.loads(rs.stdout.strip().splitlines()[-1])

        checks = [
            {"name": "armature_autoside_names_xaxis_vs_blender",
             "passed": ae["bones"] == bl_d["bones"],
             "observed": {"aether": ae["bones"], "blender": bl_d["bones"]}},
            {"name": "pose_rotation_mode_set_quaternion",
             "passed": ae["rot_modes"] == bl_d["rot_modes"],
             "observed": {"aether": ae["rot_modes"], "blender": bl_d["rot_modes"]}},
            {"name": "action_font_brush_curves_state",
             "passed": ae["preview_range"] == [10, 120] and ae["font_text"] == "AETHER" and abs(ae["brush_size"] - 45.0) < 1e-9 and ae["cyclic"] is True,
             "observed": ae},
        ]
        passed = sum(1 for c in checks if c["passed"])
        report = {"wave": 139, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed,
                  "failed": len(checks) - passed, "checks": checks}
        out = os.path.join(ROOT, "mapping", "wave139_parity_report.json")
        with open(out, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if passed == len(checks) else 1)

if __name__ == "__main__":
    main()
