"""Wave 130: Linear HDR RGB + guide extraction from Vulkan path tracer wired to OIDN vs Cycles."""
import json
import struct
import subprocess
import tempfile
from pathlib import Path
from live_blender import ROOT, live, report

PROBE = r"""
from mathutils import Vector
folder = Path(out_dir)

def setup(w=128, h=96, spp=64, transparent=False):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.samples = spp
    sc.cycles.use_denoising = False
    sc.cycles.pixel_filter_type = 'BOX'
    sc.cycles.filter_width = 1.0
    sc.cycles.max_bounces = 3
    sc.cycles.diffuse_bounces = 3
    sc.render.resolution_x = w
    sc.render.resolution_y = h
    sc.render.resolution_percentage = 100
    sc.render.film_transparent = transparent
    sc.view_settings.view_transform = 'Raw'
    sc.view_settings.exposure = 0.0
    sc.render.image_settings.file_format = 'OPEN_EXR'
    sc.render.image_settings.color_mode = 'RGBA'
    sc.render.image_settings.color_depth = '32'
    if not sc.world:
        sc.world = bpy.data.worlds.new('W')
    sc.world.use_nodes = True
    bg = sc.world.node_tree.nodes.get('Background')
    bg.inputs[0].default_value = (0.25, 0.35, 0.55, 1.0)
    bg.inputs[1].default_value = 0.35
    return sc

def make_mat(name, color, emission=0.0, holdout=False):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    t = m.node_tree
    t.nodes.clear()
    out = t.nodes.new('ShaderNodeOutputMaterial')
    if holdout:
        n = t.nodes.new('ShaderNodeHoldout')
        t.links.new(n.outputs[0], out.inputs['Surface'])
    elif emission > 0.0:
        n = t.nodes.new('ShaderNodeEmission')
        n.inputs['Color'].default_value = (*color, 1.0)
        n.inputs['Strength'].default_value = emission
        t.links.new(n.outputs[0], out.inputs['Surface'])
    else:
        n = t.nodes.new('ShaderNodeBsdfDiffuse')
        n.inputs['Color'].default_value = (*color, 1.0)
        t.links.new(n.outputs[0], out.inputs['Surface'])
    return m

def add_quad(name, x0, x1, y0, y1, z, mat):
    me = bpy.data.meshes.new(name)
    me.from_pydata([(x0, y0, z), (x1, y0, z), (x1, y1, z), (x0, y1, z)], [], [(0, 1, 2, 3)])
    me.materials.append(mat)
    ob = bpy.data.objects.new(name, me)
    bpy.context.collection.objects.link(ob)
    return ob

def render_exr(sc, path):
    sc.render.filepath = str(path)
    bpy.ops.render.render(write_still=True)
    im = bpy.data.images.load(str(path))
    w, h = im.size
    px = list(im.pixels)
    # flip bottom-up to top-down row order matching AETHER
    rows = []
    for y in range(h - 1, -1, -1):
        base = y * w * 4
        rows.extend(px[base:base + w * 4])
    return w, h, rows

def add_sun(sc, direction, energy):
    ld = bpy.data.lights.new('Sun', 'SUN')
    ld.energy = energy
    ld.angle = 0.01
    ob = bpy.data.objects.new('Sun', ld)
    ob.rotation_euler = Vector((-direction[0], -direction[1], -direction[2])).to_track_quat('-Z', 'Y').to_euler()
    bpy.context.collection.objects.link(ob)

# Scene A: material border + raised box
sc_a = setup(128, 96, 64, False)
add_quad('RedFloor', -2.0, 0.0, -1.5, 1.5, 0.0, make_mat('R', (0.85, 0.15, 0.15)))
add_quad('BlueFloor', 0.0, 2.0, -1.5, 1.5, 0.0, make_mat('B', (0.15, 0.35, 0.85)))
bpy.ops.mesh.primitive_cube_add(size=0.8, location=(0.0, 0.0, 0.4))
box = bpy.context.object
box.data.materials.append(make_mat('G', (0.65, 0.65, 0.65)))
add_sun(sc_a, (0.6, -0.5, 0.8), 2.5)
bpy.ops.object.camera_add(location=(0.0, -3.5, 3.0))
cam_a = bpy.context.object
cam_a.rotation_euler = (Vector((0.0, 0.0, 0.2)) - Vector((0.0, -3.5, 3.0))).to_track_quat('-Z', 'Y').to_euler()
cam_a.data.sensor_fit = 'VERTICAL'
cam_a.data.angle_y = math.radians(42.0)
sc_a.camera = cam_a
wa, ha, px_a = render_exr(sc_a, folder / 'cycles_a.exr')
(folder / 'cycles_a.f32').write_bytes(struct.pack(f'<{len(px_a)}f', *px_a))

# Scene B: intense HDR emitter (8.0) + matte gray wall + Holdout cutout
sc_b = setup(128, 96, 64, True)
add_quad('Wall', -2.2, 2.2, -1.65, 1.65, 0.0, make_mat('W', (0.4, 0.4, 0.4)))
add_quad('Lamp', -1.1, -0.2, -0.45, 0.45, 0.02, make_mat('L', (1.0, 0.9, 0.7), emission=8.0))
add_quad('Holdout', 0.25, 1.15, -0.45, 0.45, 0.02, make_mat('H', (0.0, 0.0, 0.0), holdout=True))
add_sun(sc_b, (0.4, -0.3, 0.85), 1.0)
bpy.ops.object.camera_add(location=(0.0, 0.0, 4.0))
cam_b = bpy.context.object
cam_b.data.sensor_fit = 'VERTICAL'
cam_b.data.angle_y = 2.0 * math.atan(1.25 / 4.0)
sc_b.camera = cam_b
wb, hb, px_b = render_exr(sc_b, folder / 'cycles_b.exr')
(folder / 'cycles_b.f32').write_bytes(struct.pack(f'<{len(px_b)}f', *px_b))

print('RESULT:' + json.dumps(dict(a=[wa, ha], b=[wb, hb])))
"""


