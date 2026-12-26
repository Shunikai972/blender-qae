"""Wave 231 differential verification: Cycles svm_vector_math & svm_math extended ops
(shifted by +4.0 to preserve signed values under Emission) vs Blender 5.2.2 LTS."""
import json
import os
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
OUT_JSON = ROOT / "mapping" / "wave231_parity_report.json"

BLENDER_SCRIPT = r"""
import bpy, json, math, mathutils, os, sys
out_path = sys.argv[sys.argv.index("--") + 1]

def setup_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    s = bpy.context.scene
    s.render.engine = 'CYCLES'; s.cycles.device = 'CPU'
    s.cycles.samples = 4; s.cycles.use_adaptive_sampling = False
    s.cycles.use_denoising = False; s.cycles.max_bounces = 1
    s.cycles.pixel_filter_type = 'BOX'; s.cycles.filter_width = 1.0
    s.render.resolution_x = 17; s.render.resolution_y = 17; s.render.resolution_percentage = 100
    s.view_settings.view_transform = 'Raw'; s.view_settings.exposure = 0.0
    s.render.image_settings.media_type = 'IMAGE'; s.render.image_settings.file_format = 'OPEN_EXR'
    s.render.image_settings.color_depth = '32'; s.render.image_settings.exr_codec = 'NONE'
    w = bpy.data.worlds.new("W"); s.world = w; w.use_nodes = True
    bg = w.node_tree.nodes.get("Background")
    bg.inputs[0].default_value = (0.0, 0.0, 0.0, 1.0); bg.inputs[1].default_value = 0.0
    cd = bpy.data.cameras.new("C"); cd.sensor_fit = 'VERTICAL'; cd.angle = math.radians(0.02)
    co = bpy.data.objects.new("C", cd); co.location = (0.0, 0.0, 4.0)
    co.rotation_euler = (mathutils.Vector((0.0, 0.0, 0.0)) - co.location).to_track_quat('-Z', 'Y').to_euler()
    s.collection.objects.link(co); s.camera = co
    m = bpy.data.meshes.new("Patch")
    m.from_pydata([(-2.0, -2.0, 0.0), (2.0, -2.0, 0.0), (2.0, 2.0, 0.0), (-2.0, 2.0, 0.0)], [], [(0, 1, 2, 3)])
    m.update(); o = bpy.data.objects.new("Patch", m); s.collection.objects.link(o)
    mat = bpy.data.materials.new("Mat"); mat.use_nodes = True; nt = mat.node_tree; nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    em = nt.nodes.new("ShaderNodeEmission"); em.inputs[1].default_value = 1.0
    nt.links.new(em.outputs[0], out.inputs[0]); o.data.materials.append(mat)
    sh = nt.nodes.new("ShaderNodeMix"); sh.data_type = 'RGBA'; sh.blend_type = 'ADD'
    sh.clamp_factor = True; sh.clamp_result = False
    sh.inputs["Factor"].default_value = 1.0; sh.inputs["B"].default_value = (10.0, 10.0, 10.0, 1.0)
    nt.links.new(sh.outputs["Result"], em.inputs["Color"])
    return s, nt, sh

def render_center(s):
    tmp = out_path + ".exr"; s.render.filepath = tmp
    bpy.ops.render.render(write_still=True)
    img = bpy.data.images.load(tmp, check_existing=False)
    px = list(img.pixels); w, h = img.size[0], img.size[1]
    bpy.data.images.remove(img); os.remove(tmp)
    i = ((h // 2) * w + (w // 2)) * 4
    return [px[i], px[i + 1], px[i + 2]]

res = {}
vm_specs = [
    ("vm_project", 'PROJECT', (1.3, -2.1, 0.7), (0.5, 1.2, -0.4), (0.0, 0.0, 0.0), 1.0, "Vector"),
    ("vm_reflect", 'REFLECT', (0.6, -0.8, 0.3), (0.2, 1.0, -0.3), (0.0, 0.0, 0.0), 1.0, "Vector"),
    ("vm_refract", 'REFRACT', (0.4, -0.9, 0.1), (0.0, 1.0, 0.0), (0.0, 0.0, 0.0), 0.67, "Vector"),
    ("vm_faceforward", 'FACEFORWARD', (0.2, 0.8, -0.5), (1.0, -0.5, 0.2), (0.3, 1.0, 0.0), 1.0, "Vector"),
    ("vm_mul_add", 'MULTIPLY_ADD', (1.2, -0.5, 2.0), (0.4, 3.0, -1.5), (-0.3, 0.2, 1.1), 1.0, "Vector"),
    ("vm_distance", 'DISTANCE', (1.2, -0.5, 0.7), (-0.8, 1.5, -0.3), (0.0, 0.0, 0.0), 1.0, "Value"),
    ("vm_snap", 'SNAP', (1.37, -1.62, 0.91), (0.5, 0.4, 0.25), (0.0, 0.0, 0.0), 1.0, "Vector"),
    ("vm_modulo", 'MODULO', (1.37, -1.62, 0.91), (0.5, 0.7, 0.4), (0.0, 0.0, 0.0), 1.0, "Vector"),
    ("vm_wrap", 'WRAP', (1.37, -1.62, 0.91), (0.8, 0.5, 0.4), (-0.2, -0.5, -0.1), 1.0, "Vector"),
    ("vm_sign", 'SIGN', (-1.5, 0.0, 2.3), (0.0, 0.0, 0.0), (0.0, 0.0, 0.0), 1.0, "Vector"),
    ("vm_power", 'POWER', (-2.0, 1.5, -2.0), (3.0, 2.2, 2.0), (0.0, 0.0, 0.0), 1.0, "Vector"),
]
for name, op, a, b, c, sc, out_s in vm_specs:
    s, nt, sh = setup_scene()
    vm = nt.nodes.new("ShaderNodeVectorMath"); vm.operation = op
    vm.inputs[0].default_value = a
    if op == 'REFRACT':
        vm.inputs[1].default_value = b
        if "IOR" in vm.inputs: vm.inputs["IOR"].default_value = sc
        elif "Scale" in vm.inputs: vm.inputs["Scale"].default_value = sc
        else: vm.inputs[3].default_value = sc
    else:
        if len(vm.inputs) > 1 and vm.inputs[1].type == 'VECTOR': vm.inputs[1].default_value = b
        if len(vm.inputs) > 2 and vm.inputs[2].type == 'VECTOR': vm.inputs[2].default_value = c
        if "Scale" in vm.inputs: vm.inputs["Scale"].default_value = sc
    nt.links.new(vm.outputs[out_s], sh.inputs["A"])
    res[name] = render_center(s)

m_specs = [
    ("m_sinh", 'SINH', 0.85, 0.0, 0.0),
    ("m_cosh", 'COSH', -0.85, 0.0, 0.0),
    ("m_tanh", 'TANH', 1.1, 0.0, 0.0),
    ("m_arcsin", 'ARCSINE', -0.42, 0.0, 0.0),
    ("m_arccos", 'ARCCOSINE', 0.37, 0.0, 0.0),
    ("m_arctan", 'ARCTANGENT', -1.25, 0.0, 0.0),
    ("m_inv_sqrt", 'INVERSE_SQRT', 2.5, 0.0, 0.0),
    ("m_trunc", 'TRUNC', -2.73, 0.0, 0.0),
    ("m_floored_mod", 'FLOORED_MODULO', -1.62, 0.7, 0.0),
    ("m_wrap", 'WRAP', -1.62, 0.5, -0.5),
    ("m_compare", 'COMPARE', 1.23, 1.25, 0.05),
    ("m_smooth_min", 'SMOOTH_MIN', 0.6, 0.75, 0.5),
    ("m_smooth_max", 'SMOOTH_MAX', 0.6, 0.75, 0.5),
    ("m_log_base", 'LOGARITHM', 12.0, 3.0, 0.0),
]
for name, op, a, b, c in m_specs:
    s, nt, sh = setup_scene()
    m = nt.nodes.new("ShaderNodeMath"); m.operation = op
    m.inputs[0].default_value = a
    if len(m.inputs) > 1: m.inputs[1].default_value = b
    if len(m.inputs) > 2: m.inputs[2].default_value = c
    nt.links.new(m.outputs["Value"], sh.inputs["A"])
    res[name] = render_center(s)

open(out_path, "w", encoding="utf-8").write(json.dumps(res))
"""

