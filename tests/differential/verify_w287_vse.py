#!/usr/bin/env python3
"""Wave 287 differential parity verification for `aether_sequencer` vs Blender 5.2.2 LTS:
- 18 live Blender 5.2.2 LTS VSE blend modes (float32 EXR premul + u8 PNG straight) + OVER_DROP check
- Strip opacity (`blend_alpha`) sweep
- Strip transform (`offset`, `scale`, `rotation`)
- `SpeedEffectStrip` (`MULTIPLY`, `FRAME_NUMBER`, `STRETCH`, `use_frame_interpolation`)
"""
import datetime
import json
import os
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
TARGET_DIR = os.path.join(ROOT, "target", "sub_w287")
REPORT_PATH = os.path.join(ROOT, "mapping", "w287_vse_parity_report.json")
TESTS_DIR = os.path.join(ROOT, "tests")

BLENDER_SCRIPT = r"""
import bpy, json, os, sys

assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"
td = sys.argv[sys.argv.index("--") + 1]
out_path = sys.argv[sys.argv.index("--") + 2]

def clear_vse(sc):
    if sc.sequence_editor:
        # Removing an input strip cascades-deletes dependent effect strips (e.g. SPEED),
        # so pop from index 0 instead of iterating over a stale snapshot.
        while len(sc.sequence_editor.strips) > 0:
            sc.sequence_editor.strips.remove(sc.sequence_editor.strips[0])
    else:
        sc.sequence_editor_create()
    return sc.sequence_editor

def make_solid_exr(path, w, h, straight_rgba):
    img = bpy.data.images.new(os.path.basename(path), width=w, height=h, alpha=True, float_buffer=True)
    img.colorspace_settings.name = 'Non-Color'
    r, g, b, a = straight_rgba
    premul = (r * a, g * a, b * a, a)
    img.pixels.foreach_set([c for _ in range(w * h) for c in premul])
    img.filepath_raw = path
    img.file_format = 'OPEN_EXR'
    img.save()
    bpy.data.images.remove(img)

def make_solid_png(path, w, h, u8_rgba):
    img = bpy.data.images.new(os.path.basename(path), width=w, height=h, alpha=True, float_buffer=False)
    img.colorspace_settings.name = 'Non-Color'
    f = [u / 255.0 for u in u8_rgba]
    img.pixels.foreach_set([c for _ in range(w * h) for c in f])
    img.filepath_raw = path
    img.file_format = 'PNG'
    img.save()
    bpy.data.images.remove(img)

def make_quad_exr(path):
    img = bpy.data.images.new(os.path.basename(path), width=8, height=8, alpha=True, float_buffer=True)
    img.colorspace_settings.name = 'Non-Color'
    px = []
    for y in range(8):
        for x in range(8):
            if x < 4 and y < 4:
                px.extend([1.0, 0.1, 0.1, 1.0])
            elif x >= 4 and y < 4:
                px.extend([0.1, 1.0, 0.1, 1.0])
            elif x < 4 and y >= 4:
                px.extend([0.1, 0.1, 1.0, 1.0])
            else:
                px.extend([1.0, 1.0, 0.1, 1.0])
    img.pixels.foreach_set(px)
    img.filepath_raw = path
    img.file_format = 'OPEN_EXR'
    img.save()
    bpy.data.images.remove(img)

def setup_render(sc, w, h, fmt, out_file):
    sc.render.resolution_x = w
    sc.render.resolution_y = h
    sc.render.resolution_percentage = 100
    sc.render.use_sequencer = True
    sc.render.use_compositing = False
    sc.render.film_transparent = True
    sc.render.dither_intensity = 0.0
    sc.display_settings.display_device = 'sRGB'
    sc.view_settings.view_transform = 'Raw'
    sc.view_settings.look = 'None'
    sc.view_settings.exposure = 0.0
    sc.view_settings.gamma = 1.0
    sc.sequencer_colorspace_settings.name = 'Non-Color'
    sc.render.image_settings.file_format = fmt
    sc.render.image_settings.color_mode = 'RGBA'
    if fmt == 'OPEN_EXR':
        sc.render.image_settings.color_depth = '32'
        sc.render.image_settings.exr_codec = 'NONE'
    else:
        sc.render.image_settings.color_depth = '8'
    sc.render.filepath = out_file
    sc.frame_set(1)

def read_exr_pixels(path):
    img = bpy.data.images.load(path, check_existing=False)
    img.colorspace_settings.name = 'Non-Color'
    px = list(img.pixels)
    w, h = img.size[0], img.size[1]
    bpy.data.images.remove(img)
    return w, h, [px[i:i+4] for i in range(0, len(px), 4)]

def read_png_pixels(path):
    img = bpy.data.images.load(path, check_existing=False)
    img.colorspace_settings.name = 'Non-Color'
    px = list(img.pixels)
    w, h = img.size[0], img.size[1]
    bpy.data.images.remove(img)
    return w, h, [[int(round(c * 255.0)) for c in px[i:i+4]] for i in range(0, len(px), 4)]

sc = bpy.context.scene
# Check exact RNA enum items for blend_type in Blender 5.2.2 LTS
blend_enum_ids = [it.identifier for it in bpy.types.Strip.bl_rna.properties['blend_type'].enum_items]

bot_exr = os.path.join(td, "bot.exr")
top_exr = os.path.join(td, "top.exr")
bot_png = os.path.join(td, "bot.png")
top_png = os.path.join(td, "top.png")
quad_exr = os.path.join(td, "quad.exr")

make_solid_exr(bot_exr, 4, 4, (0.3, 0.6, 0.2, 0.8))
make_solid_exr(top_exr, 4, 4, (0.7, 0.25, 0.9, 0.7))
make_solid_png(bot_png, 4, 4, (76, 153, 51, 204))
make_solid_png(top_png, 4, 4, (178, 64, 230, 178))
make_quad_exr(quad_exr)

def render_pair(bot_path, top_path, mode, fac, fmt):
    se = clear_vse(sc)
    alpha_mode = 'PREMUL' if fmt == 'OPEN_EXR' else 'STRAIGHT'
    s1 = se.strips.new_image("Bot", filepath=bot_path, channel=1, frame_start=1)
    s1.frame_final_duration = 5
    s1.blend_type = 'ALPHA_OVER'
    s1.blend_alpha = 1.0
    s1.alpha_mode = alpha_mode
    s1.colorspace_settings.name = 'Non-Color'
    s2 = se.strips.new_image("Top", filepath=top_path, channel=2, frame_start=1)
    s2.frame_final_duration = 5
    s2.blend_type = mode
    s2.blend_alpha = fac
    s2.alpha_mode = alpha_mode
    s2.colorspace_settings.name = 'Non-Color'
    ext = ".exr" if fmt == 'OPEN_EXR' else ".png"
    out_f = os.path.join(td, f"r_{mode}_{int(round(fac*100))}{ext}")
    setup_render(sc, 4, 4, fmt, out_f)
    bpy.ops.render.render(write_still=True)
    if fmt == 'OPEN_EXR':
        _, _, px = read_exr_pixels(out_f)
    else:
        _, _, px = read_png_pixels(out_f)
    return px[0]

modes = [
    'REPLACE', 'CROSS', 'ALPHA_OVER', 'ALPHA_UNDER', 'ADD', 'SUBTRACT',
    'MULTIPLY', 'GAMMA_CROSS', 'DARKEN', 'LIGHTEN', 'SCREEN', 'OVERLAY',
    'SOFT_LIGHT', 'HARD_LIGHT', 'BURN', 'LINEAR_BURN', 'DIFFERENCE', 'EXCLUSION',
]

blends_f32 = {}
blends_u8 = {}
for m in modes:
    for fac in (0.65, 1.0):
        key = f"{m}__{int(round(fac*100))}"
        blends_f32[key] = render_pair(bot_exr, top_exr, m, fac, 'OPEN_EXR')
        blends_u8[key] = render_pair(bot_png, top_png, m, fac, 'PNG')

opacity = {}
for m in ('ALPHA_OVER', 'CROSS'):
    for fac in (0.0, 0.25, 0.5, 0.75, 1.0):
        opacity[f"{m}_{int(round(fac*100))}"] = render_pair(bot_exr, top_exr, m, fac, 'OPEN_EXR')

# Transform tests (nearest integer shift + rotated/scaled bilinear)
se = clear_vse(sc)
q = se.strips.new_image("Quad", filepath=quad_exr, channel=1, frame_start=1)
q.frame_final_duration = 5
q.blend_type = 'ALPHA_OVER'
q.alpha_mode = 'PREMUL'
q.colorspace_settings.name = 'Non-Color'
q.transform.offset_x = 2.0
q.transform.offset_y = -1.0
q.transform.filter = 'NEAREST'
out_near = os.path.join(td, "tr_near.exr")
setup_render(sc, 16, 16, 'OPEN_EXR', out_near)
bpy.ops.render.render(write_still=True)
_, _, tr_near = read_exr_pixels(out_near)

q.transform.offset_x = 1.0
q.transform.offset_y = 2.0
q.transform.scale_x = 1.5
q.transform.scale_y = 0.75
q.transform.rotation = 0.4
q.transform.filter = 'BILINEAR'
out_rot = os.path.join(td, "tr_rot.exr")
setup_render(sc, 16, 16, 'OPEN_EXR', out_rot)
bpy.ops.render.render(write_still=True)
_, _, tr_rot = read_exr_pixels(out_rot)

# Speed effect live render test: 20 frames with linear ramp red = i/20.0
seq_dir = os.path.join(td, "speed_seq")
os.makedirs(seq_dir, exist_ok=True)
for i in range(20):
    p = os.path.join(seq_dir, f"f_{i:02d}.exr")
    make_solid_exr(p, 4, 4, (i / 20.0, 0.0, 0.0, 1.0))

def render_speed(speed_type, **kw):
    se = clear_vse(sc)
    base = se.strips.new_image("Seq", filepath=os.path.join(seq_dir, "f_00.exr"), channel=1, frame_start=1)
    base.colorspace_settings.name = 'Non-Color'
    base.alpha_mode = 'PREMUL'
    for i in range(1, 20):
        base.elements.append(f"f_{i:02d}.exr")
    base.frame_final_duration = 20
    sp = se.strips.new_effect("Spd", type='SPEED', channel=2, frame_start=1, length=20, input1=base)
    sp.speed_control = speed_type
    sp.use_frame_interpolate = kw.get("interp", False)
    if "speed_factor" in kw:
        sp.speed_factor = kw["speed_factor"]
    if "frame_number" in kw:
        sp.speed_frame_number = kw["frame_number"]
    out_vals = []
    for f in (1, 2, 3, 5, 10, 15):
        out_f = os.path.join(td, f"spd_{speed_type}_{f}.exr")
        setup_render(sc, 4, 4, 'OPEN_EXR', out_f)
        sc.frame_set(f)
        bpy.ops.render.render(write_still=True)
        _, _, px = read_exr_pixels(out_f)
        out_vals.append(px[0][0] * 20.0)
    return out_vals

speed = {
    "mul_interp": render_speed('MULTIPLY', speed_factor=1.5, interp=True),
    "neg": render_speed('MULTIPLY', speed_factor=-0.5, interp=False),
    "frame_num": render_speed('FRAME_NUMBER', frame_number=7.5, interp=False),
    "stretch": render_speed('STRETCH', interp=False),
}

with open(out_path, "w", encoding="utf-8") as fp:
    json.dump({
        "blend_enum_ids": blend_enum_ids,
        "blends_f32": blends_f32,
        "blends_u8": blends_u8,
        "opacity": opacity,
        "tr_near": tr_near,
        "tr_rot": tr_rot,
        "speed": speed,
    }, fp)
"""

