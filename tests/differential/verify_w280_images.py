"""Wave 280 differential verifier for pure-Rust image codecs (TGA, BMP, HDR, PNG) vs Blender 5.2.2 LTS."""
import json
import math
import os
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
TARGET_DIR = ROOT / "target" / "sub_io_dna"
REPORT = ROOT / "mapping" / "w280_images_parity_report.json"

EXPORT_SCRIPT = r'''
import bpy, json, os, sys
argv = sys.argv[sys.argv.index("--") + 1:]
out_dir = argv[0]
w, h = 19, 13  # non-multiple-of-4 width exercises BMP 24-bit row padding & TGA/PNG/HDR edges

img = bpy.data.images.new("w280_u8", w, h, alpha=True, float_buffer=False)
img.colorspace_settings.name = 'Non-Color'
px_u8 = []
for y in range(h):
    for x in range(w):
        # Include flat runs (exercises TGA/HDR RLE) + gradients (exercises PNG Sub filter)
        if x < 7:
            r, g, b, a = 32, 192, 96, 180
        else:
            r = (x * 13 + y * 5) % 256
            g = (y * 19 + 11) % 256
            b = ((x + y) * 11) % 256
            a = (x * 17 + y * 23) % 256
        px_u8.extend([r / 255.0, g / 255.0, b / 255.0, a / 255.0])
img.pixels.foreach_set(px_u8)

sc = bpy.context.scene
sc.view_settings.view_transform = 'Raw'
sc.view_settings.look = 'None'
sc.view_settings.exposure = 0.0
sc.view_settings.gamma = 1.0
sc.display_settings.display_device = 'sRGB'

def save(im, path, fmt, mode, depth='8'):
    sc.render.image_settings.file_format = fmt
    sc.render.image_settings.color_mode = mode
    sc.render.image_settings.color_depth = depth
    im.save_render(path, scene=sc)

save(img, os.path.join(out_dir, "bl_raw_rgb.tga"), "TARGA_RAW", "RGB")
save(img, os.path.join(out_dir, "bl_rle_rgba.tga"), "TARGA", "RGBA")
save(img, os.path.join(out_dir, "bl_rgb.bmp"), "BMP", "RGB")
save(img, os.path.join(out_dir, "bl_rgba.bmp"), "BMP", "RGBA")
save(img, os.path.join(out_dir, "bl_rgb.png"), "PNG", "RGB", "8")
save(img, os.path.join(out_dir, "bl_rgba.png"), "PNG", "RGBA", "8")

# Load back Blender's own saved files (using Non-Color) as ground truth for Blender->AETHER
def read_top_down_u8(path):
    im = bpy.data.images.load(path)
    im.colorspace_settings.name = 'Non-Color'
    buf = list(im.pixels[:])
    iw, ih = im.size[0], im.size[1]
    out = []
    for dy in range(ih):
        sy = ih - 1 - dy
        base = sy * iw * 4
        for x in range(iw):
            i = base + x * 4
            out.extend([round(buf[i] * 255.0), round(buf[i+1] * 255.0), round(buf[i+2] * 255.0), round(buf[i+3] * 255.0)])
    return {"w": iw, "h": ih, "rgba": out}

# HDR fixture (flat RLE run + arbitrary float values > 1.0)
hdr = bpy.data.images.new("w280_hdr", w, h, alpha=True, float_buffer=True)
px_hdr = []
for y in range(h):
    for x in range(w):
        if x < 9:
            r, g, b = 1.5, 0.25, 4.0
        else:
            r = 0.125 * (x - 8)
            g = 0.5 + y * 0.25
            b = 3.25
        px_hdr.extend([r, g, b, 1.0])
hdr.pixels.foreach_set(px_hdr)
save(hdr, os.path.join(out_dir, "bl_test.hdr"), "HDR", "RGB", "32")

def read_top_down_f32(path):
    im = bpy.data.images.load(path)
    buf = list(im.pixels[:])
    iw, ih = im.size[0], im.size[1]
    out = []
    for dy in range(ih):
        sy = ih - 1 - dy
        base = sy * iw * 4
        for x in range(iw):
            i = base + x * 4
            out.append([buf[i], buf[i+1], buf[i+2]])
    return {"w": iw, "h": ih, "rgb": out}

res = {
    "blender_version": bpy.app.version_string,
    "build_hash": bpy.app.build_hash.decode(),
    "bl_raw_rgb_tga": read_top_down_u8(os.path.join(out_dir, "bl_raw_rgb.tga")),
    "bl_rle_rgba_tga": read_top_down_u8(os.path.join(out_dir, "bl_rle_rgba.tga")),
    "bl_rgb_bmp": read_top_down_u8(os.path.join(out_dir, "bl_rgb.bmp")),
    "bl_rgba_bmp": read_top_down_u8(os.path.join(out_dir, "bl_rgba.bmp")),
    "bl_rgb_png": read_top_down_u8(os.path.join(out_dir, "bl_rgb.png")),
    "bl_rgba_png": read_top_down_u8(os.path.join(out_dir, "bl_rgba.png")),
    "bl_hdr": read_top_down_f32(os.path.join(out_dir, "bl_test.hdr")),
}
print("BLENDER_JSON:" + json.dumps(res))
'''

