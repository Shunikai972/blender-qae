#!/usr/bin/env python3
"""Wave 282 differential parity verification for `aether_sequencer` vs Blender 5.2.2 LTS."""
import datetime
import json
import os
import shutil
import struct
import subprocess
import sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
TARGET_DIR = os.path.join(ROOT, "target", "sub_io_dna")
RUST_BIN = os.path.join(TARGET_DIR, "debug", "examples", "w282_vse.exe")
REPORT_PATH = os.path.join(ROOT, "mapping", "w282_vse_parity_report.json")
TESTS_DIR = os.path.join(ROOT, "tests")

def build_avi_bgr24(path, w, h, n_frames, fps=24):
    stride = (w * 3 + 3) & ~3
    size = stride * h
    def chunk(tag, body):
        pad = b"\x00" if (len(body) & 1) else b""
        return tag + struct.pack("<I", len(body)) + body + pad
    def lst(kind, children):
        return chunk(b"LIST", kind + b"".join(children))
    avih = bytearray(56)
    struct.pack_into("<I", avih, 0, round(1_000_000 / fps))
    struct.pack_into("<I", avih, 16, n_frames)
    struct.pack_into("<I", avih, 24, 1)
    struct.pack_into("<I", avih, 32, w)
    struct.pack_into("<I", avih, 36, h)
    strh = bytearray(56)
    strh[0:4] = b"vids"; strh[4:8] = b"DIB "
    struct.pack_into("<I", strh, 20, 1)
    struct.pack_into("<I", strh, 24, fps)
    struct.pack_into("<I", strh, 32, n_frames)
    struct.pack_into("<I", strh, 36, size)
    strf = bytearray(40)
    struct.pack_into("<IiiHH", strf, 0, 40, w, h, 1, 24)
    struct.pack_into("<I", strf, 20, size)
    movi_items = []
    for f in range(n_frames):
        buf = bytearray(size)
        for y in range(h):
            for x in range(w):
                b = (f * 37 + y * 29 + x * 19 + 11) & 0xFF
                g = (f * 13 + y * 43 + x * 7 + 53) & 0xFF
                r = (f * 59 + y * 11 + x * 31 + 101) & 0xFF
                i = y * stride + x * 3
                buf[i:i+3] = bytes((b, g, r))
        movi_items.append(chunk(b"00db", bytes(buf)))
    body = b"AVI " + lst(b"hdrl", [chunk(b"avih", bytes(avih)), lst(b"strl", [chunk(b"strh", bytes(strh)), chunk(b"strf", bytes(strf))])]) + lst(b"movi", movi_items)
    open(path, "wb").write(chunk(b"RIFF", body))

def srgb_to_linear(u8_val):
    c = u8_val / 255.0
    if c <= 0.04045:
        return c / 12.92
    return ((c + 0.055) / 1.055) ** 2.4

