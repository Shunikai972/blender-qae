"""Wave 224 differential verification: remaining 12 MixColor blend modes (19/19 total),
TexVoronoi 2D DTE/SMOOTH_F1/N_SPHERE_RADIUS, TexNoise 4D RIDGED/HYBRID/HETERO_TERRAIN,
and TexBrick Fac output vs Blender 5.2.2 LTS."""
import json
import os
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
OUT_JSON = ROOT / "mapping" / "wave224_parity_report.json"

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
    co = bpy.data.objects.new("C", cd); co.location = (0.27, 0.41, 4.0)
    co.rotation_euler = (mathutils.Vector((0.27, 0.41, 0.0)) - co.location).to_track_quat('-Z', 'Y').to_euler()
    s.collection.objects.link(co); s.camera = co
    m = bpy.data.meshes.new("Patch")
    m.from_pydata([(-2.0, -2.0, 0.0), (2.0, -2.0, 0.0), (2.0, 2.0, 0.0), (-2.0, 2.0, 0.0)], [], [(0, 1, 2, 3)])
    m.update(); o = bpy.data.objects.new("Patch", m); s.collection.objects.link(o)
    mat = bpy.data.materials.new("Mat"); mat.use_nodes = True; nt = mat.node_tree; nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    em = nt.nodes.new("ShaderNodeEmission"); em.inputs[1].default_value = 1.0
    nt.links.new(em.outputs[0], out.inputs[0]); o.data.materials.append(mat)
    tc = nt.nodes.new("ShaderNodeTexCoord")
    return s, nt, tc, em