def main():
    tmp_root = ROOT / "tests"; tmp_root.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w231_", dir=tmp_root) as td:
        td_p = pathlib.Path(td)
        ps = td_p / "gen.py"; bl_j = td_p / "bl.json"; ae_j = td_p / "ae.json"
        ps.write_text(BLENDER_SCRIPT, encoding="utf-8")
        subprocess.run([BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(ps), "--", str(bl_j)], check=True)
        bl = json.loads(bl_j.read_text(encoding="utf-8"))
        env = os.environ.copy(); env["TMP"] = env["TEMP"] = str(tmp_root)
        ch = ROOT / "target" / "cargo-home"
        if (ch / "registry").exists(): env["CARGO_HOME"] = str(ch)
        subprocess.run(["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave231_math_vector_math", "--quiet", "--", str(ae_j)], cwd=ROOT, env=env, check=True)
        ae = json.loads(ae_j.read_text(encoding="utf-8"))

    tol = 5e-4
    checks = []
    passed = 0
    for k in bl:
        err = max(abs(ae[k][i] - bl[k][i]) for i in range(3))
        ok = err <= tol
        passed += int(ok)
        checks.append({"name": k, "pass": ok, "max_error": round(err, 6), "tolerance": tol, "aether": [round(x, 6) for x in ae[k]], "blender": [round(x, 6) for x in bl[k]]})
    report = {"wave": 231, "blender_version": "5.2.2 LTS", "passed": passed, "total": len(checks), "failed": len(checks) - passed, "checks": checks}
    OUT_JSON.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(json.dumps(report, indent=2))
    sys.exit(0 if passed == len(checks) else 1)

if __name__ == "__main__":
    main()
