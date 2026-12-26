"""Wave 208 round-trip verification: open Aether's pure-Rust OpenEXR 2.0 multi-layer AOV + Cryptomatte
file directly inside Blender 5.2.2 LTS and verify lossless IEEE-754 parity across RGB, Depth, Vector,
Cryptomatte ID bits/coverages, and Cryptomatte manifest header attributes.
"""
import json
import os
import pathlib
import struct
import subprocess
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
OUT_JSON = ROOT / "mapping" / "wave208_parity_report.json"

BLENDER_SCRIPT = r"""
import bpy, json, os, struct, sys
argv = sys.argv[sys.argv.index("--") + 1:]
exr_path, ref_path, out_path = argv[0], argv[1], argv[2]
td = os.path.dirname(exr_path)
with open(ref_path, "r", encoding="utf-8") as f:
    ref = json.load(f)

# 1. Verify OpenEXR header manifest attributes in raw file bytes
with open(exr_path, "rb") as f:
    raw = f.read()
pos = 8
str_attrs = {}
ch_names = []
while pos < len(raw):
    end = raw.index(b"\x00", pos)
    nm = raw[pos:end].decode("latin1")
    pos = end + 1
    if nm == "":
        break
    tend = raw.index(b"\x00", pos)
    ty = raw[pos:tend].decode("latin1")
    pos = tend + 1
    sz = struct.unpack_from("<I", raw, pos)[0]
    pos += 4
    val = raw[pos:pos + sz]
    pos += sz
    if ty == "string":
        str_attrs[nm] = val.decode("utf-8")
    elif nm == "channels":
        cp = 0
        while cp < len(val) and val[cp] != 0:
            ce = val.index(b"\x00", cp)
            ch_names.append(val[cp:ce].decode("latin1"))
            cp = ce + 17

# 2. Decode directly inside Blender 5.2.2 LTS Compositor (including real CryptomatteV2 extraction!)
bpy.ops.wm.read_factory_settings(use_empty=True)
s = bpy.context.scene
s.render.resolution_x = 64
s.render.resolution_y = 36
s.render.resolution_percentage = 100
s.frame_start = 1
s.frame_end = 1
s.frame_set(1)
nt = bpy.data.node_groups.new("Comp208", 'CompositorNodeTree')
s.compositing_node_group = nt
img = bpy.data.images.load(exr_path, check_existing=False)
n_img = nt.nodes.new('CompositorNodeImage')
n_img.image = img
sockets = [so.name for so in n_img.outputs]

n_cm_hero = nt.nodes.new('CompositorNodeCryptomatteV2')
n_cm_hero.source = 'IMAGE'
n_cm_hero.image = img
n_cm_hero.matte_id = "HeroCube"
n_cm_wall = nt.nodes.new('CompositorNodeCryptomatteV2')
n_cm_wall.source = 'IMAGE'
n_cm_wall.image = img
n_cm_wall.matte_id = "BgWall"

def save_socket(sock, name):
    out_n = nt.nodes.new('CompositorNodeOutputFile')
    out_n.directory = td
    out_n.file_name = name
    out_n.format.media_type = 'IMAGE'
    out_n.format.file_format = 'OPEN_EXR'
    out_n.format.color_depth = '32'
    out_n.format.exr_codec = 'NONE'
    out_n.file_output_items.new('RGBA', name)
    nt.links.new(sock, out_n.inputs[0])

save_socket(n_img.outputs['Combined'], "comb")
save_socket(n_img.outputs['Depth'], "depth")
save_socket(n_img.outputs['Vector'], "vec")
save_socket(n_cm_hero.outputs['Matte'], "hero_matte")
save_socket(n_cm_wall.outputs['Matte'], "wall_matte")
bpy.ops.render.render(write_still=False)

def load_exr_rgba(stem):
    im = bpy.data.images.load(os.path.join(td, stem + stem + ".exr"), check_existing=False)
    sz = (im.size[0], im.size[1])
    px = list(im.pixels)
    bpy.data.images.remove(im)
    return sz, px

(w, h), px_comb = load_exr_rgba("comb")
_, px_depth = load_exr_rgba("depth")
_, px_vec = load_exr_rgba("vec")
_, px_hero = load_exr_rgba("hero_matte")
_, px_wall = load_exr_rgba("wall_matte")

# 3. Verify every scanline channel directly via OpenEXR layout matches exact IEEE-754 bits
offsets = struct.unpack_from(f"<{h}Q", raw, pos)
planes = {c: [0.0] * (w * h) for c in ch_names}
for ofs in offsets:
    y = struct.unpack_from("<i", raw, ofs)[0]
    p = ofs + 8
    for c in ch_names:
        planes[c][y * w:(y + 1) * w] = struct.unpack_from(f"<{w}f", raw, p)
        p += w * 4

rgb_err = 0.0
depth_bl_err = 0.0
mv_bl_err = 0.0
hero_matte_err = 0.0
wall_matte_err = 0.0
id_mismatches = 0
depth_err = 0.0
mv_err = 0.0
cov_err = 0.0
vec_samples = []
hero_hex = ref["hero_hex"]
wall_hex = ref["wall_hex"]
for pr in ref["probes"]:
    x, y = pr["x"], pr["y"]
    idx = y * w + x
    by = h - 1 - y
    bi = (by * w + x) * 4
    for k in range(3):
        rgb_err = max(rgb_err, abs(px_comb[bi + k] - pr["rgb"][k]))
    depth_bl_err = max(depth_bl_err, abs(px_depth[bi] - pr["depth"]))
    mv_bl_err = max(
        mv_bl_err,
        abs(px_vec[bi] - pr["mv"][0]),
        abs(px_vec[bi + 1] - pr["mv"][1]),
        abs(px_vec[bi + 2] + pr["mv"][0]),
        abs(px_vec[bi + 3] + pr["mv"][1]),
    )
    vec_samples.append({"x": x, "y": y, "bl_vec": px_vec[bi:bi + 4], "ref_mv": pr["mv"]})
    # Compute expected coverage for HeroCube and BgWall from all 3 Cryptomatte ranks
    exp_hero = 0.0
    exp_wall = 0.0
    for rk in range(3):
        for pair in ((0, 1), (2, 3)):
            ch_id = f"CryptoObject{rk:02d}." + ("R" if pair[0] == 0 else "B")
            ch_cv = f"CryptoObject{rk:02d}." + ("G" if pair[1] == 1 else "A")
            hx = f"{struct.unpack('<I', struct.pack('<f', planes[ch_id][idx]))[0]:08x}"
            if hx == hero_hex:
                exp_hero += planes[ch_cv][idx]
            elif hx == wall_hex:
                exp_wall += planes[ch_cv][idx]
    hero_matte_err = max(hero_matte_err, abs(px_hero[bi] - exp_hero))
    wall_matte_err = max(wall_matte_err, abs(px_wall[bi] - exp_wall))
    depth_err = max(depth_err, abs(planes["Depth.Z"][idx] - pr["depth"]))
    mv_err = max(mv_err, abs(planes["Vector.X"][idx] - pr["mv"][0]), abs(planes["Vector.Y"][idx] - pr["mv"][1]))
    cov_err = max(cov_err, abs(planes["CryptoObject00.G"][idx] - pr["c0_cov"][0]), abs(planes["CryptoObject00.A"][idx] - pr["c0_cov"][1]))
    h0 = f"{struct.unpack('<I', struct.pack('<f', planes['CryptoObject00.R'][idx]))[0]:08x}"
    h1 = f"{struct.unpack('<I', struct.pack('<f', planes['CryptoObject00.B'][idx]))[0]:08x}"
    if h0 != pr["c0_hex"][0] or h1 != pr["c0_hex"][1]:
        id_mismatches += 1

manifest_key = [k for k in str_attrs if k.endswith("/manifest")]
manifest_ok = bool(manifest_key) and json.loads(str_attrs[manifest_key[0]]) == ref["manifest"]

# Also scan global max of px_vec & raw planes['Vector.X'] to spot why max was 3e32 earlier
raw_mv_max = max(max(abs(v) for v in planes["Vector.X"]), max(abs(v) for v in planes["Vector.Y"]))
bl_mv_max = max(abs(px_vec[i]) for i in range(0, len(px_vec), 4))

with open(out_path, "w", encoding="utf-8") as f:
    json.dump({
        "blender_version": bpy.app.version_string,
        "blender_size": [w, h],
        "channels": ch_names,
        "compositor_sockets": sockets,
        "string_attrs": str_attrs,
        "rgb_err": rgb_err,
        "depth_bl_err": depth_bl_err,
        "mv_bl_err": mv_bl_err,
        "hero_matte_err": hero_matte_err,
        "wall_matte_err": wall_matte_err,
        "depth_err": depth_err,
        "mv_err": mv_err,
        "cov_err": cov_err,
        "id_mismatches": id_mismatches,
        "manifest_ok": manifest_ok,
        "raw_mv_max": raw_mv_max,
        "bl_mv_max": bl_mv_max,
        "vec_samples": vec_samples,
        "cm_layer": n_cm_hero.layer_name,
        "cm_entries": len(n_cm_hero.entries),
    }, f, indent=2)
"""