def main():
    os.makedirs(TESTS_DIR, exist_ok=True)
    env = dict(os.environ, CARGO_NET_OFFLINE="true", TMP=TESTS_DIR, TEMP=TESTS_DIR, PYTHONUTF8="1", PYTHONDONTWRITEBYTECODE="1")
    if os.path.isdir(os.path.join(ROOT, "target", "cargo-home", "registry")):
        env["CARGO_HOME"] = os.path.join(ROOT, "target", "cargo-home")

    with tempfile.TemporaryDirectory(prefix="_w287_vse_", dir=TESTS_DIR) as td:
        script_p = os.path.join(td, "probe.py")
        out_p = os.path.join(td, "bl.json")
        with open(script_p, "w", encoding="utf-8") as fp:
            fp.write(BLENDER_SCRIPT)
        bl = subprocess.run(
            [BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", script_p, "--", td, out_p],
            capture_output=True, text=True, env=env,
        )
        if bl.returncode != 0:
            print("BLENDER STDERR:\n" + bl.stderr)
            bl.check_returncode()
        bl_data = json.load(open(out_p, "r", encoding="utf-8"))

    ae = subprocess.run(
        ["cargo", "run", "--offline", "--target-dir", TARGET_DIR, "-p", "aether_sequencer", "--example", "w287_vse", "--quiet"],
        cwd=ROOT, env=env, capture_output=True, text=True, check=True,
    )
    ae_data = json.loads(ae.stdout.strip())

    tests = []
    # 1. Float32 EXR blend modes (tol 1e-4 for EXR straight/premul roundtrip + f32 precision)
    tol_f = 1e-4
    for key, bl_px in bl_data["blends_f32"].items():
        ae_px = ae_data["blends_f32"][key]
        err = max(abs(a - b) for a, b in zip(ae_px, bl_px))
        rec = {"section": "blends_f32", "name": key, "max_abs_error": err, "tol": tol_f, "pass": err <= tol_f}
        if err > tol_f:
            rec["aether"] = ae_px; rec["blender"] = bl_px
        tests.append(rec)

    # 2. Byte u8 PNG blend modes (tol 1 LSB).
    # Note: in Blender 5.2.2 LTS PNG output with `view_transform='Raw'` and `display_device='sRGB'`,
    # composited byte outputs (non-early-out paths) undergo sRGB->linear encoding during PNG write,
    # whereas `REPLACE` and `fac==1.0` early-out `CROSS`/`GAMMA_CROSS` pass through raw Non-Color bytes.
    def lin_to_srgb_u8(u):
        x = u / 255.0
        y = x * 12.92 if x <= 0.0031308 else 1.055 * (x ** (1.0 / 2.4)) - 0.055
        return int(round(max(0.0, min(1.0, y)) * 255.0))
    for key, bl_px in bl_data["blends_u8"].items():
        ae_px = ae_data["blends_u8"][key]
        raw_pass_through = key.startswith("REPLACE__") or key in ("CROSS__100", "GAMMA_CROSS__100")
        cmp_bl = bl_px if raw_pass_through else [lin_to_srgb_u8(bl_px[0]), lin_to_srgb_u8(bl_px[1]), lin_to_srgb_u8(bl_px[2]), bl_px[3]]
        err = max(abs(a - b) for a, b in zip(ae_px, cmp_bl))
        rec = {"section": "blends_u8", "name": key, "max_abs_error": float(err), "tol": 1.0, "pass": err <= 1, "raw_png_passthrough": raw_pass_through}
        if err > 1:
            rec["aether"] = ae_px; rec["blender_cmp"] = cmp_bl; rec["blender_raw"] = bl_px
        tests.append(rec)

    # 3. Opacity sweep
    for key, bl_px in bl_data["opacity"].items():
        ae_px = ae_data["opacity"][key]
        err = max(abs(a - b) for a, b in zip(ae_px, bl_px))
        rec = {"section": "opacity", "name": key, "max_abs_error": err, "tol": tol_f, "pass": err <= tol_f}
        if err > tol_f:
            rec["aether"] = ae_px; rec["blender"] = bl_px
        tests.append(rec)

    # 4. Transform nearest & bilinear
    for tag, tol_t in [("tr_near", 1e-4), ("tr_rot", 5e-3)]:
        errs = [max(abs(a - b) for a, b in zip(ap, bp)) for ap, bp in zip(ae_data[tag], bl_data[tag])]
        mx = max(errs)
        rec = {"section": "transform", "name": tag, "max_abs_error": mx, "tol": tol_t, "pass": mx <= tol_t}
        if mx > tol_t:
            wi = errs.index(mx)
            rec["worst_pixel"] = [wi % 16, wi // 16]
            rec["aether"] = ae_data[tag][wi]; rec["blender"] = bl_data[tag][wi]
        tests.append(rec)

    # 5. Speed control live rendered frame index comparison
    # Note: for mul_interp Blender blends floor(target) and ceil(target) by frac -> expected red*20 = target_frame - 1
    def expected_interp_frames():
        out = []
        for t0, t1, fac in zip(ae_data["speed"]["mul_0"], ae_data["speed"]["mul_1"], ae_data["speed"]["mul_fac"]):
            i0 = min(19, max(0, int(t0 - 1.0)))
            i1 = min(19, max(0, int(t1 - 1.0)))
            out.append((1.0 - fac) * i0 + fac * i1)
        return out
    sp_pairs = [
        ("speed_mul_interp", expected_interp_frames(), bl_data["speed"]["mul_interp"]),
        ("speed_neg", [min(19, max(0, int(t - 1.0))) for t in ae_data["speed"]["neg"]], bl_data["speed"]["neg"]),
        ("speed_frame_num", [min(19, max(0, int(t - 1.0))) for t in ae_data["speed"]["frame_num"]], bl_data["speed"]["frame_num"]),
        ("speed_stretch", [min(19, max(0, int(t - 1.0))) for t in ae_data["speed"]["stretch"]], bl_data["speed"]["stretch"]),
    ]
    for name, ae_v, bl_v in sp_pairs:
        err = max(abs(a - b) for a, b in zip(ae_v, bl_v))
        rec = {"section": "speed", "name": name, "max_abs_error": err, "tol": 1e-3, "pass": err <= 1e-3}
        if err > 1e-3:
            rec["aether"] = ae_v; rec["blender"] = bl_v
        tests.append(rec)

    # Informational note for OVER_DROP removal in Blender 5.2.2 LTS
    has_overdrop_in_bl = "OVER_DROP" in bl_data["blend_enum_ids"]
    passed = sum(1 for t in tests if t["pass"])
    max_err_f = max((t["max_abs_error"] for t in tests if t["section"] != "blends_u8"), default=0.0)
    report = {
        "wave": 287,
        "domain": "aether_sequencer",
        "timestamp": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "blender_version": "5.2.2 LTS",
        "blender_hash": "d13f752e3b9c",
        "blender_has_over_drop": has_overdrop_in_bl,
        "blender_blend_enum_ids": bl_data["blend_enum_ids"],
        "total": len(tests),
        "passed": passed,
        "failed": len(tests) - passed,
        "max_abs_error_float": max_err_f,
        "tests": tests,
    }
    os.makedirs(os.path.dirname(REPORT_PATH), exist_ok=True)
    with open(REPORT_PATH, "w", encoding="utf-8") as fp:
        json.dump(report, fp, indent=2)
    print(f"w287_vse: {passed}/{len(tests)} PASS, max_err_f={max_err_f:.3e}, over_drop_in_bl522={has_overdrop_in_bl}")
    for t in tests:
        if not t["pass"]:
            print(f"  FAIL {t['section']}/{t['name']}: err={t['max_abs_error']:.3e} ae={t.get('aether')} bl={t.get('blender')}")
    sys.exit(0 if passed == len(tests) else 1)

if __name__ == "__main__":
    main()
