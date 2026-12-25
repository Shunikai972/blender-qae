"""Wave 118 differential parity vs Blender 5.2.2 LTS:
1. FBX binary BlendShape (Shape + BlendShapeChannel DeformPercent) import.
2. USDC UsdShade (UsdPreviewSurface PBR) & UsdSkel (Skeleton joints/bindTransforms/restTransforms/skinning) import.
3. Live Mantaflow OpenVDB v225 velocity grid (`Tree_vec3s_5_4_3` and `Tree_vec3s_5_4_3_HalfFloat`, ZIP).
"""
import glob
import json
import os
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"

PROBE_PY = r"""
import bpy, glob, os, shutil, sys

out_dir = sys.argv[-1]

# 1. FBX with Shape Key (BlendShape)
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=1.0)
obj = bpy.context.active_object
obj.name = "MorphCube"
bpy.ops.object.shape_key_add(from_mix=False)
bpy.ops.object.shape_key_add(from_mix=False)
kb = obj.data.shape_keys.key_blocks[-1]
kb.name = "TallTop"
kb.value = 0.65
for v in kb.data:
    if v.co.z > 0.0:
        v.co.z += 0.75
fbx_path = os.path.join(out_dir, "w118_shape.fbx")
bpy.ops.export_scene.fbx(filepath=fbx_path, use_selection=False, bake_anim=False)

# 2. USDC with Principled BSDF (UsdShade) + Armature (UsdSkel)
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=1.0)
mobj = bpy.context.active_object
mobj.name = "SkelBox"
mat = bpy.data.materials.new("GoldMat")
mat.use_nodes = True
bsdf = mat.node_tree.nodes.get("Principled BSDF")
bsdf.inputs["Base Color"].default_value = (0.9, 0.7, 0.2, 1.0)
bsdf.inputs["Metallic"].default_value = 0.85
bsdf.inputs["Roughness"].default_value = 0.25
mobj.data.materials.append(mat)
bpy.ops.object.armature_add(enter_editmode=True, location=(0, 0, 0))
arm = bpy.context.active_object
arm.name = "Rig"
b0 = arm.data.edit_bones[0]
b0.name = "Root"
b0.head = (0, 0, 0); b0.tail = (0, 0, 0.5)
b1 = arm.data.edit_bones.new("Tip")
b1.head = (0, 0, 0.5); b1.tail = (0, 0, 1.2)
b1.parent = b0
bpy.ops.object.mode_set(mode='OBJECT')
mobj.parent = arm
mod = mobj.modifiers.new("Arm", 'ARMATURE')
mod.object = arm
vg0 = mobj.vertex_groups.new(name="Root")
vg1 = mobj.vertex_groups.new(name="Tip")
for v in mobj.data.vertices:
    (vg0 if v.co.z <= 0 else vg1).add([v.index], 1.0, 'REPLACE')
usdc_path = os.path.join(out_dir, "w118_shade_skel.usdc")
bpy.ops.wm.usd_export(
    filepath=usdc_path,
    export_materials=True,
    export_armatures=True,
    export_normals=True,
    export_uvmaps=True,
)

# 3. Mantaflow OpenVDB v225 ZIP velocity grid (32-bit float & 16-bit half)
for depth, fname in [("32", "w118_vel_f32.vdb"), ("16", "w118_vel_f16.vdb")]:
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.mesh.primitive_cube_add(size=2.0, location=(0, 0, 1))
    dom = bpy.context.active_object
    bpy.ops.object.modifier_add(type='FLUID')
    dom.modifiers["Fluid"].fluid_type = 'DOMAIN'
    s = dom.modifiers["Fluid"].domain_settings
    s.domain_type = 'GAS'
    s.resolution_max = 16
    s.cache_type = 'ALL'
    s.cache_data_format = 'OPENVDB'
    s.openvdb_cache_compress_type = 'ZIP'
    s.openvdb_data_depth = depth
    cdir = os.path.join(out_dir, f"cache_{depth}")
    s.cache_directory = cdir
    s.cache_frame_start = 1
    s.cache_frame_end = 2
    bpy.ops.mesh.primitive_uv_sphere_add(radius=0.4, location=(0, 0, 0.7))
    flow = bpy.context.active_object
    bpy.ops.object.modifier_add(type='FLUID')
    flow.modifiers["Fluid"].fluid_type = 'FLOW'
    flow.modifiers["Fluid"].flow_settings.flow_type = 'SMOKE'
    flow.modifiers["Fluid"].flow_settings.flow_behavior = 'INFLOW'
    flow.modifiers["Fluid"].flow_settings.use_initial_velocity = True
    flow.modifiers["Fluid"].flow_settings.velocity_coord = (1.5, 0.5, 2.0)
    bpy.context.view_layer.objects.active = dom
    bpy.ops.fluid.bake_all()
    vdbs = sorted(glob.glob(cdir + "/**/*.vdb", recursive=True))
    shutil.copy2(vdbs[-1], os.path.join(out_dir, fname))
"""

