"""Wave 187 differential verification against Blender 5.2.2 LTS Cycles (float32 EXR, BOX filter):
Multi-bounce VolumeScatter (`volume_bounces = 0, 1, 2`) on a bright dense cloud (`density=0.6`,
`color=[0.95, 0.9, 0.85]`, `g=0.3`), unbiased Chao weighted reservoir walk in Vulkan WGSL.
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
    with tempfile.TemporaryDirectory(prefix="_w187_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(rf"""
import bpy, json, math, mathutils

def render_case(out_path, vb):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.samples = 2048
    sc.cycles.use_adaptive_sampling = False
    sc.cycles.max_bounces = 6
    sc.cycles.volume_bounces = vb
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

    bpy.ops.mesh.primitive_cube_add(size=4.0, location=(0, 2, 0))
    vo = bpy.context.active_object
    mv = bpy.data.materials.new("V"); mv.use_nodes = True; nv = mv.node_tree; nv.nodes.clear()
    ov = nv.nodes.new("ShaderNodeOutputMaterial")
    vs = nv.nodes.new("ShaderNodeVolumeScatter")
    vs.inputs["Color"].default_value = (0.95, 0.9, 0.85, 1.0)
    vs.inputs["Density"].default_value = 0.6
    vs.inputs["Anisotropy"].default_value = 0.3
    nv.links.new(vs.outputs["Volume"], ov.inputs["Volume"])
    vo.data.materials.append(mv)

    sc.render.filepath = out_path
    bpy.ops.render.render(write_still=True)
    px = bpy.data.images.load(out_path).pixels[:]
    idx = (7 * 16 + 8) * 4
    return [float(px[idx]), float(px[idx + 1]), float(px[idx + 2])]

res = {{f"vol_bounces_{{vb}}": render_case(rf"{td}\b{{vb}}.exr", vb) for vb in (0, 1, 2)}}
print("BL_W187:" + json.dumps(res))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W187:")][0]
        bl_data = json.loads(bl_line.split("BL_W187:", 1)[1])

        ae_data = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave187_cycles_vol_mb", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())

        checks = []
        for k, tol in [
            ("vol_bounces_0", 0.02),
            ("vol_bounces_1", 0.03),
            ("vol_bounces_2", 0.04),
        ]:
            err = max(abs(ae_data[k][i] - bl_data[k][i]) for i in range(3))
            checks.append({"name": f"cycles_vulkan_{k}", "passed": err < tol, "max_err": err, "tol": tol, "blender": bl_data[k], "aether": ae_data[k]})
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {"wave": 187, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed, "failed": failed, "checks": checks}
        out_p = os.path.join(ROOT, "mapping", "wave187_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
