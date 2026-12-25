"""Wave 196 differential verification against Blender 5.2.2 LTS Cycles (float32 EXR, BOX filter):
Exact RANDOM_WALK_SKIN BSSRDF (bssrdf.h:73-87 radius scaling + subsurface.h:29-67 entry bounce):
1) Thick skin slab frontlit (Subsurface IOR = 1.4, RGB radius [1.0, 0.2, 0.1])
2) Thick skin slab frontlit (Subsurface IOR = 1.8, RGB radius [1.0, 0.2, 0.1])
3) Thin skin slab backlit (0.25 m, Subsurface IOR = 1.4, Scale = 0.15)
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
    with tempfile.TemporaryDirectory(prefix="_w196_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(rf"""
import bpy, json, mathutils

def render_case(out_path, kind):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.samples = 4096
    sc.cycles.use_adaptive_sampling = False
    sc.cycles.max_bounces = 2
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
    bpy.ops.object.camera_add(location=(0, -4, 0), rotation=(1.5707963, 0, 0))
    sc.camera = bpy.context.active_object
    ld = bpy.data.lights.new("S", type='SUN'); ld.energy = 3.0; ld.angle = 0.0
    lo = bpy.data.objects.new("S", ld); bpy.context.collection.objects.link(lo)
    sdir = (0, 1, 0) if kind == 'rw_skin_backlit' else (0, -1, 0)
    lo.rotation_euler = mathutils.Vector(sdir).to_track_quat('Z', 'Y').to_euler()

    if kind == 'rw_skin_backlit':
        bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0, 0.125, 0))
        obj = bpy.context.active_object; obj.scale = (4.0, 0.25, 4.0)
    else:
        bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0, 1.0, 0))
        obj = bpy.context.active_object; obj.scale = (4.0, 2.0, 4.0)
    mp = bpy.data.materials.new("S"); mp.use_nodes = True; nt = mp.node_tree; nt.nodes.clear()
    om = nt.nodes.new("ShaderNodeOutputMaterial")
    p = nt.nodes.new("ShaderNodeBsdfPrincipled")
    p.subsurface_method = 'RANDOM_WALK_SKIN'
    p.inputs["Base Color"].default_value = (0.9, 0.6, 0.4, 1.0) if kind == 'rw_skin_backlit' else (0.85, 0.55, 0.4, 1.0)
    p.inputs["Roughness"].default_value = 0.5
    p.inputs["Specular IOR Level"].default_value = 0.0
    p.inputs["Subsurface Weight"].default_value = 1.0
    p.inputs["Subsurface Scale"].default_value = 0.15 if kind == 'rw_skin_backlit' else 0.05
    p.inputs["Subsurface Radius"].default_value = (1.0, 0.5, 0.25) if kind == 'rw_skin_backlit' else (1.0, 0.2, 0.1)
    p.inputs["Subsurface IOR"].default_value = 1.8 if kind == 'rw_skin_ior18' else 1.4
    nt.links.new(p.outputs["BSDF"], om.inputs["Surface"])
    obj.data.materials.append(mp)

    sc.render.filepath = out_path
    bpy.ops.render.render(write_still=True)
    px = bpy.data.images.load(out_path).pixels[:]
    # Average central 4x4 patch to eliminate Monte Carlo channel-selection variance
    acc = [0.0, 0.0, 0.0]
    for ry in range(6, 10):
        for rx in range(6, 10):
            idx = (ry * 16 + rx) * 4
            for c in range(3): acc[c] += float(px[idx + c])
    return [v / 16.0 for v in acc]

keys = ("rw_skin_ior14", "rw_skin_ior18", "rw_skin_backlit")
res = {{k: render_case(rf"{td}\{{k}}.exr", k) for k in keys}}
print("BL_W196:" + json.dumps(res))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W196:")][0]
        bl_data = json.loads(bl_line.split("BL_W196:", 1)[1])

        ae_data = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave196_cycles_rw_skin", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())

        checks = []
        for k, tol in [
            ("rw_skin_ior14", 0.08),
            ("rw_skin_ior18", 0.08),
            ("rw_skin_backlit", 0.06),
        ]:
            err = max(abs(ae_data[k][i] - bl_data[k][i]) for i in range(3))
            checks.append({"name": f"cycles_vulkan_{k}", "passed": err < tol, "max_err": err, "tol": tol, "blender": bl_data[k], "aether": ae_data[k]})
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {"wave": 196, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed, "failed": failed, "checks": checks}
        out_p = os.path.join(ROOT, "mapping", "wave196_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
