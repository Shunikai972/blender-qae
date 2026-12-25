"""Wave 165 differential verification against Blender 5.2.2 LTS Cycles (float32 EXR, black world):
1) 3D thin-shell RANDOM_WALK SSS backlit 0.15m slab (Color=[0.8,0.3,0.2], IOR=1.4, Scale=0.1)
2) Principled BSDF Clearcoat dielectric GGX lobe (Base=black, Coat Weight=1.0, Coat Roughness=0.1, IOR=1.5)
3) Principled BSDF Transmission Weight=1.0, Roughness=0.0, IOR=1.5 over white [1,1,1] emitter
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
    with tempfile.TemporaryDirectory(prefix="_w165_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(rf"""
import bpy, json, mathutils

def render_case(out_path, kind):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.samples = 128
    sc.cycles.max_bounces = 6
    sc.cycles.transmission_bounces = 6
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

    if kind == "thin_sss_backlit":
        ld = bpy.data.lights.new("Sun", type='SUN'); ld.energy = 3.1415927; ld.angle = 0.0
        lo = bpy.data.objects.new("Sun", ld); bpy.context.collection.objects.link(lo)
        lo.rotation_euler = mathutils.Vector((0, 1, 0)).to_track_quat('Z', 'Y').to_euler()
        bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0, 2.075, 0))
        o = bpy.context.active_object; o.scale = (4.0, 0.15, 4.0)
        m = bpy.data.materials.new("M"); m.use_nodes = True; nt = m.node_tree; nt.nodes.clear()
        out = nt.nodes.new("ShaderNodeOutputMaterial")
        s = nt.nodes.new("ShaderNodeSubsurfaceScattering"); s.falloff = 'RANDOM_WALK'
        s.inputs["Color"].default_value = (0.8, 0.3, 0.2, 1.0)
        s.inputs["Scale"].default_value = 0.1
        s.inputs["Radius"].default_value = (1.0, 1.0, 1.0)
        s.inputs["IOR"].default_value = 1.4
        nt.links.new(s.outputs["BSSRDF"], out.inputs["Surface"])
        o.data.materials.append(m)
    elif kind == "coat_black":
        ld = bpy.data.lights.new("Sun", type='SUN'); ld.energy = 3.1415927; ld.angle = 0.0
        lo = bpy.data.objects.new("Sun", ld); bpy.context.collection.objects.link(lo)
        lo.rotation_euler = mathutils.Vector((0, -1, 0)).to_track_quat('Z', 'Y').to_euler()
        bpy.ops.mesh.primitive_plane_add(size=10.0, location=(0, 2, 0), rotation=(1.5707963, 0, 0))
        o = bpy.context.active_object
        m = bpy.data.materials.new("M"); m.use_nodes = True; nt = m.node_tree; nt.nodes.clear()
        out = nt.nodes.new("ShaderNodeOutputMaterial")
        p = nt.nodes.new("ShaderNodeBsdfPrincipled")
        p.inputs["Base Color"].default_value = (0.0, 0.0, 0.0, 1.0)
        p.inputs["Roughness"].default_value = 1.0
        p.inputs["Specular IOR Level"].default_value = 0.0
        p.inputs["Coat Weight"].default_value = 1.0
        p.inputs["Coat Roughness"].default_value = 0.25
        p.inputs["Coat IOR"].default_value = 1.5
        nt.links.new(p.outputs["BSDF"], out.inputs["Surface"])
        o.data.materials.append(m)
    else:
        bpy.ops.mesh.primitive_plane_add(size=10.0, location=(0, 4, 0), rotation=(1.5707963, 0, 0))
        bg = bpy.context.active_object
        bm = bpy.data.materials.new("Em"); bm.use_nodes = True; bnt = bm.node_tree; bnt.nodes.clear()
        bo = bnt.nodes.new("ShaderNodeOutputMaterial")
        be = bnt.nodes.new("ShaderNodeEmission"); be.inputs["Color"].default_value = (1, 1, 1, 1); be.inputs["Strength"].default_value = 1.0
        bnt.links.new(be.outputs["Emission"], bo.inputs["Surface"]); bg.data.materials.append(bm)
        bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0, 1.0, 0))
        o = bpy.context.active_object; o.scale = (4.0, 2.0, 4.0)
        m = bpy.data.materials.new("T"); m.use_nodes = True; nt = m.node_tree; nt.nodes.clear()
        out = nt.nodes.new("ShaderNodeOutputMaterial")
        p = nt.nodes.new("ShaderNodeBsdfPrincipled")
        p.inputs["Base Color"].default_value = (1, 1, 1, 1)
        p.inputs["Roughness"].default_value = 0.0
        p.inputs["Transmission Weight"].default_value = 1.0
        p.inputs["IOR"].default_value = 1.5
        nt.links.new(p.outputs["BSDF"], out.inputs["Surface"]); o.data.materials.append(m)

    sc.render.filepath = out_path
    bpy.ops.render.render(write_still=True)
    px = bpy.data.images.load(out_path).pixels[:]
    idx = (8 * 16 + 8) * 4
    return [float(px[idx]), float(px[idx + 1]), float(px[idx + 2])]

res = {{k: render_case(rf"{td}\{{k}}.exr", k) for k in ("thin_sss_backlit", "coat_black", "transmission")}}
print("BL_W165:" + json.dumps(res))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W165:")][0]
        bl_data = json.loads(bl_line.split("BL_W165:", 1)[1])

        ae_data = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave165_cycles_coat_sss", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())

        checks = []
        for k, tol in [("thin_sss_backlit", 0.12), ("coat_black", 0.05), ("transmission", 0.08)]:
            err = max(abs(ae_data[k][i] - bl_data[k][i]) for i in range(3))
            checks.append({"name": f"cycles_vulkan_{k}", "passed": err < tol, "max_err": err, "tol": tol, "blender": bl_data[k], "aether": ae_data[k]})
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {"wave": 165, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed, "failed": failed, "checks": checks}
        out_p = os.path.join(ROOT, "mapping", "wave165_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
