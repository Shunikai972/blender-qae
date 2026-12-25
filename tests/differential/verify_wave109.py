"""Wave 109 differential I/O test: Blender 5.2.2 LTS exports a rigged 2-bone skinned &
animated mesh to BOTH `.glb` (glTF 2.0) and binary `.fbx` (7400), and pure-Rust
`aether_io::import_glb_scene` + `aether_io::import_fbx_scene` parse skeleton hierarchy,
skin clusters/weights, inverse bind matrices, and animated rotation curves.
"""
import json
import math
import os
import shutil
import subprocess
import tempfile
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from live_blender import ROOT, live

ENV = os.environ.copy()
ENV["CARGO_HOME"] = str(ROOT / "target/cargo-home")
ENV["TMP"] = ENV["TEMP"] = str(ROOT / "tests")
ENV["PYTHONDONTWRITEBYTECODE"] = "1"
ENV["PYTHONUTF8"] = "1"


def main():
    tmp = Path(tempfile.mkdtemp(prefix="w109_", dir=str(ROOT / "tests")))
    try:
        glb_path = (tmp / "rig.glb").as_posix()
        fbx_path = (tmp / "rig.fbx").as_posix()
        meta = live(f"""
import math
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.context.scene.render.fps = 24
bpy.context.scene.frame_start = 1
bpy.context.scene.frame_end = 25

# Build 2-bone vertical armature: Root (0->1) -> Tip (1->2)
arm_data = bpy.data.armatures.new('RigData')
arm_obj = bpy.data.objects.new('HeroRig', arm_data)
bpy.context.collection.objects.link(arm_obj)
bpy.context.view_layer.objects.active = arm_obj
bpy.ops.object.mode_set(mode='EDIT')
b0 = arm_data.edit_bones.new('Root')
b0.head = (0, 0, 0); b0.tail = (0, 0, 1)
b1 = arm_data.edit_bones.new('Tip')
b1.head = (0, 0, 1); b1.tail = (0, 0, 2); b1.parent = b0
bpy.ops.object.mode_set(mode='OBJECT')

# Skinned mesh box spanning z=0..2 with smooth weights to Root & Tip
bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0, 0, 1))
bar = bpy.context.object
bar.name = 'ArmMesh'
bar.scale = (0.3, 0.3, 1.0)
bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
vg0 = bar.vertex_groups.new(name='Root')
vg1 = bar.vertex_groups.new(name='Tip')
for v in bar.data.vertices:
    t = max(0.0, min(1.0, v.co.z / 2.0))
    vg0.add([v.index], 1.0 - t, 'REPLACE')
    vg1.add([v.index], t, 'REPLACE')
bar.parent = arm_obj
mod = bar.modifiers.new('Armature', 'ARMATURE')
mod.object = arm_obj

# Keyframe Tip rotation_euler.x: 0 deg @ f1 -> 60 deg @ f25
pb = arm_obj.pose.bones['Tip']
pb.rotation_mode = 'XYZ'
pb.rotation_euler = (0.0, 0.0, 0.0)
pb.keyframe_insert('rotation_euler', frame=1)
pb.rotation_euler = (math.radians(60.0), 0.0, 0.0)
pb.keyframe_insert('rotation_euler', frame=25)

bpy.ops.export_scene.gltf(filepath='{glb_path}', export_format='GLB', export_yup=True, export_skins=True, export_animations=True)
bpy.ops.export_scene.fbx(filepath='{fbx_path}', use_selection=False, add_leaf_bones=False, bake_anim=True, bake_anim_use_all_actions=False, bake_anim_use_nla_strips=False)

print('RESULT:' + json.dumps({{
    'verts': len(bar.data.vertices),
    'bones': [b.name for b in arm_data.bones],
    'vg_sums': [sum(g.weight for g in v.groups) for v in bar.data.vertices],
}}))
""")

        raw = subprocess.check_output(
            ["cargo", "run", "-p", "aether_io", "--example", "wave109_io", "--quiet", "--", str(tmp)],
            cwd=str(ROOT), env=ENV, text=True,
        ).strip().splitlines()[-1]
        got = json.loads(raw)

        glb = got["glb"]
        fbx = got["fbx"]
        checks = []

        # GLB checks
        obj = glb["objects"][0]
        skin = glb["skins"][0]
        anim = glb["animations"][0]
        rot_ch = next((c for c in anim["channels"] if c["node_name"] == "Tip" and c["path"] == "rotation"), None)
        # 60 deg X rotation => quat = [sin(30deg), 0, 0, cos(30deg)] = [0.5, 0, 0, 0.8660254]
        q_ok = False
        q_err = 999.0
        if rot_ch and len(rot_ch["v_last"]) == 4:
            # Allow sign flip q vs -q; compare |q.x| and |q.w| against sin(30deg), cos(30deg)
            q_err = min(
                max(abs(rot_ch["v_last"][0] - 0.5), abs(rot_ch["v_last"][3] - math.cos(math.radians(30.0)))),
                max(abs(rot_ch["v_last"][0] + 0.5), abs(rot_ch["v_last"][3] + math.cos(math.radians(30.0)))),
            )
            q_ok = q_err < 1e-4

        checks.append({
            "name": "glb_skin_hierarchy_and_weights",
            "passed": (
                obj["skin_index"] == 0
                and obj["joints_len"] == obj["vertices"]
                and obj["weights_len"] == obj["vertices"]
                and abs(obj["weight_sums_min"] - 1.0) < 1e-5
                and abs(obj["weight_sums_max"] - 1.0) < 1e-5
                and set(skin["joint_names"]) == {"Root", "Tip"}
                and skin["ibm_count"] == 2
                and any(p is not None for p in skin["joint_parents"])
            ),
            "joint_names": skin["joint_names"],
            "joint_parents": skin["joint_parents"],
            "weight_sum_range": [obj["weight_sums_min"], obj["weight_sums_max"]],
        })
        checks.append({
            "name": "glb_animation_rotation_channel",
            "passed": rot_ch is not None and rot_ch["keys"] >= 2 and q_ok and abs((rot_ch["t_last"] - rot_ch["t_first"]) - 1.0) < 1e-3,
            "keys": rot_ch["keys"] if rot_ch else 0,
            "duration_sec": (rot_ch["t_last"] - rot_ch["t_first"]) if rot_ch else 0.0,
            "quat_err": q_err,
        })

        # FBX checks
        bone_map = {b["name"]: b["parent"] for b in fbx["bones"]}
        cl_map = {c["bone_name"]: c for c in fbx["clusters"]}
        rot_curves = [c for c in fbx["anim_curves"] if c["bone"] == "Tip" and "Rotation" in c["property"]]
        rx_curve = next((c for c in rot_curves if c["axis"] == "d|X"), None)
        fbx_rx_err = abs(abs(rx_curve["v_last"] - rx_curve["v_first"]) - 60.0) if rx_curve else 999.0

        checks.append({
            "name": "fbx_mesh_and_limbnode_hierarchy",
            "passed": (
                len(fbx["meshes"]) == 1
                and fbx["meshes"][0]["vertices"] == meta["verts"]
                and "Root" in bone_map and "Tip" in bone_map
                and bone_map["Tip"] == "Root"
            ),
            "bones": bone_map,
            "mesh_verts": fbx["meshes"][0]["vertices"] if fbx["meshes"] else 0,
        })
        checks.append({
            "name": "fbx_skin_clusters_and_weights",
            "passed": (
                "Root" in cl_map and "Tip" in cl_map
                and cl_map["Root"]["indexes"] > 0 and cl_map["Tip"]["indexes"] > 0
                and abs((cl_map["Root"]["weights_sum"] + cl_map["Tip"]["weights_sum"]) - meta["verts"]) < 1e-4
            ),
            "clusters": cl_map,
        })
        checks.append({
            "name": "fbx_animation_curve_tip_rot_x",
            "passed": rx_curve is not None and rx_curve["keys"] >= 2 and fbx_rx_err < 1e-2,
            "rx_curve": rx_curve,
            "deg_error": fbx_rx_err,
        })

        n_pass = sum(x["passed"] for x in checks)
        report = {
            "wave": 109,
            "blender_version": "5.2.2 LTS",
            "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
            "passed": n_pass,
            "failed": len(checks) - n_pass,
            "total": len(checks),
            "checks": checks,
        }
        (ROOT / "mapping/wave109_parity_report.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
        print(json.dumps(report, indent=2))
        assert n_pass == len(checks), f"Wave 109 failed: {n_pass}/{len(checks)}"
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    main()
