"""Wave 230 differential verification: ShaderNodeTexImage extensions (REPEAT/EXTEND/CLIP/MIRROR),
interpolation (LINEAR/CLOSEST/CUBIC), and sRGB->Linear on a real 4x4 PNG vs Blender 5.2.2 LTS."""
import json
import os
import pathlib
import struct
import subprocess
import sys
import tempfile
import zlib

ROOT = pathlib.Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
OUT_JSON = ROOT / "mapping" / "wave230_parity_report.json"

def write_png_rgba(path: pathlib.Path, w: int, h: int, rgba: bytes):
    def chunk(tag: bytes, data: bytes) -> bytes:
        return struct.pack("!I", len(data)) + tag + data + struct.pack("!I", zlib.crc32(tag + data) & 0xffffffff)
    raw = b"".join(b"\x00" + rgba[y * w * 4:(y + 1) * w * 4] for y in range(h))
    ihdr = struct.pack("!IIBBBBB", w, h, 8, 6, 0, 0, 0)
    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b"")
    path.write_bytes(png)

def make_tex_4x4() -> bytes:
    # Deterministic high-contrast 4x4 RGBA8 pattern (top-down row order).
    px = [
        (25, 200, 40, 255), (240, 30, 60, 255), (15, 90, 230, 255), (250, 210, 10, 255),
        (180, 50, 210, 255), (60, 240, 180, 255), (220, 120, 30, 255), (40, 40, 90, 255),
        (200, 220, 240, 255), (110, 15, 70, 255), (30, 160, 110, 255), (245, 85, 145, 255),
        (75, 135, 25, 255), (195, 175, 55, 255), (95, 25, 195, 255), (15, 235, 245, 255),
    ]
    return bytes(c for p in px for c in p)

BLENDER_SCRIPT = r"""
import bpy, json, math, mathutils, os, sys
argv = sys.argv[sys.argv.index("--") + 1:]
png_path, out_path = argv[0], argv[1]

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
    return s, nt, em

def render_center(s):
    tmp = out_path + ".exr"; s.render.filepath = tmp
    bpy.ops.render.render(write_still=True)
    img = bpy.data.images.load(tmp, check_existing=False)
    px = list(img.pixels); w, h = img.size[0], img.size[1]
    bpy.data.images.remove(img); os.remove(tmp)
    i = ((h // 2) * w + (w // 2)) * 4
    return [px[i], px[i + 1], px[i + 2]]

res = {}
specs = [
    ("tex_linear_repeat", (1.31, -0.22, 0.0), 'REPEAT', 'Linear', 'Non-Color'),
    ("tex_linear_extend", (1.31, -0.22, 0.0), 'EXTEND', 'Linear', 'Non-Color'),
    ("tex_linear_clip_edge", (1.06, 0.37, 0.0), 'CLIP', 'Linear', 'Non-Color'),
    ("tex_linear_clip_out", (1.5, 0.37, 0.0), 'CLIP', 'Linear', 'Non-Color'),
    ("tex_linear_mirror", (1.31, -0.22, 0.0), 'MIRROR', 'Linear', 'Non-Color'),
    ("tex_closest_repeat", (1.31, -0.22, 0.0), 'REPEAT', 'Closest', 'Non-Color'),
    ("tex_closest_mirror", (-0.15, 1.18, 0.0), 'MIRROR', 'Closest', 'Non-Color'),
    ("tex_cubic_repeat", (0.43, 0.61, 0.0), 'REPEAT', 'Cubic', 'Non-Color'),
    ("tex_cubic_extend", (1.08, -0.12, 0.0), 'EXTEND', 'Cubic', 'Non-Color'),
    ("tex_cubic_clip_edge", (0.98, 0.03, 0.0), 'CLIP', 'Cubic', 'Non-Color'),
    ("tex_cubic_mirror", (-0.18, 1.27, 0.0), 'MIRROR', 'Cubic', 'Non-Color'),
    ("tex_srgb_linear", (0.38, 0.62, 0.0), 'REPEAT', 'Linear', 'sRGB'),
]
for name, uv, ext, interp, cspace in specs:
    s, nt, em = setup_scene()
    img = bpy.data.images.load(png_path, check_existing=False)
    img.colorspace_settings.name = cspace
    ti = nt.nodes.new("ShaderNodeTexImage"); ti.image = img
    ti.extension = ext; ti.interpolation = interp
    comb = nt.nodes.new("ShaderNodeCombineXYZ")
    comb.inputs[0].default_value = uv[0]; comb.inputs[1].default_value = uv[1]; comb.inputs[2].default_value = uv[2]
    nt.links.new(comb.outputs[0], ti.inputs["Vector"])
    nt.links.new(ti.outputs["Color"], em.inputs["Color"])
    res[name] = render_center(s)
    bpy.data.images.remove(img)

open(out_path, "w", encoding="utf-8").write(json.dumps(res))
"""

def main():
    tmp_root = ROOT / "tests"; tmp_root.mkdir(parents=True, exist_ok=True)
    rgba = make_tex_4x4()
    with tempfile.TemporaryDirectory(prefix="_w230_", dir=tmp_root) as td:
        td_p = pathlib.Path(td)
        png_p = td_p / "tex4.png"; raw_p = td_p / "tex4.rgba"
        ps = td_p / "gen.py"; bl_j = td_p / "bl.json"; ae_j = td_p / "ae.json"
        write_png_rgba(png_p, 4, 4, rgba)
        raw_p.write_bytes(rgba)
        ps.write_text(BLENDER_SCRIPT, encoding="utf-8")
        subprocess.run([BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(ps), "--", str(png_p), str(bl_j)], check=True)
        bl = json.loads(bl_j.read_text(encoding="utf-8"))
        env = os.environ.copy(); env["TMP"] = env["TEMP"] = str(tmp_root)
        ch = ROOT / "target" / "cargo-home"
        if (ch / "registry").exists(): env["CARGO_HOME"] = str(ch)
        subprocess.run(["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave230_tex_image_modes", "--quiet", "--", str(raw_p), str(ae_j)], cwd=ROOT, env=env, check=True)
        ae = json.loads(ae_j.read_text(encoding="utf-8"))

    checks = []
    passed = 0
    tol = 5e-4
    for k in bl:
        err = max(abs(ae[k][i] - bl[k][i]) for i in range(3))
        ok = err <= tol
        passed += int(ok)
        checks.append({"name": k, "pass": ok, "max_error": round(err, 6), "tolerance": tol, "aether": [round(x, 6) for x in ae[k]], "blender": [round(x, 6) for x in bl[k]]})
    report = {"wave": 230, "blender_version": "5.2.2 LTS", "passed": passed, "total": len(checks), "failed": len(checks) - passed, "checks": checks}
    OUT_JSON.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(json.dumps(report, indent=2))
    sys.exit(0 if passed == len(checks) else 1)

if __name__ == "__main__":
    main()