def read_rgb_f32(path: Path):
    raw = path.read_bytes()
    vals = struct.unpack(f"<{len(raw)//4}f", raw)
    return [vals[i:i + 3] for i in range(0, len(vals), 3)]


def read_rgba_f32(path: Path):
    raw = path.read_bytes()
    vals = struct.unpack(f"<{len(raw)//4}f", raw)
    return [vals[i:i + 3] for i in range(0, len(vals), 4)], [vals[i + 3] for i in range(0, len(vals), 4)]


def read_f32(path: Path):
    raw = path.read_bytes()
    return list(struct.unpack(f"<{len(raw)//4}f", raw))


def mse(a, b):
    s = 0.0
    for p, q in zip(a, b, strict=True):
        s += ((p[0] - q[0]) ** 2 + (p[1] - q[1]) ** 2 + (p[2] - q[2]) ** 2) / 3.0
    return s / len(a)


def chroma_err_roi(a, b, w, x0, x1, y0, y1):
    def mean_rgb(img):
        acc = [0.0, 0.0, 0.0]
        n = 0
        for y in range(y0, y1):
            for x in range(x0, x1):
                p = img[y * w + x]
                acc[0] += p[0]; acc[1] += p[1]; acc[2] += p[2]
                n += 1
        s = max(sum(acc), 1e-8)
        return [c / s for c in acc]
    ca, cb = mean_rgb(a), mean_rgb(b)
    return max(abs(x - y) for x, y in zip(ca, cb))