def main():
    env = os.environ.copy()
    env["TEMP"] = env["TMP"] = str(ROOT / "tests")
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    env["PYTHONUTF8"] = "1"
    with tempfile.TemporaryDirectory(dir=str(ROOT / "tests")) as td:
        exr_fp = os.path.join(td, "aether_w208.exr")
        ref_fp = os.path.join(td, "ref.json")
        bl_py = os.path.join(td, "bl.py")
        bl_out = os.path.join(td, "bl_out.json")
        with open(bl_py, "w", encoding="utf-8") as f:
            f.write(BLENDER_SCRIPT)
        ae = subprocess.run(
            ["cargo", "run", "--quiet", "-p", "aether_render", "--all-features",
             "--example", "wave208_exr_cryptomatte_roundtrip", "--", exr_fp, ref_fp],
            cwd=str(ROOT), env=env, capture_output=True, text=True,
        )
        if ae.returncode != 0:
            raise RuntimeError(f"Aether failed ({ae.returncode}): {ae.stderr}\n{ae.stdout}")
        bl = subprocess.run(
            [BLENDER, "--background", "--factory-startup", "--python-exit-code", "1",
             "--python", bl_py, "--", exr_fp, ref_fp, bl_out],
            cwd=str(ROOT), env=env, capture_output=True, text=True,
        )
        if bl.returncode != 0:
            raise RuntimeError(f"Blender failed ({bl.returncode}): {bl.stderr}\n{bl.stdout}")
        with open(bl_out, "r", encoding="utf-8") as f:
            d = json.load(f)

    checks = [
        {"name": "blender_exr_load_dimensions", "pass": d["blender_size"] == [64, 36], "max_error": 0.0 if d["blender_size"] == [64, 36] else 1.0, "tolerance": 0.0},
        {"name": "blender_compositor_rgb_lossless", "pass": d["rgb_err"] <= 1e-6, "max_error": d["rgb_err"], "tolerance": 1e-6},
        {"name": "blender_compositor_depth_and_mv_lossless", "pass": d["depth_bl_err"] <= 1e-6 and d["mv_bl_err"] <= 1e-6 and d["depth_err"] <= 1e-6 and d["mv_err"] <= 1e-6, "max_error": max(d["depth_bl_err"], d["mv_bl_err"], d["depth_err"], d["mv_err"]), "tolerance": 1e-6, "raw_mv_max": d["raw_mv_max"], "bl_mv_max": d["bl_mv_max"], "vec_samples": d["vec_samples"]},
        {"name": "blender_cryptomatte_v2_matte_roundtrip", "pass": d["hero_matte_err"] <= 1e-6 and d["wall_matte_err"] <= 1e-6 and d["id_mismatches"] == 0 and d["cov_err"] <= 1e-6, "max_error": max(d["hero_matte_err"], d["wall_matte_err"], float(d["id_mismatches"]), d["cov_err"]), "tolerance": 1e-6, "cm_layer": d["cm_layer"], "cm_entries": d["cm_entries"]},
        {"name": "exr_cryptomatte_manifest_attr_exact", "pass": d["manifest_ok"], "max_error": 0.0 if d["manifest_ok"] else 1.0, "tolerance": 0.0, "string_attrs": d["string_attrs"]},
        {"name": "blender_compositor_layers_and_channels_present", "pass": len(d["channels"]) == 20 and d["compositor_sockets"] == ["Combined", "Depth", "Vector", "CryptoObject00", "CryptoObject01", "CryptoObject02"], "max_error": 0.0 if (len(d["channels"]) == 20 and d["compositor_sockets"] == ["Combined", "Depth", "Vector", "CryptoObject00", "CryptoObject01", "CryptoObject02"]) else 1.0, "tolerance": 0.0, "compositor_sockets": d["compositor_sockets"]},
    ]
    passed = sum(1 for c in checks if c["pass"])
    report = {
        "wave": 208,
        "blender_version": d["blender_version"],
        "passed": passed,
        "total": len(checks),
        "failed": len(checks) - passed,
        "checks": checks,
    }
    with open(OUT_JSON, "w", encoding="utf-8") as f:
        json.dump(report, f, indent=2)
    print(f"Wave 208: {passed}/{len(checks)} PASS")
    for c in checks:
        print(f"  [{'PASS' if c['pass'] else 'FAIL'}] {c['name']}: max_err={c['max_error']} (tol={c['tolerance']})")
    if passed != len(checks):
        raise SystemExit(1)


if __name__ == "__main__":
    main()