def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    fd, probe_path = tempfile.mkstemp(prefix="_probe_w118_", suffix=".py", dir=tmp_dir)
    out_dir = tempfile.mkdtemp(prefix="_out_w118_", dir=tmp_dir)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            f.write(PROBE_PY)
        subprocess.run(
            [BLENDER, "--background", "--factory-startup", "--python", probe_path, "--", out_dir],
            capture_output=True, text=True, check=True,
        )
        fbx_p = os.path.join(out_dir, "w118_shape.fbx")
        usdc_p = os.path.join(out_dir, "w118_shade_skel.usdc")
        vdb32_p = os.path.join(out_dir, "w118_vel_f32.vdb")
        vdb16_p = os.path.join(out_dir, "w118_vel_f16.vdb")

        r32 = subprocess.run(
            ["cargo", "run", "-p", "aether_io", "--example", "wave118_io", "--quiet", "--", fbx_p, usdc_p, vdb32_p],
            cwd=ROOT, capture_output=True, text=True, check=True,
        )
        d32 = json.loads(r32.stdout.strip().splitlines()[-1])

        r16 = subprocess.run(
            ["cargo", "run", "-p", "aether_io", "--example", "wave118_io", "--quiet", "--", fbx_p, usdc_p, vdb16_p],
            cwd=ROOT, capture_output=True, text=True, check=True,
        )
        d16 = json.loads(r16.stdout.strip().splitlines()[-1])

        bs = d32["blend_shapes"][0] if d32["blend_shapes"] else None
        mat = d32["usd_materials"][0] if d32["usd_materials"] else None
        skel = d32["usd_skeletons"][0] if d32["usd_skeletons"] else None

        bs_ok = bool(bs) and bs["name"] == "TallTop" and len(bs["indexes"]) == 4 and abs(bs["deform_percent"] - 65.0) < 1e-4 and all(abs(d[2] - 0.75) < 1e-5 for d in bs["deltas"])
        mat_ok = bool(mat) and mat["name"] == "GoldMat" and abs(mat["diffuse"][0] - 0.9) < 1e-4 and abs(mat["metallic"] - 0.85) < 1e-4 and abs(mat["roughness"] - 0.25) < 1e-4
        skel_ok = bool(skel) and skel["joints"] == ["Root", "Root/Tip"] and abs(skel["bind1_z"] - 0.5) < 1e-5 and abs(skel["rest1_y"] - 0.5) < 1e-5 and skel["ji_len"] == 8 and skel["jw_len"] == 8
        v32_ok = d32["vdb"].get("decoded") is True and d32["vdb"].get("nonzero", 0) > 0
        v16_ok = d16["vdb"].get("decoded") is True and d16["vdb"].get("nonzero", 0) > 0

        cases = [
            {"name": "fbx_binary_blendshape_talltop_and_deform_percent", "observed": bs, "passed": bs_ok},
            {"name": "usdc_usdshade_principled_bsdf_goldmat", "observed": mat, "passed": mat_ok},
            {"name": "usdc_usdskel_joints_transforms_and_skin_weights", "observed": skel, "passed": skel_ok},
            {"name": "openvdb_v225_mantaflow_vec3_f32_zip", "observed": d32["vdb"], "passed": v32_ok},
            {"name": "openvdb_v225_mantaflow_vec3_f16_zip", "observed": d16["vdb"], "passed": v16_ok},
        ]
        passed = sum(1 for c in cases if c["passed"])
        report = {
            "wave": 118,
            "blender_version": "5.2.2 LTS",
            "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
            "total": len(cases),
            "passed": passed,
            "failed": len(cases) - passed,
            "cases": cases,
        }
        with open(os.path.join(ROOT, "mapping", "wave118_parity_report.json"), "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if passed == len(cases) else 1)
    finally:
        try:
            os.remove(probe_path)
        except OSError:
            pass
        shutil.rmtree(out_dir, ignore_errors=True)

if __name__ == "__main__":
    main()
