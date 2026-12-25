"""Wave 137 differential check: exact Cycles 5.2.2 LTS utility/shader nodes (Blackbody, Wavelength, HSV, Fresnel, LayerWeight, Mix, ColorRamp, Separate/CombineColor) + extended BSDF sanity."""
import json
import os
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"

PROBE = r"""
import bpy, json, os, sys
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
scene.render.engine = 'CYCLES'
scene.cycles.device = 'CPU'
scene.cycles.samples = 1
scene.cycles.use_denoising = False
scene.render.resolution_x = 8
scene.render.resolution_y = 8
scene.view_settings.view_transform = 'Raw'
bpy.ops.mesh.primitive_plane_add(size=2.0, location=(0, 0, 0))
plane = bpy.context.active_object
cam_d = bpy.data.cameras.new("C")
cam = bpy.data.objects.new("C", cam_d)
bpy.context.collection.objects.link(cam)
cam.location = (0, 0, 2.5)
scene.camera = cam
out_exr = os.path.join(sys.argv[-1], "p.exr")
scene.render.image_settings.file_format = 'OPEN_EXR'
scene.render.image_settings.color_depth = '32'
scene.render.image_settings.exr_codec = 'NONE'
scene.render.filepath = out_exr

def eval_mat(build_fn):
    m = bpy.data.materials.new("M")
    m.use_nodes = True
    nt = m.node_tree
    nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    em = nt.nodes.new("ShaderNodeEmission")
    nt.links.new(em.outputs["Emission"], out.inputs["Surface"])
    build_fn(nt, em)
    plane.data.materials.clear()
    plane.data.materials.append(m)
    bpy.ops.render.render(write_still=True)
    img = bpy.data.images.load(out_exr)
    px = list(img.pixels)
    bpy.data.images.remove(img)
    i = (4 * 8 + 4) * 4
    return [px[i], px[i+1], px[i+2]]

res = {}
res["bb_2500"] = eval_mat(lambda nt, em: (n := nt.nodes.new("ShaderNodeBlackbody"), setattr(n.inputs["Temperature"], "default_value", 2500.0), nt.links.new(n.outputs["Color"], em.inputs["Color"])))
res["bb_6500"] = eval_mat(lambda nt, em: (n := nt.nodes.new("ShaderNodeBlackbody"), setattr(n.inputs["Temperature"], "default_value", 6500.0), nt.links.new(n.outputs["Color"], em.inputs["Color"])))
res["wl_550"] = eval_mat(lambda nt, em: (n := nt.nodes.new("ShaderNodeWavelength"), setattr(n.inputs["Wavelength"], "default_value", 550.0), nt.links.new(n.outputs["Color"], em.inputs["Color"])))
res["wl_620"] = eval_mat(lambda nt, em: (n := nt.nodes.new("ShaderNodeWavelength"), setattr(n.inputs["Wavelength"], "default_value", 620.0), nt.links.new(n.outputs["Color"], em.inputs["Color"])))
def b_hsv(nt, em):
    n = nt.nodes.new("ShaderNodeHueSaturation")
    n.inputs["Hue"].default_value = 0.25
    n.inputs["Saturation"].default_value = 1.2
    n.inputs["Value"].default_value = 0.8
    n.inputs["Color"].default_value = (0.8, 0.3, 0.2, 1.0)
    nt.links.new(n.outputs["Color"], em.inputs["Color"])
res["hsv"] = eval_mat(b_hsv)
def b_mix(nt, em):
    n = nt.nodes.new("ShaderNodeMix"); n.data_type = 'RGBA'
    n.inputs["Factor"].default_value = 0.35
    n.inputs["A"].default_value = (0.2, 0.4, 0.8, 1.0)
    n.inputs["B"].default_value = (0.9, 0.1, 0.3, 1.0)
    nt.links.new(n.outputs["Result"], em.inputs["Color"])
res["mix"] = eval_mat(b_mix)
def b_ramp(nt, em):
    n = nt.nodes.new("ShaderNodeValToRGB")
    n.color_ramp.elements[0].position = 0.0; n.color_ramp.elements[0].color = (0.1, 0.2, 0.8, 1.0)
    n.color_ramp.elements[1].position = 1.0; n.color_ramp.elements[1].color = (0.9, 0.5, 0.1, 1.0)
    n.inputs["Fac"].default_value = 0.4
    nt.links.new(n.outputs["Color"], em.inputs["Color"])
res["ramp"] = eval_mat(b_ramp)
def b_sep(nt, em):
    n = nt.nodes.new("ShaderNodeSeparateColor")
    n.inputs["Color"].default_value = (0.2, 0.65, 0.9, 1.0)
    nt.links.new(n.outputs["Green"], em.inputs["Color"])
res["sep"] = eval_mat(b_sep)
def b_comb(nt, em):
    n = nt.nodes.new("ShaderNodeCombineColor")
    n.inputs["Red"].default_value = 0.3; n.inputs["Green"].default_value = 0.6; n.inputs["Blue"].default_value = 0.9
    nt.links.new(n.outputs["Color"], em.inputs["Color"])
res["comb"] = eval_mat(b_comb)
def b_fres(nt, em):
    n = nt.nodes.new("ShaderNodeFresnel"); n.inputs["IOR"].default_value = 1.5
    nt.links.new(n.outputs["Fac"], em.inputs["Color"])
res["fresnel"] = eval_mat(b_fres)
def b_lw(nt, em):
    n = nt.nodes.new("ShaderNodeLayerWeight"); n.inputs["Blend"].default_value = 0.3
    nt.links.new(n.outputs["Facing"], em.inputs["Color"])
res["layer_weight"] = eval_mat(b_lw)
print("W137_CYCLES:" + json.dumps(res))
"""

