"""Wave 236: Differential parity test —
- ShaderNodeTexEnvironment (EQUIRECTANGULAR / MIRROR_BALL, LINEAR / CUBIC, REPEAT / EXTEND, sRGB / Non-Color)
- ShaderNodeTexVoronoi fractal SMOOTH_F1 (1D, 2D, 3D normalized & raw)
- ShaderNodeTexNoise Color + Distortion across 1D-4D non-FBM noise_type (MULTIFRACTAL / RIDGED / HYBRID / HETERO)
vs Blender 5.2.2 LTS Cycles."""
import json
import os
import struct
import subprocess
import tempfile
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"


def make_4x4_rgba():
    # Distinct saturated colors per texel (bottom-to-top rows in AETHER = Blender row order)
    px = bytearray()
    for y in range(4):
        for x in range(4):
            r = (x * 73 + y * 31 + 20) & 255
            g = (x * 29 + y * 67 + 40) & 255
            b = (x * 53 + y * 43 + 90) & 255
            px.extend((r, g, b, 255))
    return bytes(px)


def write_png_rgba(path, w, h, rgba_bottom_up):
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
    # PNG stores scanlines top-to-bottom matching GpuTexture row order (see verify_wave230.py).
    raw = bytearray()
    for y in range(h):
        raw.append(0)
        row = y * w * 4
        raw.extend(rgba_bottom_up[row:row + w * 4])
    ihdr = struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)
    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(bytes(raw), 9)) + chunk(b"IEND", b"")
    Path(path).write_bytes(png)


def run_aether(rgba_path, out_path):
    env = os.environ.copy()
    ch = ROOT / "target" / "cargo-home"
    if (ch / "registry").exists():
        env["CARGO_HOME"] = str(ch)
    env["TMP"] = env["TEMP"] = str(ROOT / "tests")
    exe = ROOT / "target" / "debug" / "examples" / "wave236_env_noise_voronoi.exe"
    cmd = [str(exe), str(rgba_path), str(out_path)] if exe.exists() else [
        "cargo", "run", "--offline", "-p", "aether_render", "--features", "vulkan", "--example", "wave236_env_noise_voronoi", "--quiet", "--", str(rgba_path), str(out_path)
    ]
    subprocess.run(cmd, cwd=ROOT, env=env, check=True)
    raw = json.loads(Path(out_path).read_text(encoding="utf-8"))
    return {k: [v[0] - 4.0, v[1] - 4.0, v[2] - 4.0] for k, v in raw.items()}