def render_center(s):
    tmp = out_path + ".exr"; s.render.filepath = tmp
    bpy.ops.render.render(write_still=True)
    img = bpy.data.images.load(tmp, check_existing=False)
    px = list(img.pixels); w, h = img.size[0], img.size[1]
    bpy.data.images.remove(img); os.remove(tmp)
    i = ((h // 2) * w + (w // 2)) * 4
    return [px[i], px[i + 1], px[i + 2]]

a = (0.72, 0.35, 0.62, 1.0)
b = (0.28, 0.84, 0.41, 1.0)
res = {}

for name, btype, cr in [
    ("mix_base", 'MIX', False),
    ("mix_darken", 'DARKEN', False),
    ("mix_color_burn", 'BURN', False),
    ("mix_lighten", 'LIGHTEN', False),
    ("mix_add", 'ADD', True),
    ("mix_linear_light", 'LINEAR_LIGHT', False),
    ("mix_exclusion", 'EXCLUSION', False),
    ("mix_subtract", 'SUBTRACT', True),
    ("mix_divide", 'DIVIDE', True),
    ("mix_saturation", 'SATURATION', False),
    ("mix_color", 'COLOR', False),
    ("mix_value", 'VALUE', False),
]:
    s, nt, tc, em = setup_scene()
    mx = nt.nodes.new("ShaderNodeMix"); mx.data_type = 'RGBA'; mx.blend_type = btype
    mx.clamp_factor = True; mx.clamp_result = cr
    mx.inputs[0].default_value = 0.65
    mx.inputs[6].default_value = a; mx.inputs[7].default_value = b
    nt.links.new(mx.outputs[2], em.inputs["Color"])
    res[name] = render_center(s)

for name, feat, sm, out_sock in [
    ("voronoi_2d_dte", 'DISTANCE_TO_EDGE', 1.0, "Distance"),
    ("voronoi_2d_smooth_f1", 'SMOOTH_F1', 0.4, "Distance"),
    ("voronoi_2d_nsphere", 'N_SPHERE_RADIUS', 1.0, "Radius"),
]:
    s, nt, tc, em = setup_scene()
    v = nt.nodes.new("ShaderNodeTexVoronoi"); v.voronoi_dimensions = '2D'; v.feature = feat; v.distance = 'EUCLIDEAN'
    v.inputs["Scale"].default_value = 3.1; v.inputs["Randomness"].default_value = 1.0
    if "Smoothness" in v.inputs: v.inputs["Smoothness"].default_value = sm
    nt.links.new(tc.outputs["Object"], v.inputs["Vector"])
    nt.links.new(v.outputs[out_sock], em.inputs["Color"])
    res[name] = render_center(s)

for name, ntype, det, off, shift in [
    ("noise_4d_ridged", 'RIDGED_MULTIFRACTAL', 3.0, 1.0, None),
    ("noise_4d_hybrid", 'HYBRID_MULTIFRACTAL', 2.5, 0.25, 1.0),
    ("noise_4d_hetero", 'HETERO_TERRAIN', 2.5, 1.0, None),
]:
    s, nt, tc, em = setup_scene()
    n = nt.nodes.new("ShaderNodeTexNoise"); n.noise_dimensions = '4D'; n.noise_type = ntype; n.normalize = True
    n.inputs["W"].default_value = 1.37; n.inputs["Scale"].default_value = 2.0
    n.inputs["Detail"].default_value = det; n.inputs["Roughness"].default_value = 0.5
    n.inputs["Lacunarity"].default_value = 2.0
    if "Offset" in n.inputs: n.inputs["Offset"].default_value = off
    if "Gain" in n.inputs: n.inputs["Gain"].default_value = 2.0
    nt.links.new(tc.outputs["Object"], n.inputs["Vector"])
    if shift is not None:
        m = nt.nodes.new("ShaderNodeMath"); m.operation = 'ADD'; m.inputs[1].default_value = shift
        nt.links.new(n.outputs["Fac"], m.inputs[0])
        nt.links.new(m.outputs["Value"], em.inputs["Color"])
    else:
        nt.links.new(n.outputs["Fac"], em.inputs["Color"])
    res[name] = render_center(s)

s, nt, tc, em = setup_scene()
br = nt.nodes.new("ShaderNodeTexBrick")
br.offset = 0.35; br.offset_frequency = 2; br.squash = 1.3; br.squash_frequency = 3
br.inputs["Scale"].default_value = 2.0; br.inputs["Mortar Size"].default_value = 0.03
br.inputs["Mortar Smooth"].default_value = 0.25; br.inputs["Brick Width"].default_value = 0.4
br.inputs["Row Height"].default_value = 0.2
nt.links.new(tc.outputs["Object"], br.inputs["Vector"])
nt.links.new(br.outputs["Fac"], em.inputs["Color"])
res["brick_fac_mortar"] = render_center(s)

open(out_path, "w", encoding="utf-8").write(json.dumps(res))
"""

def main():
    tmp_root = ROOT / "tests"; tmp_root.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w224_", dir=tmp_root) as td:
        td_p = pathlib.Path(td)
        ps = td_p / "gen.py"; bl_j = td_p / "bl.json"; ae_j = td_p / "ae.json"
        ps.write_text(BLENDER_SCRIPT, encoding="utf-8")
        subprocess.run([BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(ps), "--", str(bl_j)], check=True)
        bl = json.loads(bl_j.read_text(encoding="utf-8"))
        env = os.environ.copy(); env["TMP"] = env["TEMP"] = str(tmp_root)
        ch = ROOT / "target" / "cargo-home"
        if (ch / "registry").exists(): env["CARGO_HOME"] = str(ch)
        subprocess.run(["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave224_complete_mix_v2d_n4d", "--quiet", "--", str(ae_j)], cwd=ROOT, env=env, check=True)
        ae = json.loads(ae_j.read_text(encoding="utf-8"))

    tol = 5e-4
    checks = []
    passed = 0
    for k in bl:
        err = max(abs(ae[k][i] - bl[k][i]) for i in range(3))
        ok = err <= tol
        passed += int(ok)
        checks.append({"name": k, "pass": ok, "max_error": round(err, 6), "tolerance": tol, "aether": [round(x, 6) for x in ae[k]], "blender": [round(x, 6) for x in bl[k]]})
    report = {"wave": 224, "blender_version": "5.2.2 LTS", "passed": passed, "total": len(checks), "failed": len(checks) - passed, "checks": checks}
    OUT_JSON.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(json.dumps(report, indent=2))
    sys.exit(0 if passed == len(checks) else 1)

if __name__ == "__main__":
    main()