REIMPORT_SCRIPT = r'''
import bpy, json, os, sys
argv = sys.argv[sys.argv.index("--") + 1:]
out_dir = argv[0]

def read_top_down_u8(path):
    im = bpy.data.images.load(path)
    im.colorspace_settings.name = 'Non-Color'
    buf = list(im.pixels[:])
    iw, ih = im.size[0], im.size[1]
    out = []
    for dy in range(ih):
        sy = ih - 1 - dy
        base = sy * iw * 4
        for x in range(iw):
            i = base + x * 4
            out.extend([round(buf[i] * 255.0), round(buf[i+1] * 255.0), round(buf[i+2] * 255.0), round(buf[i+3] * 255.0)])
    return {"w": iw, "h": ih, "rgba": out}

def read_top_down_f32(path):
    im = bpy.data.images.load(path)
    buf = list(im.pixels[:])
    iw, ih = im.size[0], im.size[1]
    out = []
    for dy in range(ih):
        sy = ih - 1 - dy
        base = sy * iw * 4
        for x in range(iw):
            i = base + x * 4
            out.append([buf[i], buf[i+1], buf[i+2]])
    return {"w": iw, "h": ih, "rgb": out}

res = {
    "ae_raw_rgb_tga": read_top_down_u8(os.path.join(out_dir, "ae_raw_rgb.tga")),
    "ae_raw_td_rgb_tga": read_top_down_u8(os.path.join(out_dir, "ae_raw_td_rgb.tga")),
    "ae_rle_rgba_tga": read_top_down_u8(os.path.join(out_dir, "ae_rle_rgba.tga")),
    "ae_rle_bu_rgba_tga": read_top_down_u8(os.path.join(out_dir, "ae_rle_bu_rgba.tga")),
    "ae_rgb_bmp": read_top_down_u8(os.path.join(out_dir, "ae_rgb.bmp")),
    "ae_rgba_bmp": read_top_down_u8(os.path.join(out_dir, "ae_rgba.bmp")),
    "ae_rgb_png": read_top_down_u8(os.path.join(out_dir, "ae_rgb.png")),
    "ae_rgba_png": read_top_down_u8(os.path.join(out_dir, "ae_rgba.png")),
    "ae_rle_hdr": read_top_down_f32(os.path.join(out_dir, "ae_rle.hdr")),
    "ae_raw_hdr": read_top_down_f32(os.path.join(out_dir, "ae_raw.hdr")),
}
print("BLENDER_JSON:" + json.dumps(res))
'''


def run_blender(script_text, tmp_dir, tag):
    script_path = Path(tmp_dir) / f"{tag}.py"
    script_path.write_text(script_text, encoding="utf-8")
    env = os.environ.copy()
    env["PYTHONUTF8"] = "1"
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    env["TMP"] = str(ROOT / "tests")
    env["TEMP"] = str(ROOT / "tests")
    r = subprocess.run(
        [str(BLENDER), "--background", "--factory-startup", "--python-exit-code", "1",
         "--python", str(script_path), "--", str(tmp_dir)],
        cwd=ROOT, env=env, capture_output=True, text=True, check=False,
    )
    line = next((l for l in r.stdout.splitlines() if l.startswith("BLENDER_JSON:")), None)
    if r.returncode != 0 or line is None or "Error: script failed" in r.stderr or "Error: script failed" in r.stdout:
        print(r.stdout, r.stderr, file=sys.stderr)
        sys.exit(1)
    return json.loads(line[len("BLENDER_JSON:"):])