def main():
    with tempfile.TemporaryDirectory(dir=ROOT / "tests") as tmp:
        tmp_p = Path(tmp)
        proc = subprocess.run(
            ["cargo", "run", "--quiet", "-p", "aether_render", "--features", "vulkan", "--example", "wave130_oidn", "--", tmp],
            cwd=ROOT, check=True, stdout=subprocess.PIPE, encoding="utf8",
        )
        rust = json.loads(proc.stdout)
        live(f"import struct\nfrom pathlib import Path\nout_dir={str(tmp_p)!r}\n" + PROBE)
        w, h = rust["width"], rust["height"]
        cyc_a, cyc_a_alpha = read_rgba_f32(tmp_p / "cycles_a.f32")
        cyc_b, cyc_b_alpha = read_rgba_f32(tmp_p / "cycles_b.f32")
        a_raw = read_rgb_f32(tmp_p / "scene_a_raw.f32")
        a_none = read_rgb_f32(tmp_p / "scene_a_none.f32")
        a_alb = read_rgb_f32(tmp_p / "scene_a_albedo.f32")
        a_an = read_rgb_f32(tmp_p / "scene_a_albedo_normal.f32")
        b_raw = read_rgb_f32(tmp_p / "scene_b_raw.f32")
        b_none = read_rgb_f32(tmp_p / "scene_b_none.f32")
        b_alb = read_rgb_f32(tmp_p / "scene_b_albedo.f32")
        b_an = read_rgb_f32(tmp_p / "scene_b_albedo_normal.f32")
        b_alpha = read_f32(tmp_p / "scene_b_alpha.f32")
        b_ref_alpha = read_f32(tmp_p / "scene_b_ref_alpha.f32")

        # Measure Cycles reference peaks & errors
        cyc_b_peak = max(c for px in cyc_b for c in px)
        a_raw_mse_cyc = mse(a_raw, cyc_a)
        a_none_mse_cyc = mse(a_none, cyc_a)
        a_alb_mse_cyc = mse(a_alb, cyc_a)
        a_an_mse_cyc = mse(a_an, cyc_a)
        b_raw_mse_cyc = mse(b_raw, cyc_b)
        b_none_mse_cyc = mse(b_none, cyc_b)
        b_alb_mse_cyc = mse(b_alb, cyc_b)
        b_an_mse_cyc = mse(b_an, cyc_b)

        # Red & blue floor regions vs Cycles chroma (below box, near border)
        red_chroma = chroma_err_roi(a_an, cyc_a, w, 24, 52, 68, 86)
        blue_chroma = chroma_err_roi(a_an, cyc_a, w, 76, 104, 68, 86)

        # Emitter ROI peak in Scene B (centered at x=-0.65, y=0)
        lamp_peak_raw = max(max(b_raw[y * w + x]) for y in range(36, 60) for x in range(28, 52))
        lamp_peak_oidn = max(max(b_an[y * w + x]) for y in range(36, 60) for x in range(28, 52))
        # Exact holdout pixel alpha comparison against Cycles (64 SPP vs 64 SPP) + 2 SPP OIDN preservation.
        alpha_max_err = max(abs(a - b) for a, b in zip(b_ref_alpha, cyc_b_alpha, strict=True))
        alpha_mismatch_px = sum(1 for a, b in zip(b_ref_alpha, cyc_b_alpha) if abs(a - b) > 0.12)
        interior_mismatch = sum(
            1 for i in range(w * h)
            if (cyc_b_alpha[i] == 0.0 and b_alpha[i] != 0.0)
            or (cyc_b_alpha[i] == 1.0 and b_alpha[i] != 1.0)
        )

        a_modes = {m["mode"]: m for m in rust["scene_a"]["modes"]}
        checks = {
            "scene_a_oidn_reduces_mse_vs_aether_ref": (
                all(m["mse_vs_aether_ref"] < rust["scene_a"]["raw_mse_vs_aether_ref"] for m in rust["scene_a"]["modes"]),
                dict(raw=rust["scene_a"]["raw_mse_vs_aether_ref"], modes=rust["scene_a"]["modes"], render_ms=rust["scene_a"]["render_ms"], hdr_planes_bytes=rust["hdr_planes_bytes"]),
            ),
            "scene_a_border_sharpness_and_cycles_chroma": (
                a_an_mse_cyc < a_raw_mse_cyc
                and a_modes["albedo_normal"]["border_grad"] > 0.5
                and red_chroma < 0.08
                and blue_chroma < 0.08,
                dict(mse_vs_cycles=dict(raw=a_raw_mse_cyc, none=a_none_mse_cyc, albedo=a_alb_mse_cyc, albedo_normal=a_an_mse_cyc),
                     red_chroma_err=red_chroma, blue_chroma_err=blue_chroma,
                     border_grad_raw=rust["scene_a"]["raw_border_grad"],
                     border_grad_oidn_an=a_modes["albedo_normal"]["border_grad"]),
            ),
            "scene_b_hdr_intensity_gt1_preserved": (
                lamp_peak_raw > 7.0 and lamp_peak_oidn > 7.0 and cyc_b_peak > 7.0
                and abs(lamp_peak_oidn - cyc_b_peak) < 0.5
                and all(m["peak"] > 7.0 for m in rust["scene_b"]["modes"]),
                dict(cycles_peak=cyc_b_peak, aether_raw_peak=lamp_peak_raw, aether_oidn_an_peak=lamp_peak_oidn,
                     modes=rust["scene_b"]["modes"], render_ms=rust["scene_b"]["render_ms"]),
            ),
            "scene_b_alpha_holdout_preserved_vs_cycles": (
                rust["scene_b"]["holdout_min_alpha"] == 0.0
                and rust["scene_b"]["solid_max_alpha"] == 1.0
                and all(m["alpha_preserved"] for m in rust["scene_b"]["modes"])
                and interior_mismatch == 0
                and alpha_mismatch_px <= 16
                and alpha_max_err < 0.25,
                dict(holdout_min=rust["scene_b"]["holdout_min_alpha"], solid_max=rust["scene_b"]["solid_max_alpha"],
                     interior_exterior_mismatch_px=interior_mismatch,
                     cycles_ref_alpha_mismatch_px=alpha_mismatch_px, ref_alpha_max_err=alpha_max_err,
                     mse_vs_cycles=dict(raw=b_raw_mse_cyc, none=b_none_mse_cyc, albedo=b_alb_mse_cyc, albedo_normal=b_an_mse_cyc)),
            ),
            "negative_cases_missing_helper_and_bad_planes": (
                all(rust["negatives"].values()),
                rust["negatives"],
            ),
        }
    report(130, checks)


if __name__ == "__main__":
    main()
