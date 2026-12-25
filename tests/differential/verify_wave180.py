"""Wave 180 differential verification against Blender 5.2.2 LTS Cycles (float32 EXR, BOX filter):
1) Secondary-bounce equirectangular HDRI reflection on smooth metal plane
2) Principled BSDF Subsurface IOR = 1.8 (with IOR = 1.4) RANDOM_WALK SSS cube
3) Principled BSDF Alpha = 0.4 partial shadow transmission onto matte floor
4) Colored Transparent BSDF shadow transmission onto matte floor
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
    with tempfile.TemporaryDirectory(prefix="_w180_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(rf"""
import bpy, json, math, mathutils

def render_case(out_path, kind):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.samples = 512 if kind in ('sss_ior_18', 'alpha_shadow_transmit') else 128
    sc.cycles.max_bounces = 3
    sc.cycles.transparent_max_bounces = 4
    sc.cycles.use_denoising = False
    sc.cycles.pixel_filter_type = 'BOX'
    sc.cycles.filter_width = 1.0
    sc.render.resolution_x = 16
    sc.render.resolution_y = 16
    sc.render.image_settings.file_format = 'OPEN_EXR'
    sc.render.image_settings.color_depth = '32'
    sc.view_settings.view_transform = 'Raw'
    w = bpy.data.worlds.new("W"); w.use_nodes = True; sc.world = w
    if kind == "hdri_metal_refl":
        w.node_tree.nodes.clear()
        wo = w.node_tree.nodes.new("ShaderNodeOutputWorld")
        bg = w.node_tree.nodes.new("ShaderNodeBackground"); bg.inputs["Strength"].default_value = 1.5
        te = w.node_tree.nodes.new("ShaderNodeTexEnvironment")
        eimg = bpy.data.images.new("EnvLin", width=4, height=2, alpha=True, float_buffer=True)
        vals = [
            [0.4, 0.2, 0.1, 1.0], [0.1, 0.8, 0.2, 1.0], [0.9, 0.1, 0.1, 1.0], [0.2, 0.2, 0.9, 1.0],
            [0.8, 0.6, 0.2, 1.0], [0.2, 1.2, 0.6, 1.0], [1.6, 0.3, 0.2, 1.0], [0.3, 0.5, 1.4, 1.0],
        ]
        eimg.pixels[:] = [c for px in vals for c in px]
        te.image = eimg
        w.node_tree.links.new(te.outputs["Color"], bg.inputs["Color"])
        w.node_tree.links.new(bg.outputs["Background"], wo.inputs["Surface"])
        bpy.ops.object.camera_add(location=(0, -6, 0), rotation=(1.5707963, 0, 0))
        sc.camera = bpy.context.active_object
        bpy.ops.mesh.primitive_plane_add(size=20.0, location=(0, 2, 0), rotation=(1.5707963, 0, 0))
        o = bpy.context.active_object
        m = bpy.data.materials.new("M"); m.use_nodes = True; nt = m.node_tree; nt.nodes.clear()
        out = nt.nodes.new("ShaderNodeOutputMaterial"); p = nt.nodes.new("ShaderNodeBsdfPrincipled")
        p.inputs["Base Color"].default_value = (0.9, 0.8, 0.7, 1.0)
        p.inputs["Metallic"].default_value = 1.0
        p.inputs["Roughness"].default_value = 0.0
        nt.links.new(p.outputs["BSDF"], out.inputs["Surface"]); o.data.materials.append(m)
    elif kind == "sss_ior_18":
        w.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.0
        bpy.ops.object.camera_add(location=(0, -6, 0), rotation=(1.5707963, 0, 0))
        sc.camera = bpy.context.active_object
        ld = bpy.data.lights.new("Sun", type='SUN'); ld.energy = math.pi; ld.angle = 0.0
        lo = bpy.data.objects.new("Sun", ld); bpy.context.collection.objects.link(lo)
        lo.rotation_euler = mathutils.Vector((0, -1, 0)).to_track_quat('Z', 'Y').to_euler()
        bpy.ops.mesh.primitive_cube_add(size=4.0, location=(0, 4, 0))
        o = bpy.context.active_object
        m = bpy.data.materials.new("M"); m.use_nodes = True; nt = m.node_tree; nt.nodes.clear()
        out = nt.nodes.new("ShaderNodeOutputMaterial"); p = nt.nodes.new("ShaderNodeBsdfPrincipled")
        p.inputs["Base Color"].default_value = (0.8, 0.35, 0.25, 1.0)
        p.inputs["Roughness"].default_value = 1.0
        p.inputs["Specular IOR Level"].default_value = 0.0
        p.inputs["Subsurface Weight"].default_value = 1.0
        p.inputs["Subsurface Scale"].default_value = 0.2
        p.inputs["Subsurface Radius"].default_value = (1.0, 1.0, 1.0)
        p.inputs["IOR"].default_value = 1.8
        p.subsurface_method = 'RANDOM_WALK'
        [s for s in p.inputs if s.name == "Subsurface IOR"][0].default_value = 1.8
        nt.links.new(p.outputs["BSDF"], out.inputs["Surface"]); o.data.materials.append(m)
    else:
        w.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.0
        bpy.ops.object.camera_add(location=(0, -6, 0), rotation=(1.5707963, 0, 0))
        sc.camera = bpy.context.active_object
        ld = bpy.data.lights.new("Sun", type='SUN'); ld.energy = math.pi * math.sqrt(2.0); ld.angle = 0.0
        lo = bpy.data.objects.new("Sun", ld); bpy.context.collection.objects.link(lo)
        lo.rotation_euler = mathutils.Vector((0, -1, 1)).to_track_quat('Z', 'Y').to_euler()
        bpy.ops.mesh.primitive_plane_add(size=20.0, location=(0, 4, 0), rotation=(1.5707963, 0, 0))
        f_obj = bpy.context.active_object
        mf = bpy.data.materials.new("F"); mf.use_nodes = True; nf = mf.node_tree; nf.nodes.clear()
        of = nf.nodes.new("ShaderNodeOutputMaterial"); pf = nf.nodes.new("ShaderNodeBsdfPrincipled")
        pf.inputs["Base Color"].default_value = (0.8, 0.8, 0.8, 1.0)
        pf.inputs["Roughness"].default_value = 1.0
        pf.inputs["Specular IOR Level"].default_value = 0.0
        nf.links.new(pf.outputs["BSDF"], of.inputs["Surface"]); f_obj.data.materials.append(mf)
        mesh = bpy.data.meshes.new("OccM")
        mesh.from_pydata([(-5, -3, 2), (5, -3, 2), (5, 3, 2), (-5, 3, 2)], [], [(0, 1, 2, 3)])
        occ = bpy.data.objects.new("Occ", mesh); bpy.context.collection.objects.link(occ)
        mo = bpy.data.materials.new("O"); mo.use_nodes = True; no = mo.node_tree; no.nodes.clear()
        oo = no.nodes.new("ShaderNodeOutputMaterial")
        if kind == "alpha_shadow_transmit":
            po = no.nodes.new("ShaderNodeBsdfPrincipled")
            po.inputs["Base Color"].default_value = (0.0, 0.0, 0.0, 1.0)
            po.inputs["Specular IOR Level"].default_value = 0.0
            po.inputs["Alpha"].default_value = 0.4
            no.links.new(po.outputs["BSDF"], oo.inputs["Surface"])
        else:
            tr = no.nodes.new("ShaderNodeBsdfTransparent")
            tr.inputs["Color"].default_value = (0.2, 0.8, 0.5, 1.0)
            no.links.new(tr.outputs["BSDF"], oo.inputs["Surface"])
        occ.data.materials.append(mo)
    sc.render.filepath = out_path
    bpy.ops.render.render(write_still=True)
    px = bpy.data.images.load(out_path).pixels[:]
    idx = (7 * 16 + 8) * 4
    return [float(px[idx]), float(px[idx + 1]), float(px[idx + 2])]