def make_bu_tga_raw_rgba(w, h):
    hdr = struct.pack("<BBBHHBHHHHBB", 0, 0, 2, 0, 0, 0, 0, 0, w, h, 32, 0x08)
    body = bytearray()
    for by in range(h):
        sy = h - 1 - by
        for x in range(w):
            body.extend([(x * 29 + sy * 7) % 256, (sy * 13) % 256, (x * 11) % 256, (x * 17 + 40) % 256])
    return bytes(hdr) + bytes(body)


def run():
    tmp_dir = tempfile.mkdtemp(prefix="w280_img_", dir=str(ROOT / "tests"))
    try:
        bl_exp = run_blender(EXPORT_SCRIPT, tmp_dir, "export")
        # Add synthetic bottom-up RGBA uncompressed TGA fixture
        bu_path = Path(tmp_dir) / "bl_raw_rgba_bu.tga"
        bu_bytes = make_bu_tga_raw_rgba(11, 7)
        bu_path.write_bytes(bu_bytes)
        expected_bu = []
        for dy in range(7):
            for x in range(11):
                expected_bu.extend([(x * 11) % 256, (dy * 13) % 256, (x * 29 + dy * 7) % 256, (x * 17 + 40) % 256])

        env = os.environ.copy()
        env["PYTHONUTF8"] = "1"
        env["CARGO_NET_OFFLINE"] = "true"
        reg = ROOT / "target" / "cargo-home" / "registry"
        if reg.exists():
            env["CARGO_HOME"] = str(ROOT / "target" / "cargo-home")
        r = subprocess.run(
            ["cargo", "run", "--offline", "--target-dir", str(TARGET_DIR),
             "-p", "aether_io", "--example", "w280_images", "--quiet", "--", tmp_dir],
            cwd=ROOT, env=env, capture_output=True, text=True, check=False,
        )
        if r.returncode != 0:
            print(r.stdout, r.stderr, file=sys.stderr)
            sys.exit(r.returncode)
        ae = json.loads(r.stdout.strip().splitlines()[-1])

        bl_imp = run_blender(REIMPORT_SCRIPT, tmp_dir, "reimport")

        checks = []

        def check(cid, ok, max_err=0.0, detail=None):
            checks.append({
                "id": cid,
                "status": "PASS" if ok else "FAIL",
                "max_abs_error": float(max_err),
                "detail": detail or {},
            })

        # 1. Blender -> AETHER exact u8 parity
        for bl_key, ae_key in [
            ("bl_raw_rgb_tga", "bl_tga_raw"),
            ("bl_rle_rgba_tga", "bl_tga_rle"),
            ("bl_rgb_bmp", "bl_bmp_rgb"),
            ("bl_rgba_bmp", "bl_bmp_rgba"),
            ("bl_rgb_png", "bl_png_rgb"),
            ("bl_rgba_png", "bl_png_rgba"),
        ]:
            ref = bl_exp[bl_key]
            got = ae[ae_key]
            err = max(abs(a - b) for a, b in zip(ref["rgba"], got["rgba"]))
            check(f"images.bl_to_ae.{bl_key}", ref["w"] == got["width"] and ref["h"] == got["height"] and err == 0,
                  err, {"dims": [got["width"], got["height"]], "has_alpha": got["has_alpha"]})

        # Bottom-up RGBA TGA check
        bu_err = max(abs(a - b) for a, b in zip(expected_bu, ae["bl_tga_bu"]["rgba"]))
        check("images.tga_bottom_up_rgba_decode", ae["bl_tga_bu"]["width"] == 11 and ae["bl_tga_bu"]["height"] == 7 and bu_err == 0, bu_err)

        # 2. AETHER -> Blender exact u8 round-trip parity
        for bl_key, ref_key in [
            ("ae_raw_rgb_tga", "bl_raw_rgb_tga"),
            ("ae_raw_td_rgb_tga", "bl_raw_rgb_tga"),
            ("ae_rle_rgba_tga", "bl_rle_rgba_tga"),
            ("ae_rgb_bmp", "bl_rgb_bmp"),
            ("ae_rgba_bmp", "bl_rgba_bmp"),
            ("ae_rgb_png", "bl_rgb_png"),
            ("ae_rgba_png", "bl_rgba_png"),
        ]:
            ref = bl_exp[ref_key]
            got = bl_imp[bl_key]
            err = max(abs(a - b) for a, b in zip(ref["rgba"], got["rgba"]))
            check(f"images.ae_to_bl.{bl_key}", ref["w"] == got["w"] and ref["h"] == got["h"] and err == 0,
                  err, {"dims": [got["w"], got["h"]]})

        bu_rt_err = max(abs(a - b) for a, b in zip(expected_bu, bl_imp["ae_rle_bu_rgba_tga"]["rgba"]))
        check("images.ae_to_bl.tga_rle_bottom_up_rgba", bu_rt_err == 0, bu_rt_err)

        # 3. Radiance HDR round-trip (Blender -> AETHER and AETHER -> Blender, both RLE & raw)
        hdr_bl = bl_exp["bl_hdr"]["rgb"]
        hdr_ae = ae["bl_hdr"]["rgb"]
        hdr_bl_ae_err = max(abs(a[c] - b[c]) for a, b in zip(hdr_bl, hdr_ae) for c in range(3))
        hdr_ae_bl_rle_err = max(abs(a[c] - b[c]) for a, b in zip(hdr_bl, bl_imp["ae_rle_hdr"]["rgb"]) for c in range(3))
        hdr_ae_bl_raw_err = max(abs(a[c] - b[c]) for a, b in zip(hdr_bl, bl_imp["ae_raw_hdr"]["rgb"]) for c in range(3))
        check("images.bl_to_ae.hdr_rgbe", hdr_bl_ae_err <= 1e-6, hdr_bl_ae_err,
              {"rle_bytes": ae["hdr_rle_bytes"], "raw_bytes": ae["hdr_raw_bytes"]})
        check("images.ae_to_bl.hdr_rle", hdr_ae_bl_rle_err <= 1e-6 and ae["hdr_rle_bytes"] < ae["hdr_raw_bytes"],
              hdr_ae_bl_rle_err, {"rle_bytes": ae["hdr_rle_bytes"], "raw_bytes": ae["hdr_raw_bytes"]})
        check("images.ae_to_bl.hdr_raw", hdr_ae_bl_raw_err <= 1e-6, hdr_ae_bl_raw_err)

        # 4. Self round-trips and hardening guards
        for k, v in ae["self_roundtrip"].items():
            check(f"images.self_roundtrip.{k}", v is True, 0.0)
        for k, v in ae["guards"].items():
            check(f"images.guard.{k}", v is True, 0.0)

        passed = sum(1 for c in checks if c["status"] == "PASS")
        failed = len(checks) - passed
        report = {
            "wave": "W280",
            "suite": "io_images_pure_rust_parity",
            "blender_version": bl_exp["blender_version"],
            "build_hash": bl_exp["build_hash"],
            "passed": passed,
            "failed": failed,
            "total": len(checks),
            "max_abs_error": max((c["max_abs_error"] for c in checks if math.isfinite(c["max_abs_error"])), default=0.0),
            "out_of_scope_formats": ["AVIF", "JPEG2000", "WebP", "JPEG", "TIFF", "CINEON", "IRIS", "FFMPEG", "PPM", "PFM"],
            "checks": checks,
        }
        REPORT.write_text(json.dumps(report, indent=2), encoding="utf-8")
        print(f"W280 images parity: {passed}/{len(checks)} PASS, failed={failed}, max_abs_error={report['max_abs_error']:.3e}")
        for c in checks:
            if c["status"] != "PASS":
                print(f"  FAIL {c['id']}: err={c['max_abs_error']} {c['detail']}")
        sys.exit(0 if failed == 0 else 1)
    finally:
        shutil.rmtree(tmp_dir, ignore_errors=True)


if __name__ == "__main__":
    run()
