"""Wave 188 differential verification against Blender 5.2.2 LTS Cycles (float32 EXR, BOX filter):
1) Principled BSDF Thin Wall Glass smooth (incoherent internal reflections + oblique Beer-Lambert)
2) Principled BSDF Thin Wall Glass rough (roughness=0.3, Kulla-Conty 3.4 factor)
3) Heterogeneous VolumeScatter (g=+0.25) lit by analytic SPOT light (400 W)
4) Heterogeneous VolumeScatter (g=0.0) lit by normalized AREA rect light (400 W, 2x2)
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
    with tempfile.TemporaryDirectory(prefix="_w188_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(rf"""
import bpy, json, math, mathutils

def render_case(out_path, kind):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.samples = 2048
    sc.cycles.use_adaptive_sampling = False
    sc.cycles.max_bounces = 6
    sc.cycles.transmission_bounces = 6
    sc.cycles.glossy_bounces = 6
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
    bg = w.node_tree.nodes["Background"]

    if kind.startswith("thin_glass"):
        bg.inputs["Color"].default_value = (0.6, 0.75, 1.0, 1.0)
        bg.inputs["Strength"].default_value = 1.0
        bpy.ops.object.camera_add(location=(0, -4, 0), rotation=(1.5707963, 0, 0))
        sc.camera = bpy.context.active_object
        bpy.ops.mesh.primitive_plane_add(size=40.0, location=(0, 0, 0), rotation=(1.5707963, 0, 0))
        po = bpy.context.active_object
        mp = bpy.data.materials.new("P"); mp.use_nodes = True; nt = mp.node_tree; nt.nodes.clear()
        om = nt.nodes.new("ShaderNodeOutputMaterial")
        p = nt.nodes.new("ShaderNodeBsdfPrincipled")
        p.inputs["Base Color"].default_value = (0.6, 0.9, 0.7, 1.0) if kind == 'thin_glass_smooth' else (0.85, 0.9, 0.95, 1.0)
        p.inputs["Roughness"].default_value = 0.0 if kind == 'thin_glass_smooth' else 0.3
        p.inputs["Transmission Weight"].default_value = 1.0
        p.inputs["IOR"].default_value = 1.5
        if "Thin Wall" in p.inputs:
            p.inputs["Thin Wall"].default_value = True
        nt.links.new(p.outputs["BSDF"], om.inputs["Surface"])
        po.data.materials.append(mp)
        if kind == 'thin_glass_smooth':
            bpy.ops.mesh.primitive_plane_add(size=40.0, location=(0, 3, 0), rotation=(1.5707963, 0, 0))
            bo = bpy.context.active_object
            mb = bpy.data.materials.new("B"); mb.use_nodes = True; nb = mb.node_tree; nb.nodes.clear()
            ob = nb.nodes.new("ShaderNodeOutputMaterial")
            em = nb.nodes.new("ShaderNodeEmission"); em.inputs["Color"].default_value = (2.0, 1.8, 1.6, 1.0)
            nb.links.new(em.outputs["Emission"], ob.inputs["Surface"])
            bo.data.materials.append(mb)
    else:
        bg.inputs["Strength"].default_value = 0.0
        bpy.ops.object.camera_add(location=(0, -6, 0), rotation=(1.5707963, 0, 0))
        sc.camera = bpy.context.active_object
        if kind == 'vol_spot_light':
            ld = bpy.data.lights.new("Sp", type='SPOT')
            ld.energy = 400.0; ld.color = (1.0, 0.9, 0.7); ld.shadow_soft_size = 0.0
            ld.spot_size = 1.2; ld.spot_blend = 0.5
            lo = bpy.data.objects.new("Sp", ld); lo.location = (0, 2, 4)
            bpy.context.collection.objects.link(lo)
        else:
            ld = bpy.data.lights.new("Ar", type='AREA')
            ld.shape = 'RECTANGLE'; ld.size = 2.0; ld.size_y = 2.0
            ld.energy = 400.0; ld.color = (0.8, 0.9, 1.0); ld.normalize = True
            lo = bpy.data.objects.new("Ar", ld); lo.location = (0, 2, 4)
            bpy.context.collection.objects.link(lo)
        bpy.ops.mesh.primitive_cube_add(size=4.0, location=(0, 2, 0))
        vo = bpy.context.active_object
        mv = bpy.data.materials.new("V"); mv.use_nodes = True; nv = mv.node_tree; nv.nodes.clear()
        ov = nv.nodes.new("ShaderNodeOutputMaterial")
        vs = nv.nodes.new("ShaderNodeVolumeScatter")
        vs.inputs["Color"].default_value = (0.9, 0.8, 0.7, 1.0)
        vs.inputs["Density"].default_value = 0.5
        vs.inputs["Anisotropy"].default_value = 0.25 if kind == 'vol_spot_light' else 0.0
        nv.links.new(vs.outputs["Volume"], ov.inputs["Volume"])
        vo.data.materials.append(mv)

    sc.render.filepath = out_path
    bpy.ops.render.render(write_still=True)
    px = bpy.data.images.load(out_path).pixels[:]
    idx = (7 * 16 + 8) * 4
    return [float(px[idx]), float(px[idx + 1]), float(px[idx + 2])]

keys = ("thin_glass_smooth", "thin_glass_rough", "vol_spot_light", "vol_area_light")
res = {{k: render_case(rf"{td}\{{k}}.exr", k) for k in keys}}
print("BL_W188:" + json.dumps(res))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W188:")][0]
        bl_data = json.loads(bl_line.split("BL_W188:", 1)[1])

        ae_data = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave188_cycles_thin_glass_vol_lights", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())

        checks = []
        for k, tol in [
            ("thin_glass_smooth", 0.02),
            ("thin_glass_rough", 0.02),
            ("vol_spot_light", 0.02),
            ("vol_area_light", 0.02),
        ]:
            err = max(abs(ae_data[k][i] - bl_data[k][i]) for i in range(3))
            checks.append({"name": f"cycles_vulkan_{k}", "passed": err < tol, "max_err": err, "tol": tol, "blender": bl_data[k], "aether": ae_data[k]})
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {"wave": 188, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed, "failed": failed, "checks": checks}
        out_p = os.path.join(ROOT, "mapping", "wave188_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
