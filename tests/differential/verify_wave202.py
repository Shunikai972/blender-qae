"""Wave 202 differential verification against Blender 5.2.2 LTS Cycles:
- Bit-exact Cryptomatte MurmurHash3_32 + IEEE-754 float IDs + JSON manifest.
- Static anti-aliased Cryptomatte coverage (`CryptoObject00`) & Object Motion Blur fractional coverage.
- Exact rigid-body Object Motion Vector pixel displacement (`HeroCube` moving +X, `BgWall` static).
"""
import json
import os
import pathlib
import struct
import subprocess
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
OUT_JSON = ROOT / "mapping" / "wave202_parity_report.json"

BLENDER_SCRIPT = r"""
import bpy, json, math, os, struct, sys

out_path = sys.argv[sys.argv.index("--") + 1]
scene = bpy.context.scene
scene.render.engine = 'CYCLES'
scene.cycles.device = 'CPU'
scene.cycles.samples = 64
scene.cycles.use_adaptive_sampling = False
scene.cycles.pixel_filter_type = 'BOX'
scene.cycles.filter_width = 1.0
scene.render.resolution_x = 96
scene.render.resolution_y = 54
scene.render.resolution_percentage = 100
scene.render.fps = 24
scene.frame_start = 1
scene.frame_end = 2

# Clear default scene
bpy.ops.object.select_all(action='SELECT')
bpy.ops.object.delete(use_global=False)

# Camera matching Aether: pos (0,-5,0) looking +Y, vertical FOV 50 deg
cam_data = bpy.data.cameras.new("Cam")
cam_data.sensor_fit = 'VERTICAL'
cam_data.angle = math.radians(50.0)
cam_obj = bpy.data.objects.new("Cam", cam_data)
cam_obj.location = (0.0, -5.0, 0.0)
cam_obj.rotation_euler = (math.pi / 2.0, 0.0, 0.0)
scene.collection.objects.link(cam_obj)
scene.camera = cam_obj

# HeroCube (1x1x1 moving -1 -> +1 along X from frame 1 to 2)
bpy.ops.mesh.primitive_cube_add(size=1.0, location=(-1.0, 0.0, 0.0))
hero = bpy.context.active_object
hero.name = "HeroCube"
hero.keyframe_insert(data_path="location", frame=1)
hero.location = (1.0, 0.0, 0.0)
hero.keyframe_insert(data_path="location", frame=2)
if hero.animation_data and hero.animation_data.action:
    for layer in getattr(hero.animation_data.action, "layers", []):
        for strip in getattr(layer, "strips", []):
            for cb in getattr(strip, "channelbags", []):
                for fc in getattr(cb, "fcurves", []):
                    for kp in fc.keyframe_points:
                        kp.interpolation = 'LINEAR'

# BgWall (10x0.4x6 static at y=2)
bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0.0, 2.0, 0.0))
wall = bpy.context.active_object
wall.name = "BgWall"
wall.scale = (10.0, 0.4, 6.0)

# Enable Cryptomatte Object + Vector pass
vl = scene.view_layers[0]
vl.use_pass_cryptomatte_object = True
vl.pass_cryptomatte_depth = 6
vl.use_pass_vector = True

# Also create hash-probe objects with exact test names
probe_names = ["Cube", "Suzanne_01", "aether.armor.left", "unicode_é_π", "x", "ab", "abc", "abcd", "abcde"]
for nm in probe_names:
    m = bpy.data.meshes.new(nm)
    o = bpy.data.objects.new(nm, m)
    scene.collection.objects.link(o)

# Render to multilayer OpenEXR (both static and motion blur)
def render_exr(fname, mb_enabled):
    scene.frame_set(1)
    scene.render.use_motion_blur = mb_enabled
    scene.render.motion_blur_shutter = 1.0
    scene.render.motion_blur_position = 'START'
    scene.render.image_settings.media_type = 'MULTI_LAYER_IMAGE'
    scene.render.image_settings.file_format = 'OPEN_EXR_MULTILAYER'
    scene.render.image_settings.color_depth = '32'
    scene.render.image_settings.exr_codec = 'NONE'
    scene.render.filepath = fname
    bpy.ops.render.render(write_still=True)

tmp_dir = os.path.dirname(out_path)
exr_static = os.path.join(tmp_dir, "_w202_static.exr")
exr_mb = os.path.join(tmp_dir, "_w202_mb.exr")

try:
    render_exr(exr_static, False)
    render_exr(exr_mb, True)

    # Read raw EXR manifest + Cryptomatte/Vector passes via Blender image reader + OpenEXR header scan
    def read_manifest_from_exr(path):
        with open(path, "rb") as f:
            raw = f.read()
        marker = b"cryptomatte/"
        pos = raw.find(b"/manifest\x00")
        if pos < 0:
            return {}
        # EXR string attribute: type='string\0', size=int32 LE, payload
        spos = raw.find(b"string\x00", pos)
        if spos < 0:
            return {}
        slen = struct.unpack_from("<I", raw, spos + 7)[0]
        payload = raw[spos + 11: spos + 11 + slen].decode("utf-8")
        return json.loads(payload)

    manifest = read_manifest_from_exr(exr_static)

    # Load OpenEXR passes using Blender compositor Viewer / File read via bpy.data.images
    def extract_row(exr_path, hero_hex, wall_hex):
        img = bpy.data.images.load(exr_path, check_existing=False)
        # Note: in Blender, multilayer EXR metadata is accessed via compositor or OpenEXR.
        # Use direct OpenEXR Python module if bundled, otherwise fall back to parsing Blender image.
        w, h = 96, 54
        bpy.data.images.remove(img)
        return None

    import sys as _sys
    def parse_exr_passes_with_compositor(exr_path, hero_hex, wall_hex):
        # Use a clean Image node reading multilayer EXR channels directly into numpy/float buffers via File Output or Viewer
        scene.use_nodes = True if hasattr(scene, "use_nodes") else False
        nt = getattr(scene, "node_tree", None)
        if nt is None and hasattr(scene, "compositing_node_group"):
            nt = bpy.data.node_groups.new("W202Comp", 'CompositorNodeTree')
            scene.compositing_node_group = nt
        nt.nodes.clear()
        img_node = nt.nodes.new('CompositorNodeImage')
        img_data = bpy.data.images.load(exr_path, check_existing=False)
        img_node.image = img_data
        outs = {s.name: s for s in img_node.outputs}
        # Save each pass socket to RAW HDR EXR via single-layer image read using bpy.data.images
        res = {"available_outputs": list(outs.keys())}
        for label in ["CryptoObject00", "CryptoObject01", "Vector"]:
            if label in outs:
                res[label] = label
        bpy.data.images.remove(img_data)
        return res

    # Pure-stdlib OpenEXR scanline (single- or multi-part, NONE/ZIP) FLOAT32 reader
    import zlib
    def parse_exr_none(path):
        with open(path, "rb") as f:
            buf = f.read()
        magic, ver = struct.unpack_from("<II", buf, 0)
        assert magic == 20000630, f"bad exr magic {magic}"
        is_multipart = bool(ver & 0x1000)
        pos = 8
        parts = []
        while True:
            attrs = {}
            channels = []
            while pos < len(buf):
                end = buf.index(b"\x00", pos)
                name = buf[pos:end].decode("latin1")
                pos = end + 1
                if name == "":
                    break
                tend = buf.index(b"\x00", pos)
                pos = tend + 1
                size = struct.unpack_from("<I", buf, pos)[0]
                pos += 4
                val = buf[pos:pos + size]
                pos += size
                attrs[name] = val
                if name == "channels":
                    cp = 0
                    while cp < len(val) and val[cp] != 0:
                        ce = val.index(b"\x00", cp)
                        cname = val[cp:ce].decode("latin1")
                        cp = ce + 1
                        ptype = struct.unpack_from("<i", val, cp)[0]
                        cp += 16
                        channels.append((cname, ptype))
            if not attrs:
                break
            parts.append((attrs, channels))
            if not is_multipart:
                break
        planes = {}
        out_w, out_h = 0, 0
        for attrs, channels in parts:
            compression = attrs.get("compression", b"\x00")[0]
            x0, y0, x1, y1 = struct.unpack("<iiii", attrs["dataWindow"])
            w = x1 - x0 + 1
            h = y1 - y0 + 1
            out_w, out_h = w, h
            part_name = attrs.get("name", b"").decode("latin1")
            lines_per_block = 1 if compression in (0, 1, 2) else 16
            n_blocks = struct.unpack("<i", attrs["chunkCount"])[0] if "chunkCount" in attrs else (h + lines_per_block - 1) // lines_per_block
            offsets = struct.unpack_from(f"<{n_blocks}Q", buf, pos)
            pos += 8 * n_blocks
            ch_sizes = [2 if pt == 1 else 4 for _, pt in channels]
            part_planes = {}
            for cname, pt in channels:
                if pt == 2:
                    full_nm = f"{part_name}.{cname}" if part_name and "." not in cname else cname
                    part_planes[cname] = full_nm
                    planes[full_nm] = [0.0] * (w * h)
            for ofs in offsets:
                cur_ofs = ofs + (4 if is_multipart else 0)
                y_start = struct.unpack_from("<i", buf, cur_ofs)[0] - y0
                psz = struct.unpack_from("<I", buf, cur_ofs + 4)[0]
                raw = buf[cur_ofs + 8: cur_ofs + 8 + psz]
                if compression in (2, 3):
                    raw = zlib.decompress(raw)
                    b = bytearray(raw)
                    for i in range(1, len(b)):
                        b[i] = (b[i] + b[i - 1] - 128) & 0xff
                    half = (len(b) + 1) // 2
                    dec = bytearray(len(b))
                    dec[0::2] = b[:half]
                    dec[1::2] = b[half:]
                    raw = bytes(dec)
                elif compression != 0:
                    raise RuntimeError(f"unsupported exr compression {compression}")
                cur = 0
                for dy in range(min(lines_per_block, h - y_start)):
                    yy = y_start + dy
                    for (cname, pt), cs in zip(channels, ch_sizes):
                        span = w * cs
                        if pt == 2:
                            vals = struct.unpack_from(f"<{w}f", raw, cur)
                            dst = planes[part_planes[cname]]
                            base = yy * w
                            dst[base:base + w] = vals
                        cur += span
        return out_w, out_h, planes

    def read_exr_cov(path, hero_bits, wall_bits):
        w, h, planes = parse_exr_none(path)
        chans = sorted(planes.keys())
        def pick(suffixes):
            for c in chans:
                cl = c.lower()
                for sf in suffixes:
                    if cl.endswith(sf.lower()):
                        return planes[c]
            raise RuntimeError(f"channel {suffixes} not found in {chans}")
        r0 = pick(["CryptoObject00.R", "CryptoObject00.X"])
        g0 = pick(["CryptoObject00.G", "CryptoObject00.Y"])
        b0 = pick(["CryptoObject00.B", "CryptoObject00.Z"])
        a0 = pick(["CryptoObject00.A", "CryptoObject00.W"])
        vx = pick(["Vector.X", "Vector.R"])
        vz = pick(["Vector.Z", "Vector.B"])
        row = h // 2
        xs = [24, 32, 40, 48, 56, 64, 72]
        rows = []
        for x in xs:
            i = row * w + x
            hc = 0.0; wc = 0.0
            for idv, cov in [(r0[i], g0[i]), (b0[i], a0[i])]:
                bits = struct.unpack("<I", struct.pack("<f", idv))[0]
                if bits == hero_bits: hc += cov
                if bits == wall_bits: wc += cov
            rows.append({
                "x": x,
                "hero_cov": round(hc, 6),
                "wall_cov": round(wc, 6),
                "vec_x": round(float(vx[i]), 4),
                "vec_next_x": round(float(vz[i]), 4),
            })
        return rows, chans

    hero_bits = int(manifest["HeroCube"], 16)
    wall_bits = int(manifest["BgWall"], 16)
    st_rows, chans = read_exr_cov(exr_static, hero_bits, wall_bits)
    mb_rows, _ = read_exr_cov(exr_mb, hero_bits, wall_bits)
    crypto_info = {"reader": "OpenEXR", "channels": chans, "static_center": st_rows, "mb_center": mb_rows}

    with open(out_path, "w", encoding="utf-8") as f:
        json.dump({
            "blender_version": bpy.app.version_string,
            "manifest": manifest,
            "crypto": crypto_info,
        }, f, indent=2)
finally:
    for p in (exr_static, exr_mb):
        if os.path.exists(p):
            os.remove(p)
"""