BLENDER_SCRIPT = r"""
import bpy, json, os, sys
td = sys.argv[sys.argv.index("--") + 1]
out_path = sys.argv[sys.argv.index("--") + 2]
avi_paths = sys.argv[sys.argv.index("--") + 3:]

def clear_vse(sc):
    if sc.sequence_editor:
        for s in list(sc.sequence_editor.strips):
            sc.sequence_editor.strips.remove(s)
    else:
        sc.sequence_editor_create()
    return sc.sequence_editor

def strip_bounds(s):
    return int(s.frame_final_start), int(s.frame_final_end)

def seq_override():
    sc = bpy.context.scene
    if hasattr(bpy.context.workspace, "sequencer_scene"):
        bpy.context.workspace.sequencer_scene = sc
    win = bpy.context.window
    area = next((a for a in win.screen.areas if a.type == 'SEQUENCE_EDITOR'), None)
    if area is None:
        area = win.screen.areas[0]
        area.type = 'SEQUENCE_EDITOR'
    sp = area.spaces.active
    sp.view_type = 'SEQUENCER'
    region = next((r for r in area.regions if r.type == 'WINDOW'), area.regions[-1])
    return bpy.context.temp_override(window=win, screen=win.screen, area=area, space_data=sp, region=region, scene=sc)

res = {"blender_version": bpy.app.version_string}
sc = bpy.context.scene
sc.render.fps = 24

# 1. Timeline queries
se = clear_vse(sc)
a = se.strips.new_effect("A", type='COLOR', channel=3, frame_start=1, length=10)
b = se.strips.new_effect("B", type='COLOR', channel=1, frame_start=5, length=10)
c = se.strips.new_effect("C", type='COLOR', channel=2, frame_start=11, length=5)
def active_at(f):
    rows = [s for s in se.strips if s.frame_final_start <= f < s.frame_final_end]
    rows.sort(key=lambda s: s.channel)
    return [s.name for s in rows]
cuts = sorted({x for s in se.strips for x in (int(s.frame_final_start), int(s.frame_final_end))})
res["timeline"] = {
    "active_f5": active_at(5),
    "active_f11": active_at(11),
    "active_f16": active_at(16),
    "total_dur": max(int(s.frame_final_end) for s in se.strips),
    "cuts": cuts,
}

# 2. duplicate_move on Color strips
se = clear_vse(sc)
c1 = se.strips.new_effect("Color.001", type='COLOR', channel=1, frame_start=1, length=10)
c1.blend_alpha = 0.75; c1.select = True
o1 = se.strips.new_effect("Other", type='COLOR', channel=2, frame_start=3, length=10)
o1.blend_alpha = 0.75; o1.select = True
with seq_override():
    bpy.ops.sequencer.duplicate_move(TRANSFORM_OT_seq_slide={"value": (20, 1)})
res["dup"] = {
    "strips": [{"name": s.name, "ch": s.channel, "start": int(s.frame_final_start), "end": int(s.frame_final_end), "opacity": float(s.blend_alpha)} for s in se.strips],
}

# 3. select_handles across all 6 modes
def test_handles(side):
    se = clear_vse(sc)
    for name, ch, st in [("L", 1, 1), ("C", 1, 11), ("R", 1, 21), ("Far", 1, 31), ("Ch2", 2, 21)]:
        s = se.strips.new_effect(name, type='COLOR', channel=ch, frame_start=st, length=10)
        s.select = (name == "C")
        s.select_left_handle = False
        s.select_right_handle = False
    with seq_override():
        bpy.ops.sequencer.select_handles(side=side)
    return {
        "strips": sorted(s.name for s in se.strips if s.select),
        "left": sorted(s.name for s in se.strips if s.select_left_handle),
        "right": sorted(s.name for s in se.strips if s.select_right_handle),
    }
res["handles"] = {side: test_handles(side) for side in ["LEFT", "RIGHT", "BOTH", "LEFT_NEIGHBOR", "RIGHT_NEIGHBOR", "BOTH_NEIGHBORS"]}

# 4. select_all modes
def test_select_all(action, sel_c=True):
    se = clear_vse(sc)
    for name, ch, st in [("L", 1, 1), ("C", 1, 11), ("R", 1, 21), ("Far", 1, 31), ("Ch2", 2, 21)]:
        s = se.strips.new_effect(name, type='COLOR', channel=ch, frame_start=st, length=10)
        s.select = (sel_c and name == "C")
    with seq_override():
        bpy.ops.sequencer.select_all(action=action)
    return sorted(s.name for s in se.strips if s.select)
res["select_all"] = {
    "SELECT": test_select_all("SELECT", True),
    "DESELECT": test_select_all("DESELECT", True),
    "INVERT": test_select_all("INVERT", True),
    "TOGGLE_NONEMPTY": test_select_all("TOGGLE", True),
    "TOGGLE_EMPTY": test_select_all("TOGGLE", False),
}

# 5. AVI movie decode + PNG RGB exact bytes (orig & deinterlace) + 32-bit RGBA Raw OpenEXR
res["avis"] = []
for idx, ap in enumerate(avi_paths):
    se = clear_vse(sc)
    mv = se.strips.new_movie("Mov", filepath=ap, channel=1, frame_start=1)
    if hasattr(mv, "colorspace_settings"):
        mv.colorspace_settings.name = 'Non-Color'
    w, h = int(mv.elements[0].orig_width), int(mv.elements[0].orig_height)
    nframes = int(mv.frame_duration)
    fps = float(mv.fps)
    # Blender enforces a minimum render height of 4px; render at max(h, 4) and extract centered rows.
    rh = max(h, 4)
    y0 = (rh - h) // 2
    sc.render.resolution_x = w; sc.render.resolution_y = rh; sc.render.resolution_percentage = 100
    sc.render.dither_intensity = 0.0
    sc.view_settings.view_transform = 'Raw'
    sc.render.image_settings.file_format = 'PNG'
    sc.render.image_settings.color_mode = 'RGB'
    sc.render.image_settings.color_depth = '8'
    orig_hex, filt_hex, exr_pixels = [], [], []
    for deint in (False, True):
        mv.use_deinterlace = deint
        for fi in range(nframes):
            sc.frame_set(fi + 1)
            out_png = os.path.join(td, f"avi_{idx}_{int(deint)}_{fi}.png")
            sc.render.filepath = out_png
            bpy.ops.render.render(write_still=True)
            img = bpy.data.images.load(out_png, check_existing=False)
            img.colorspace_settings.name = 'Non-Color'
            px = list(img.pixels)
            rgb = bytearray()
            for y in range(y0, y0 + h):
                for x in range(w):
                    p = y * w + x
                    rgb.append(round(px[p*4] * 255.0))
                    rgb.append(round(px[p*4+1] * 255.0))
                    rgb.append(round(px[p*4+2] * 255.0))
            bpy.data.images.remove(img)
            if deint:
                filt_hex.append(rgb.hex())
            else:
                orig_hex.append(rgb.hex())
    # Also render frame 0 to 32-bit float RGBA OpenEXR (Raw)
    mv.use_deinterlace = False
    sc.render.image_settings.file_format = 'OPEN_EXR'
    sc.render.image_settings.color_mode = 'RGBA'
    sc.render.image_settings.color_depth = '32'
    sc.frame_set(1)
    out_exr = os.path.join(td, f"avi_{idx}.exr")
    sc.render.filepath = out_exr
    bpy.ops.render.render(write_still=True)
    imge = bpy.data.images.load(out_exr, check_existing=False)
    epx = list(imge.pixels)
    exr_pixels = []
    for y in range(y0, y0 + h):
        start = y * w * 4
        exr_pixels.extend(epx[start:start + w * 4])
    bpy.data.images.remove(imge)
    res["avis"].append({"path": ap.replace("\\", "/"), "w": w, "h": h, "fps": fps, "frames": nframes, "orig": orig_hex, "filt": filt_hex, "exr_f0": exr_pixels})

# 6. Reference-only Blender VSE Color strip 32-bit RGBA Raw EXR probe
se = clear_vse(sc)
col = se.strips.new_effect("Col", type='COLOR', channel=1, frame_start=1, length=4)
col.color = (0.25, 0.5, 0.75); col.blend_alpha = 0.5
sc.render.resolution_x = 4; sc.render.resolution_y = 4
sc.render.image_settings.file_format = 'OPEN_EXR'
sc.render.image_settings.color_mode = 'RGBA'
sc.render.image_settings.color_depth = '32'
sc.frame_set(1)
col_exr = os.path.join(td, "ref_col.exr")
sc.render.filepath = col_exr
bpy.ops.render.render(write_still=True)
ic = bpy.data.images.load(col_exr, check_existing=False)
res["ref_color_exr_px0"] = list(ic.pixels[:4])
bpy.data.images.remove(ic)

open(out_path, "w", encoding="utf-8").write(json.dumps(res))
"""

