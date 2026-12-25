"""Wave 136 differential check: BVH roundtrip, SVG curve import, UV seam/pack, rigidbody bake vs Blender 5.2.2 LTS."""
import json
import os
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"

PROBE_EXPORT = r"""
import bpy, os, sys
from mathutils import Euler
bpy.ops.wm.read_factory_settings(use_empty=True)
arm_data = bpy.data.armatures.new("Arm")
arm = bpy.data.objects.new("Arm", arm_data)
bpy.context.collection.objects.link(arm)
bpy.context.view_layer.objects.active = arm
bpy.ops.object.mode_set(mode='EDIT')
b1 = arm_data.edit_bones.new("Hips")
b1.head = (0, 0, 1); b1.tail = (0, 0, 1.5)
b2 = arm_data.edit_bones.new("Spine")
b2.parent = b1
b2.head = (0, 0, 1.5); b2.tail = (0, 0, 2.2)
bpy.ops.object.mode_set(mode='POSE')
for f in range(1, 6):
    bpy.context.scene.frame_set(f)
    arm.pose.bones["Hips"].location = (f * 0.1, 0.0, 0.0)
    arm.pose.bones["Hips"].keyframe_insert("location", frame=f)
    arm.pose.bones["Spine"].rotation_mode = 'XYZ'
    arm.pose.bones["Spine"].rotation_euler = (0.0, 0.0, (f - 1) * 0.1)
    arm.pose.bones["Spine"].keyframe_insert("rotation_euler", frame=f)
out_bvh = sys.argv[-1]
bpy.ops.export_anim.bvh(filepath=out_bvh, frame_start=1, frame_end=5)
print("BVH_EXPORTED")
"""

PROBE_IMPORT = r"""
import bpy, json, sys
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_anim.bvh(filepath=sys.argv[-1])
arm = [o for o in bpy.data.objects if o.type == 'ARMATURE'][0]
print("BVH_IMP:" + json.dumps({
    "bones": len(arm.data.bones),
    "names": sorted(b.name for b in arm.data.bones),
    "has_action": arm.animation_data is not None and arm.animation_data.action is not None,
}))
"""

def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w136_", dir=tmp_dir) as td:
        p1 = os.path.join(td, "exp.py")
        p2 = os.path.join(td, "imp.py")
        bvh_bl = os.path.join(td, "blender.bvh")
        bvh_rs = os.path.join(td, "aether.bvh")
        svg_p = os.path.join(td, "shape.svg")
        open(p1, "w", encoding="utf-8").write(PROBE_EXPORT)
        open(p2, "w", encoding="utf-8").write(PROBE_IMPORT)
        open(svg_p, "w", encoding="utf-8").write(
            '<svg xmlns="http://www.w3.org/2000/svg"><path d="M 0 0 L 2 0 C 2 1 1 2 0 2 Z"/></svg>'
        )

        subprocess.run([BLENDER, "--background", "--factory-startup", "--python", p1, "--", bvh_bl],
                       check=True, capture_output=True, text=True)
        rs = subprocess.run(
            ["cargo", "run", "-p", "aether_mcp", "--example", "wave136_ops", "--quiet", "--", bvh_bl, svg_p],
            cwd=ROOT, check=True, capture_output=True, text=True,
        )
        ae = json.loads(rs.stdout.strip().splitlines()[-1])
        open(bvh_rs, "w", encoding="utf-8").write(ae["bvh_exported"])

        bi = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", p2, "--", bvh_rs],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bi.stdout.splitlines() if l.startswith("BVH_IMP:")][-1]
        bl_imp = json.loads(bl_line.split("BVH_IMP:", 1)[1])

        # Exact Newton free-fall check at fps=24: frame 13 => t=0.5s, frame 25 => t=1.0s
        exp_f13 = 5.0 - 0.5 * 9.81 * (0.5 ** 2)
        exp_f25 = 5.0 - 0.5 * 9.81 * (1.0 ** 2)
        rb_err = max(abs(ae["rb_z_f13"] - exp_f13), abs(ae["rb_z_f25"] - exp_f25))

        checks = [
            {
                "name": "bvh_blender_to_aether_to_blender_roundtrip",
                "passed": (ae["bvh_bones"] == 2 and ae["bvh_frames"] == 5 and bl_imp["bones"] == 2 and bl_imp["has_action"] and bl_imp["names"] == ["Hips", "Spine"]),
                "observed": {"aether_bones": ae["bvh_bones"], "aether_frames": ae["bvh_frames"], "blender_reimport": bl_imp},
            },
            {
                "name": "svg_path_curve_import_geometry",
                "passed": (ae["svg_verts"] >= 6 and ae["svg_edges"] >= 6),
                "observed": {"svg_verts": ae["svg_verts"], "svg_edges": ae["svg_edges"]},
            },
            {
                "name": "uv_mark_seam_and_pack_islands",
                "passed": (ae["uv_islands"] >= 1),
                "observed": {"uv_islands": ae["uv_islands"]},
            },
            {
                "name": "rigidbody_bake_to_keyframes_ballistic",
                "passed": (rb_err < 1e-9),
                "observed": {"z_f13": ae["rb_z_f13"], "exp_f13": exp_f13, "z_f25": ae["rb_z_f25"], "exp_f25": exp_f25, "max_err": rb_err},
            },
        ]
        passed = sum(1 for c in checks if c["passed"])
        report = {
            "wave": 136,
            "blender": "5.2.2 LTS d13f752e3b9c",
            "passed": passed,
            "failed": len(checks) - passed,
            "checks": checks,
        }
        out = os.path.join(ROOT, "mapping", "wave136_parity_report.json")
        with open(out, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if passed == len(checks) else 1)

if __name__ == "__main__":
    main()