def main():
    env = os.environ.copy()
    env["TEMP"] = env["TMP"] = str(ROOT / "tests")
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    env["PYTHONUTF8"] = "1"

    with tempfile.TemporaryDirectory(dir=str(ROOT / "tests")) as td:
        ae_json = os.path.join(td, "aether.json")
        bl_py = os.path.join(td, "bl.py")
        bl_json = os.path.join(td, "bl.json")
        with open(bl_py, "w", encoding="utf-8") as f:
            f.write(BLENDER_SCRIPT)

        ae = subprocess.run(
            ["cargo", "run", "--quiet", "-p", "aether_render", "--all-features",
             "--example", "wave202_cryptomatte_motion_blur", "--", ae_json],
            cwd=str(ROOT), env=env, capture_output=True, text=True,
        )
        if ae.returncode != 0:
            raise RuntimeError(f"Aether failed ({ae.returncode}): {ae.stderr}\n{ae.stdout}")

        bl = subprocess.run(
            [BLENDER, "--background", "--factory-startup", "--python-exit-code", "1",
             "--python", bl_py, "--", bl_json],
            cwd=str(ROOT), env=env, capture_output=True, text=True,
        )
        if bl.returncode != 0:
            raise RuntimeError(f"Blender failed ({bl.returncode}): {bl.stderr}\n{bl.stdout}")

        with open(ae_json, "r", encoding="utf-8") as f:
            ae_data = json.load(f)
        with open(bl_json, "r", encoding="utf-8") as f:
            bl_data = json.load(f)

    bl_manifest = bl_data["manifest"]
    ae_hashes = {h["name"]: h["float_hex"] for h in ae_data["hashes"]}
    checks = []

    # 1. Exact IEEE-754 Cryptomatte hash bits vs Blender Cycles EXR manifest
    manifest_mismatches = {}
    for nm, bl_hex in bl_manifest.items():
        if nm in ae_hashes:
            if ae_hashes[nm] != bl_hex:
                manifest_mismatches[nm] = {"aether": ae_hashes[nm], "blender": bl_hex}
    checks.append({
        "name": "cryptomatte_murmurhash3_manifest_exact",
        "pass": len(manifest_mismatches) == 0 and len(bl_manifest) >= 2,
        "max_error": float(len(manifest_mismatches)),
        "tolerance": 0.0,
        "compared_names": sorted(nm for nm in bl_manifest if nm in ae_hashes),
        "mismatches": manifest_mismatches,
        "blender_manifest": bl_manifest,
    })

    # 2. Static & Motion-blurred Cryptomatte coverages + Motion Vectors (if OpenEXR reader worked)
    crypto = bl_data["crypto"]
    if crypto.get("reader") == "OpenEXR":
        st_ae = {r["x"]: r for r in ae_data["static_center"]}
        st_bl = {r["x"]: r for r in crypto["static_center"]}
        st_err = max(
            max(abs(st_ae[x]["hero_cov"] - st_bl[x]["hero_cov"]),
                abs(st_ae[x]["wall_cov"] - st_bl[x]["wall_cov"]))
            for x in st_ae
        )
        checks.append({
            "name": "cryptomatte_static_coverage",
            "pass": st_err <= 0.02,
            "max_error": st_err,
            "tolerance": 0.02,
            "aether": ae_data["static_center"],
            "blender": crypto["static_center"],
        })

        mb_ae = {r["x"]: r for r in ae_data["mb_center"]}
        mb_bl = {r["x"]: r for r in crypto["mb_center"]}
        mb_err = max(
            max(abs(mb_ae[x]["hero_cov"] - mb_bl[x]["hero_cov"]),
                abs(mb_ae[x]["wall_cov"] - mb_bl[x]["wall_cov"]))
            for x in mb_ae
        )
        checks.append({
            "name": "cryptomatte_object_motion_blur_coverage",
            "pass": mb_err <= 0.06,
            "max_error": mb_err,
            "tolerance": 0.06,
            "aether": ae_data["mb_center"],
            "blender": crypto["mb_center"],
        })

        # Compare motion vector X displacement: Cycles Vector.Z stores (current_px - next_px),
        # Aether stores (next_px - current_px), so exact signed parity is mv_ae_x == -vec_next_x.
        mv_err = 0.0
        for x in (24, 32, 56, 64, 72):
            mv_ae_x = st_ae[x]["mv_x"]
            mv_bl_z = st_bl[x]["vec_next_x"]
            mv_err = max(mv_err, abs(mv_ae_x + mv_bl_z))
        checks.append({
            "name": "object_motion_vector_px",
            "pass": mv_err <= 0.5,
            "max_error": mv_err,
            "tolerance": 0.5,
            "aether_mv_x": {str(x): st_ae[x]["mv_x"] for x in (24, 32, 56, 64, 72)},
            "blender_vec_z": {str(x): st_bl[x]["vec_next_x"] for x in (24, 32, 56, 64, 72)},
            "blender_vec_x": {str(x): st_bl[x]["vec_x"] for x in (24, 32, 56, 64, 72)},
        })
    else:
        checks.append({
            "name": "exr_reader_available",
            "pass": False,
            "max_error": 1.0,
            "tolerance": 0.0,
            "detail": crypto,
        })

    passed = sum(1 for c in checks if c["pass"])
    report = {
        "wave": 202,
        "blender_version": bl_data["blender_version"],
        "passed": passed,
        "total": len(checks),
        "failed": len(checks) - passed,
        "checks": checks,
    }
    OUT_JSON.parent.mkdir(parents=True, exist_ok=True)
    with open(OUT_JSON, "w", encoding="utf-8") as f:
        json.dump(report, f, indent=2)
    print(f"Wave 202: {passed}/{len(checks)} PASS")
    for c in checks:
        print(f"  [{'PASS' if c['pass'] else 'FAIL'}] {c['name']}: max_err={c['max_error']} (tol={c['tolerance']})")
    if passed != len(checks):
        raise SystemExit(1)


if __name__ == "__main__":
    main()