def main():
    td = os.path.join(TESTS_DIR, "_tmp_w282_vse_run")
    os.makedirs(td, exist_ok=True)
    tmp_py = os.path.join(TESTS_DIR, "_tmp_w282_vse_blender.py")
    tmp_json = os.path.join(TESTS_DIR, "_tmp_w282_vse_blender.json")
    env = os.environ.copy()
    env.update({"TMP": TESTS_DIR, "TEMP": TESTS_DIR, "PYTHONUTF8": "1", "PYTHONDONTWRITEBYTECODE": "1"})
    try:
        avis = [
            os.path.join(td, "aligned_8x8.avi"),
            os.path.join(td, "padded_5x6.avi"),
            os.path.join(td, "single_row_7x1.avi"),
        ]
        build_avi_bgr24(avis[0], 8, 8, 3, 24)
        build_avi_bgr24(avis[1], 5, 6, 2, 24)
        build_avi_bgr24(avis[2], 7, 1, 2, 24)

        rust_meta = json.loads(subprocess.run([RUST_BIN], capture_output=True, text=True, check=True, env=env).stdout.strip())
        rust_avi = json.loads(subprocess.run([RUST_BIN, "avi", *avis], capture_output=True, text=True, check=True, env=env).stdout.strip())
        with open(tmp_py, "w", encoding="utf-8") as fp:
            fp.write(BLENDER_SCRIPT)
        proc = subprocess.run(
            [BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", tmp_py, "--", td, tmp_json, *avis],
            capture_output=True, text=True, env=env,
        )
        if proc.returncode != 0:
            print("BLENDER STDOUT:\n" + proc.stdout[-2000:], file=sys.stderr)
            print("BLENDER STDERR:\n" + proc.stderr[-2000:], file=sys.stderr)
            raise subprocess.CalledProcessError(proc.returncode, proc.args)
        bl = json.load(open(tmp_json, "r", encoding="utf-8"))
    finally:
        for p in (tmp_py, tmp_json):
            if os.path.exists(p):
                os.remove(p)
        shutil.rmtree(td, ignore_errors=True)

    cases = []
    # Timeline
    cases.append({"id": "timeline.active_strips_and_cuts", "type": "differential", "max_abs_error": 0.0 if rust_meta["timeline"] == bl["timeline"] else 1.0, "tolerance": 0.0, "passed": rust_meta["timeline"] == bl["timeline"]})
    # Duplicate move
    rs_dup = sorted(rust_meta["dup"]["strips"], key=lambda x: x["name"])
    bl_dup = sorted(bl["dup"]["strips"], key=lambda x: x["name"])
    dup_ok = (rs_dup == bl_dup and rust_meta["dup"]["copy_c1"] == "Color.002" and rust_meta["dup"]["copy_other"] == "Other.001")
    cases.append({"id": "modal.duplicate_move_color_strips", "type": "differential", "max_abs_error": 0.0 if dup_ok else 1.0, "tolerance": 0.0, "passed": dup_ok})
    guards_ok = rust_meta["dup"]["overlap_err"] and rust_meta["dup"]["locked_err"] and rust_meta["dup"]["media_err"]
    cases.append({"id": "modal.duplicate_move_guards", "type": "guard", "max_abs_error": 0.0 if guards_ok else 1.0, "tolerance": 0.0, "passed": guards_ok})
    # Select handles (all 6 modes)
    for side in ["LEFT", "RIGHT", "BOTH", "LEFT_NEIGHBOR", "RIGHT_NEIGHBOR", "BOTH_NEIGHBORS"]:
        ok = (rust_meta["handles"][side] == bl["handles"][side])
        cases.append({"id": f"modal.select_handles_{side}", "type": "differential", "max_abs_error": 0.0 if ok else 1.0, "tolerance": 0.0, "passed": ok})
    # Select all
    for act in ["SELECT", "DESELECT", "INVERT", "TOGGLE_NONEMPTY", "TOGGLE_EMPTY"]:
        ok = (rust_meta["select_all"][act] == bl["select_all"][act])
        cases.append({"id": f"modal.select_all_{act}", "type": "differential", "max_abs_error": 0.0 if ok else 1.0, "tolerance": 0.0, "passed": ok})
    # AVI metadata + exact PNG bytes (orig & deinterlace) + 32-bit Raw EXR linear check
    for ra, ba in zip(rust_avi["avis"], bl["avis"]):
        tag = os.path.basename(ra["path"]).replace(".avi", "")
        meta_ok = (ra["w"] == ba["w"] and ra["h"] == ba["h"] and abs(ra["fps"] - ba["fps"]) < 1e-9 and ra["frames"] == ba["frames"])
        cases.append({"id": f"avi.{tag}.metadata", "type": "differential", "max_abs_error": 0.0 if meta_ok else 1.0, "tolerance": 0.0, "passed": meta_ok})
        orig_ok = (ra["orig"] == ba["orig"])
        cases.append({"id": f"avi.{tag}.png_rgb_raw_exact", "type": "differential", "max_abs_error": 0.0 if orig_ok else 1.0, "tolerance": 0.0, "passed": orig_ok})
        filt_ok = (ra["filt"] == ba["filt"])
        cases.append({"id": f"avi.{tag}.png_deinterlace_filtery_exact", "type": "differential", "max_abs_error": 0.0 if filt_ok else 1.0, "tolerance": 0.0, "passed": filt_ok})
        # Check Raw 32-bit float RGBA EXR matches Non-Color normalized Rust decoded RGB bytes
        rgb0 = bytes.fromhex(ra["orig"][0])
        exr = ba["exr_f0"]
        max_exr_err = 0.0
        for p in range(ra["w"] * ra["h"]):
            for c in range(3):
                max_exr_err = max(max_exr_err, abs(rgb0[p*3 + c] / 255.0 - exr[p*4 + c]))
            max_exr_err = max(max_exr_err, abs(1.0 - exr[p*4 + 3]))
        cases.append({"id": f"avi.{tag}.exr_f32_raw_noncolor", "type": "differential", "max_abs_error": max_exr_err, "tolerance": 1e-6, "passed": max_exr_err <= 1e-6})

    avi_guards_ok = all(rust_avi["bad_guards"])
    cases.append({"id": "avi.reject_bad_containers", "type": "guard", "max_abs_error": 0.0 if avi_guards_ok else 1.0, "tolerance": 0.0, "passed": avi_guards_ok})

    passed = sum(1 for c in cases if c["passed"])
    failed = len(cases) - passed
    report = {
        "generated_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "blender_version": bl["blender_version"],
        "blender_hash": "d13f752e3b9c",
        "passed": passed,
        "failed": failed,
        "max_abs_error": max(c["max_abs_error"] for c in cases),
        "reference_color_strip_exr_px0": bl["ref_color_exr_px0"],
        "cases": cases,
        "bugs_fixed": [],
        "remaining_gaps": [
            "VSE pixel compositing and blend modes (ALPHA_OVER, ADD, SUBTRACT, MULTIPLY, CROSS, OVER_DROP, etc.) are not implemented in aether_sequencer",
            "Strip trims/offsets/cuts, transform/crop, speed control, and opacity fade curves are not implemented in aether_sequencer",
            "SequenceTimeline::active_strips_at does not filter muted strips, and total_duration_frames returns max frame_end index rather than span",
            "duplicate_move supports Color strips only (media/scene/effect ownership and overlap shuffling unimplemented)",
            "AviMovie supports uncompressed silent bottom-up 24-bit BI_RGB AVI only (no audio stream, OpenDML, or compressed codecs)",
        ],
    }
    with open(REPORT_PATH, "w", encoding="utf-8") as fp:
        json.dump(report, fp, indent=2)
    print(f"W282 VSE: {passed}/{len(cases)} PASS, max_abs_error={report['max_abs_error']:.3e}")
    for c in cases:
        if not c["passed"]:
            print(f"  FAIL {c['id']}: err={c['max_abs_error']:.3e}")
    sys.exit(0 if failed == 0 else 1)

if __name__ == "__main__":
    main()
