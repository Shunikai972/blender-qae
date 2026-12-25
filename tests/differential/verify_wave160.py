"""Wave 160 differential verification against Blender 5.2.2 LTS Cycles (float32 EXR, black world):
1) AddShader(Emission([0.4, 0.2, 0.1]), Emission([0.1, 0.5, 0.2])) => [0.5, 0.7, 0.3]
2) Zero-strength Emission => [0.0, 0.0, 0.0]
3) BsdfTranslucent([0.8, 0.4, 0.2]) backlit by large white Emission [1, 1, 1]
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
    with tempfile.TemporaryDirectory(prefix="_w160_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(rf"""
import bpy, json

def render_case(out_path, kind):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.samples = 128
    sc.cycles.max_bounces = 4
    sc.cycles.use_denoising = False
    sc.render.resolution_x = 16
    sc.render.resolution_y = 16
    sc.render.resolution_percentage = 100
    sc.render.image_settings.file_format = 'OPEN_EXR'
    sc.render.image_settings.color_depth = '32'
    sc.view_settings.view_transform = 'Raw'
    w = bpy.data.worlds.new("W")
    w.use_nodes = True
    sc.world = w
    w.node_tree.nodes["Background"].inputs["Color"].default_value = (0, 0, 0, 1)
    w.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.0
    bpy.ops.object.camera_add(location=(0, -6, 0), rotation=(1.5707963, 0, 0))
    cam = bpy.context.active_object
    cam.data.lens = 50
    sc.camera = cam

    if kind == "translucent":
        bpy.ops.mesh.primitive_plane_add(size=12, location=(0, 4, 0), rotation=(1.5707963, 0, 0))
        em_obj = bpy.context.active_object
        em_mat = bpy.data.materials.new("Em")
        em_mat.use_nodes = True
        ent = em_mat.node_tree; ent.nodes.clear()
        eo = ent.nodes.new("ShaderNodeOutputMaterial")
        ee = ent.nodes.new("ShaderNodeEmission")
        ee.inputs["Color"].default_value = (1, 1, 1, 1)
        ee.inputs["Strength"].default_value = 1.0
        ent.links.new(ee.outputs["Emission"], eo.inputs["Surface"])
        em_obj.data.materials.append(em_mat)

        bpy.ops.mesh.primitive_plane_add(size=4, location=(0, 0, 0), rotation=(1.5707963, 0, 0))
        card = bpy.context.active_object
        cm = bpy.data.materials.new("Trl")
        cm.use_nodes = True
        cnt = cm.node_tree; cnt.nodes.clear()
        co = cnt.nodes.new("ShaderNodeOutputMaterial")
        tr = cnt.nodes.new("ShaderNodeBsdfTranslucent")
        tr.inputs["Color"].default_value = (0.8, 0.4, 0.2, 1.0)
        cnt.links.new(tr.outputs["BSDF"], co.inputs["Surface"])
        card.data.materials.append(cm)
    else:
        bpy.ops.mesh.primitive_plane_add(size=10, location=(0, 2, 0), rotation=(1.5707963, 0, 0))
        p = bpy.context.active_object
        m = bpy.data.materials.new("M")
        m.use_nodes = True
        nt = m.node_tree; nt.nodes.clear()
        out = nt.nodes.new("ShaderNodeOutputMaterial")
        if kind == "add_em":
            e1 = nt.nodes.new("ShaderNodeEmission")
            e1.inputs["Color"].default_value = (0.4, 0.2, 0.1, 1.0)
            e1.inputs["Strength"].default_value = 1.0
            e2 = nt.nodes.new("ShaderNodeEmission")
            e2.inputs["Color"].default_value = (0.1, 0.5, 0.2, 1.0)
            e2.inputs["Strength"].default_value = 1.0
            ad = nt.nodes.new("ShaderNodeAddShader")
            nt.links.new(e1.outputs["Emission"], ad.inputs[0])
            nt.links.new(e2.outputs["Emission"], ad.inputs[1])
            nt.links.new(ad.outputs["Shader"], out.inputs["Surface"])
        else:
            e = nt.nodes.new("ShaderNodeEmission")
            e.inputs["Color"].default_value = (1.0, 0.5, 0.2, 1.0)
            e.inputs["Strength"].default_value = 0.0
            nt.links.new(e.outputs["Emission"], out.inputs["Surface"])
        p.data.materials.append(m)

    sc.render.filepath = out_path
    bpy.ops.render.render(write_still=True)
    img = bpy.data.images.load(out_path)
    px = img.pixels[:]
    idx = (8 * 16 + 8) * 4
    return [float(px[idx]), float(px[idx + 1]), float(px[idx + 2])]

res = {{
    "add_em": render_case(r"{os.path.join(td, 'a.exr')}", "add_em"),
    "zero_em": render_case(r"{os.path.join(td, 'z.exr')}", "zero_em"),
    "translucent": render_case(r"{os.path.join(td, 't.exr')}", "translucent"),
}}
print("BL_W160:" + json.dumps(res))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W160:")][0]
        bl_data = json.loads(bl_line.split("BL_W160:", 1)[1])

        ae_data = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave160_cycles_add", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())

        checks = []
        for name, tol in [("add_em", 0.08), ("zero_em", 1e-6), ("translucent", 0.12)]:
            err = max(abs(ae_data[name][k] - bl_data[name][k]) for k in range(3))
            checks.append({"name": f"cycles_vulkan_{name}", "passed": err < tol, "max_err": err, "tol": tol, "blender": bl_data[name], "aether": ae_data[name]})
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {"wave": 160, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed, "failed": failed, "checks": checks}
        out_p = os.path.join(ROOT, "mapping", "wave160_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