keys = ("hdri_metal_refl", "sss_ior_18", "alpha_shadow_transmit", "transparent_colored_shadow")
res = {{k: render_case(rf"{td}\{{k}}.exr", k) for k in keys}}
print("BL_W180:" + json.dumps(res))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                            check=True, capture_output=True, text=True)
        bl_lines = [l for l in bl.stdout.splitlines() if l.startswith("BL_W180:")]
        if not bl_lines:
            print("BLENDER STDOUT:\n", bl.stdout)
            print("BLENDER STDERR:\n", bl.stderr)
            sys.exit(2)
        bl_line = bl_lines[0]
        bl_data = json.loads(bl_line.split("BL_W180:", 1)[1])

        ae_data = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave180_cycles_alpha_ibl", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())

        checks = []
        for k, tol in [
            ("hdri_metal_refl", 0.015),
            ("sss_ior_18", 0.08),
            ("alpha_shadow_transmit", 0.005),
            ("transparent_colored_shadow", 0.005),
        ]:
            err = max(abs(ae_data[k][i] - bl_data[k][i]) for i in range(3))
            checks.append({"name": f"cycles_vulkan_{k}", "passed": err < tol, "max_err": err, "tol": tol, "blender": bl_data[k], "aether": ae_data[k]})
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {"wave": 180, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed, "failed": failed, "checks": checks}
        out_p = os.path.join(ROOT, "mapping", "wave180_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