def max_err(a, b):
    return max(abs(x - y) for x, y in zip(a, b))

def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w137_", dir=tmp_dir) as td:
        p = os.path.join(td, "probe.py")
        open(p, "w", encoding="utf-8").write(PROBE)
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", p, "--", td],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("W137_CYCLES:")][-1]
        cy = json.loads(bl_line.split("W137_CYCLES:", 1)[1])

        rs = subprocess.run(["cargo", "run", "-p", "aether_render", "--features", "vulkan", "--example", "wave137_shaders", "--quiet"],
                            cwd=ROOT, check=True, capture_output=True, text=True)
        ae = json.loads(rs.stdout.strip().splitlines()[-1])

        checks = []
        for k, tol in [
            ("bb_2500", 1e-4), ("bb_6500", 1e-4), ("wl_550", 1e-4), ("wl_620", 1e-4),
            ("hsv", 1e-4), ("mix", 1e-4), ("ramp", 1e-4), ("sep", 1e-4), ("comb", 1e-4),
            ("fresnel", 1e-4), ("layer_weight", 2e-3),
        ]:
            err = max_err(ae[k], cy[k])
            checks.append({"name": f"cycles_exact_{k}", "passed": err < tol,
                           "observed": {"aether": ae[k], "cycles": cy[k], "max_err": err, "tol": tol}})
        bsdf_keys = ["glass", "refract", "sheen", "toon", "aniso", "hair", "sss", "metallic"]
        bsdf_ok = all(all(v >= 0.0 and v == v for v in ae[k]) for k in bsdf_keys)
        checks.append({"name": "extended_bsdf_8_closures_finite_non_negative", "passed": bsdf_ok,
                       "observed": {k: ae[k] for k in bsdf_keys}})

        passed = sum(1 for c in checks if c["passed"])
        report = {"wave": 137, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed,
                  "failed": len(checks) - passed, "checks": checks}
        out = os.path.join(ROOT, "mapping", "wave137_parity_report.json")
        with open(out, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if passed == len(checks) else 1)

if __name__ == "__main__":
    main()
