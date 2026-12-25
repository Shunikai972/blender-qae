"""Wave 182 differential verification against Blender 5.2.2 LTS Cycles (float32 EXR, BOX filter):
1) Uniform 3D volume single scattering (density=0.5, albedo=[0.9,0.7,0.5], Beer-Lambert self-shadow)
2) Volume attenuating bright emissive plane [2,2,2] behind box (exact extinction + in-scatter)
3) Secondary-bounce mirror reflection passing back through the sunlit volume box (volume_bounces=0)
"""
import json
import os
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"


def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w182_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(rf"""
import bpy, json, math, mathutils

def render_case(out_path, kind):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.samples = 512
    sc.cycles.max_bounces = 3
    sc.cycles.volume_bounces = 0
    sc.cycles.use_denoising = False
    sc.cycles.pixel_filter_type = 'BOX'
    sc.cycles.filter_width = 1.0
    sc.render.resolution_x = 16
    sc.render.resolution_y = 16
    sc.render.image_settings.file_format = 'OPEN_EXR'
    sc.render.image_settings.color_depth = '32'
    sc.view_settings.view_transform = 'Raw'
    w = bpy.data.worlds.new("W"); w.use_nodes = True; sc.world = w
    w.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.0
    bpy.ops.object.camera_add(location=(0, -6, 0), rotation=(1.5707963, 0, 0))
    sc.camera = bpy.context.active_object
    ld = bpy.data.lights.new("Sun", type='SUN'); ld.energy = 4.0 * math.pi; ld.angle = 0.0
    lo = bpy.data.objects.new("Sun", ld); bpy.context.collection.objects.link(lo)
    lo.rotation_euler = mathutils.Vector((0, 0, 1)).to_track_quat('Z', 'Y').to_euler()

    # Volume box [-2, 2] x [0, 4] x [-2, 2]
    bpy.ops.mesh.primitive_cube_add(size=4.0, location=(0, 2, 0))
    vo = bpy.context.active_object
    mv = bpy.data.materials.new("V"); mv.use_nodes = True; nv = mv.node_tree; nv.nodes.clear()
    ov = nv.nodes.new("ShaderNodeOutputMaterial")
    vs = nv.nodes.new("ShaderNodeVolumeScatter")
    vs.inputs["Color"].default_value = (0.9, 0.7, 0.5, 1.0)
    vs.inputs["Density"].default_value = 0.5
    vs.inputs["Anisotropy"].default_value = 0.0
    nv.links.new(vs.outputs["Volume"], ov.inputs["Volume"])
    vo.data.materials.append(mv)

    if kind == "vol_attenuates_bg":
        bpy.ops.mesh.primitive_plane_add(size=20.0, location=(0, 5, 0), rotation=(1.5707963, 0, 0))
        bo = bpy.context.active_object
        mb = bpy.data.materials.new("B"); mb.use_nodes = True; nb = mb.node_tree; nb.nodes.clear()
        ob = nb.nodes.new("ShaderNodeOutputMaterial")
        em = nb.nodes.new("ShaderNodeEmission"); em.inputs["Color"].default_value = (2.0, 2.0, 2.0, 1.0)
        nb.links.new(em.outputs["Emission"], ob.inputs["Surface"])
        bo.data.materials.append(mb)
        bo.visible_volume_scatter = False
    elif kind == "vol_mirror_bounce":
        bpy.ops.mesh.primitive_plane_add(size=20.0, location=(0, 6, 0), rotation=(1.5707963, 0, 0))
        mo = bpy.context.active_object
        mm = bpy.data.materials.new("M"); mm.use_nodes = True; nm = mm.node_tree; nm.nodes.clear()
        om = nm.nodes.new("ShaderNodeOutputMaterial")
        p = nm.nodes.new("ShaderNodeBsdfPrincipled")
        p.inputs["Base Color"].default_value = (1.0, 1.0, 1.0, 1.0)
        p.inputs["Metallic"].default_value = 1.0
        p.inputs["Roughness"].default_value = 0.0
        nm.links.new(p.outputs["BSDF"], om.inputs["Surface"])
        mo.data.materials.append(mm)

    sc.render.filepath = out_path
    bpy.ops.render.render(write_still=True)
    px = bpy.data.images.load(out_path).pixels[:]
    idx = (7 * 16 + 8) * 4
    return [float(px[idx]), float(px[idx + 1]), float(px[idx + 2])]

keys = ("vol_single_scatter", "vol_attenuates_bg", "vol_mirror_bounce")
res = {{k: render_case(rf"{td}\{{k}}.exr", k) for k in keys}}
print("BL_W182:" + json.dumps(res))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W182:")][0]
        bl_data = json.loads(bl_line.split("BL_W182:", 1)[1])

        ae_data = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave182_cycles_volume", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())

        checks = []
        for k, tol in [
            ("vol_single_scatter", 0.02),
            ("vol_attenuates_bg", 0.02),
            ("vol_mirror_bounce", 0.04),
        ]:
            err = max(abs(ae_data[k][i] - bl_data[k][i]) for i in range(3))
            checks.append({"name": f"cycles_vulkan_{k}", "passed": err < tol, "max_err": err, "tol": tol, "blender": bl_data[k], "aether": ae_data[k]})
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {"wave": 182, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed, "failed": failed, "checks": checks}
        out_p = os.path.join(ROOT, "mapping", "wave182_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