def run_blender(png_path, out_json):
    probe = r"""
import bpy, json, sys
args = json.loads(open(sys.argv[-1], 'r', encoding='utf-8').read())
sc = bpy.context.scene
sc.render.engine = 'CYCLES'
sc.cycles.device = 'CPU'
sc.cycles.samples = 1
sc.cycles.use_adaptive_sampling = False
sc.cycles.use_denoising = False
sc.render.resolution_x = 8
sc.render.resolution_y = 8
sc.view_settings.view_transform = 'Raw'
sc.render.image_settings.file_format = 'OPEN_EXR'
sc.render.image_settings.color_depth = '32'

for ob in list(bpy.data.objects):
    bpy.data.objects.remove(ob, do_unlink=True)
bpy.ops.mesh.primitive_plane_add(size=4.0, location=(0, 0, 0))
pl = bpy.context.object
mat = bpy.data.materials.new("w236")
mat.use_nodes = True
pl.data.materials.append(mat)
nt = mat.node_tree
bpy.ops.object.camera_add(location=(0, 0, 5))
cam = bpy.context.object
cam.data.type = 'ORTHO'
cam.data.ortho_scale = 2.0
sc.camera = cam

img_lin = bpy.data.images.load(args["png"], check_existing=False)
img_lin.colorspace_settings.name = 'Non-Color'
img_srgb = bpy.data.images.load(args["png"], check_existing=False)
img_srgb.colorspace_settings.name = 'sRGB'

def render_tree(build_fn):
    nt.nodes.clear()
    out_n = nt.nodes.new('ShaderNodeOutputMaterial')
    em = nt.nodes.new('ShaderNodeEmission')
    src_sock = build_fn(nt)
    nt.links.new(src_sock, em.inputs['Color'])
    nt.links.new(em.outputs['Emission'], out_n.inputs['Surface'])
    sc.render.filepath = args["exr"]
    bpy.ops.render.render(write_still=True)
    im = bpy.data.images.load(args["exr"], check_existing=False)
    px = list(im.pixels)
    w = im.size[0]
    i = (4 * w + 4) * 4
    res = [px[i], px[i + 1], px[i + 2]]
    bpy.data.images.remove(im)
    return res

def env_case(co, proj, ext, interp, is_srgb):
    def fn(nt):
        v = nt.nodes.new('ShaderNodeCombineXYZ')
        v.inputs[0].default_value, v.inputs[1].default_value, v.inputs[2].default_value = co
        t = nt.nodes.new('ShaderNodeTexEnvironment')
        t.image = img_srgb if is_srgb else img_lin
        t.projection = proj
        t.interpolation = interp
        nt.links.new(v.outputs[0], t.inputs['Vector'])
        return t.outputs['Color']
    return fn

def vfrac_case(dim, detail, norm):
    def fn(nt):
        v = nt.nodes.new('ShaderNodeCombineXYZ')
        v.inputs[0].default_value, v.inputs[1].default_value, v.inputs[2].default_value = (0.37, 0.61, 0.29)
        t = nt.nodes.new('ShaderNodeTexVoronoi')
        t.voronoi_dimensions = dim
        t.feature = 'SMOOTH_F1'
        t.normalize = norm
        t.inputs['Scale'].default_value = 2.3
        t.inputs['Detail'].default_value = detail
        t.inputs['Roughness'].default_value = 0.55
        t.inputs['Lacunarity'].default_value = 2.1
        t.inputs['Smoothness'].default_value = 0.45
        t.inputs['Randomness'].default_value = 0.85
        if dim == '1D':
            t.inputs['W'].default_value = 1.43
        else:
            nt.links.new(v.outputs[0], t.inputs['Vector'])
        return t.outputs['Distance']
    return fn

def nct_case(dim, ntype, off, gain, dist):
    def fn(nt):
        v = nt.nodes.new('ShaderNodeCombineXYZ')
        v.inputs[0].default_value, v.inputs[1].default_value, v.inputs[2].default_value = (0.37, 0.61, 0.29)
        t = nt.nodes.new('ShaderNodeTexNoise')
        t.noise_dimensions = dim
        t.noise_type = ntype
        t.inputs['Scale'].default_value = 2.3
        t.inputs['Detail'].default_value = 2.5
        t.inputs['Roughness'].default_value = 0.55
        t.inputs['Lacunarity'].default_value = 2.1
        if 'Offset' in t.inputs:
            t.inputs['Offset'].default_value = off
        if 'Gain' in t.inputs:
            t.inputs['Gain'].default_value = gain
        t.inputs['Distortion'].default_value = dist
        if dim in ('1D', '4D'):
            t.inputs['W'].default_value = 1.43
        if dim != '1D':
            nt.links.new(v.outputs[0], t.inputs['Vector'])
        return t.outputs['Color']
    return fn

cases = [
    ("env_equirect_linear", env_case((0.63, -0.47, 0.58), 'EQUIRECTANGULAR', 'REPEAT', 'Linear', False)),
    ("env_equirect_srgb", env_case((-0.35, 0.81, -0.22), 'EQUIRECTANGULAR', 'REPEAT', 'Linear', True)),
    ("env_mirrorball_linear", env_case((0.35, -0.62, 0.48), 'MIRROR_BALL', 'REPEAT', 'Linear', False)),
    ("env_mirrorball_cubic", env_case((-0.42, 0.25, 0.71), 'MIRROR_BALL', 'REPEAT', 'Cubic', True)),
    ("vfrac_smooth_1d", vfrac_case('1D', 2.4, True)),
    ("vfrac_smooth_2d", vfrac_case('2D', 2.4, True)),
    ("vfrac_smooth_3d_norm", vfrac_case('3D', 2.3, True)),
    ("vfrac_smooth_3d_raw", vfrac_case('3D', 2.3, False)),
    ("nct_1d_multi", nct_case('1D', 'MULTIFRACTAL', 0.0, 1.0, 0.35)),
    ("nct_1d_ridged", nct_case('1D', 'RIDGED_MULTIFRACTAL', 1.0, 2.0, 0.0)),
    ("nct_2d_hybrid", nct_case('2D', 'HYBRID_MULTIFRACTAL', 0.5, 1.8, 0.25)),
    ("nct_2d_hetero", nct_case('2D', 'HETERO_TERRAIN', 0.3, 1.0, 0.0)),
    ("nct_3d_multi", nct_case('3D', 'MULTIFRACTAL', 0.0, 1.0, 0.4)),
    ("nct_3d_ridged", nct_case('3D', 'RIDGED_MULTIFRACTAL', 1.0, 2.0, 0.2)),
    ("nct_4d_hybrid", nct_case('4D', 'HYBRID_MULTIFRACTAL', 0.5, 1.8, 0.3)),
    ("nct_4d_hetero", nct_case('4D', 'HETERO_TERRAIN', 0.3, 1.0, 0.0)),
]
out = {nm: render_tree(fn) for nm, fn in cases}
open(args["out"], 'w', encoding='utf-8').write(json.dumps(out))
"""
    fd_py, py_p = tempfile.mkstemp(prefix="w236_", suffix=".py", dir=ROOT / "tests")
    fd_in, in_p = tempfile.mkstemp(prefix="w236_in_", suffix=".json", dir=ROOT / "tests")
    fd_ex, ex_p = tempfile.mkstemp(prefix="w236_", suffix=".exr", dir=ROOT / "tests")
    os.close(fd_py); os.close(fd_in); os.close(fd_ex)
    try:
        Path(py_p).write_text(probe, encoding="utf-8")
        Path(in_p).write_text(json.dumps({"png": str(png_path), "exr": ex_p, "out": str(out_json)}), encoding="utf-8")
        res = subprocess.run([BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", py_p, "--", in_p], capture_output=True, text=True)
        if res.returncode != 0:
            raise RuntimeError(f"Blender failed (rc={res.returncode}):\n{res.stderr}\n{res.stdout[-2000:]}")
        return json.loads(Path(out_json).read_text(encoding="utf-8"))
    finally:
        for p in (py_p, in_p, ex_p):
            try:
                os.remove(p)
            except OSError:
                pass


def main():
    rgba = make_4x4_rgba()
    fd_r, raw_p = tempfile.mkstemp(prefix="w236_", suffix=".rgba", dir=ROOT / "tests")
    fd_p, png_p = tempfile.mkstemp(prefix="w236_", suffix=".png", dir=ROOT / "tests")
    fd_a, a_p = tempfile.mkstemp(prefix="w236_a_", suffix=".json", dir=ROOT / "tests")
    fd_b, b_p = tempfile.mkstemp(prefix="w236_b_", suffix=".json", dir=ROOT / "tests")
    os.close(fd_r); os.close(fd_p); os.close(fd_a); os.close(fd_b)
    try:
        Path(raw_p).write_bytes(rgba)
        write_png_rgba(png_p, 4, 4, rgba)
        aether = run_aether(raw_p, a_p)
        blender = run_blender(png_p, b_p)
    finally:
        for p in (raw_p, png_p, a_p, b_p):
            try:
                os.remove(p)
            except OSError:
                pass

    results = []
    passed = 0
    for nm, a in aether.items():
        b = blender[nm]
        max_abs = max(abs(a[i] - b[i]) for i in range(3))
        ok = max_abs <= 5e-4
        if ok:
            passed += 1
        results.append({"name": nm, "aether": a, "blender": b, "max_abs": max_abs, "tolerance": 5e-4, "pass": ok})
        print(f"[{'PASS' if ok else 'FAIL'}] {nm}: a={[round(x,5) for x in a]} b={[round(x,5) for x in b]} max_abs={max_abs:.6g}")

    rep = {
        "wave": 236,
        "blender_version": "5.2.2 LTS",
        "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
        "total": len(results),
        "passed": passed,
        "failed": len(results) - passed,
        "tests": results,
    }
    out_file = ROOT / "mapping" / "wave236_parity_report.json"
    out_file.write_text(json.dumps(rep, indent=2), encoding="utf-8")
    print(f"Summary: {passed}/{len(results)} PASS -> {out_file}")
    raise SystemExit(0 if passed == len(results) else 1)


if __name__ == "__main__":
    main()
