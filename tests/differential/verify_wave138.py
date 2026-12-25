"""Wave 138 differential check covering all 7 previously unlinked subsystems:
asset_system, blendthumb, blenfont, cpucheck, freestyle, ikplugin, shader_fx."""
import json
import os
import struct
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
CATS = r"C:\Program Files\Blender Foundation\Blender 5.2\5.2\datafiles\assets\blender_assets.cats.txt"
FONT = r"C:\Windows\Fonts\consola.ttf"

PROBE_IK = r"""
import bpy, json
bpy.ops.wm.read_factory_settings(use_empty=True)
arm_d = bpy.data.armatures.new("A")
arm = bpy.data.objects.new("A", arm_d)
bpy.context.collection.objects.link(arm)
bpy.context.view_layer.objects.active = arm
bpy.ops.object.mode_set(mode='EDIT')
b1 = arm_d.edit_bones.new("Upper"); b1.head = (0,0,0); b1.tail = (0,0,1)
b2 = arm_d.edit_bones.new("Lower"); b2.parent = b1; b2.head = (0,0,1); b2.tail = (0,0,2)
bpy.ops.object.mode_set(mode='OBJECT')
tgt = bpy.data.objects.new("T", None); tgt.location = (1.0, 0.0, 1.0)
bpy.context.collection.objects.link(tgt)
bpy.context.view_layer.objects.active = arm
bpy.ops.object.mode_set(mode='POSE')
c = arm.pose.bones["Lower"].constraints.new('IK')
c.target = tgt; c.chain_count = 2
bpy.context.view_layer.update()
tail = list(arm.matrix_world @ arm.pose.bones["Lower"].tail)
print("IK_JSON:" + json.dumps({"tail": tail}))
"""

def parse_sfnt_py(path):
    b = open(path, "rb").read()
    num = struct.unpack_from(">H", b, 4)[0]
    tbl = {}
    for i in range(num):
        off = 12 + i * 16
        tag = b[off:off+4]
        to, tl = struct.unpack_from(">II", b, off+8)
        tbl[tag] = b[to:to+tl]
    upm = struct.unpack_from(">H", tbl[b"head"], 18)[0]
    asc, desc, gap = struct.unpack_from(">hhh", tbl[b"hhea"], 4)
    nh = struct.unpack_from(">H", tbl[b"hhea"], 34)[0]
    return {"units_per_em": upm, "ascender": asc, "descender": desc, "line_gap": gap, "advances_len": nh}

def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w138_", dir=tmp_dir) as td:
        # Build a valid TEST thumbnail block (4x4 RGBA8) matching Blender ImBuf layout
        tw, th = 4, 4
        rgba = bytes((i * 13) & 255 for i in range(tw * th * 4))
        thumb_p = os.path.join(td, "test_thumb.bin")
        open(thumb_p, "wb").write(struct.pack("<ii", tw, th) + rgba)

        # Reference asset catalog count
        cat_lines = [l.strip() for l in open(CATS, encoding="utf-8") if l.strip() and not l.startswith("#") and not l.startswith("VERSION")]
        ref_entries = len(cat_lines)
        ref_brushes = sum(1 for l in cat_lines if l.split(":", 2)[1] == "Brushes" or l.split(":", 2)[1].startswith("Brushes/"))

        # Run live Blender 5.2.2 LTS IK probe
        ik_py = os.path.join(td, "ik.py")
        open(ik_py, "w", encoding="utf-8").write(PROBE_IK)
        bi = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ik_py],
                            check=True, capture_output=True, text=True)
        bl_ik = json.loads([l for l in bi.stdout.splitlines() if l.startswith("IK_JSON:")][-1].split("IK_JSON:", 1)[1])

        # Run Rust probes
        rs = subprocess.run(["cargo", "run", "-p", "aether_mcp", "--example", "wave138_subsystems", "--quiet", "--", CATS, thumb_p],
                            cwd=ROOT, check=True, capture_output=True, text=True)
        ae = json.loads(rs.stdout.strip().splitlines()[-1])

        rf = subprocess.run(["cargo", "run", "-p", "aether_ui", "--example", "wave138_font", "--quiet", "--", FONT],
                            cwd=ROOT, check=True, capture_output=True, text=True)
        af = json.loads(rf.stdout.strip().splitlines()[-1])
        py_f = parse_sfnt_py(FONT)

        # Reference ShaderFX expected values on 4x4 with single lit pixel [1.0, 0.5, 0.25, 1.0] at (1,1)
        exp_blur = [1.0/9.0, 0.5/9.0, 0.25/9.0, 1.0]
        l = 0.2126*1.0 + 0.7152*0.5 + 0.0722*0.25
        exp_glow = [1.0*(1+(l-0.2)*1.5), 0.5*(1+(l-0.2)*1.5), 0.25*(1+(l-0.2)*1.5), 1.0]
        exp_col = [l*0.2, l*0.8, l*1.0, 1.0]
        fx_err = max(
            max(abs(a-b) for a,b in zip(ae["fx_blur_5"], exp_blur)),
            max(abs(a-b) for a,b in zip(ae["fx_glow_5"], exp_glow)),
            max(abs(a-b) for a,b in zip(ae["fx_col_5"], exp_col)),
        )
        ik_err = max(abs(a-b) for a,b in zip(ae["ik_tip"], bl_ik["tail"]))
        font_ok = all(af[k] == py_f[k] for k in py_f)

        checks = [
            {"name": "asset_system_real_blender_cats_txt",
             "passed": ae["asset_entries"] == ref_entries and ae["asset_brushes"] == ref_brushes and ref_entries > 20,
             "observed": {"entries": ae["asset_entries"], "ref": ref_entries, "brushes": ae["asset_brushes"]}},
            {"name": "blendthumb_test_block_roundtrip",
             "passed": ae["thumb_exact"] and ae["thumb_w"] == tw and ae["thumb_h"] == th,
             "observed": {"w": ae["thumb_w"], "h": ae["thumb_h"], "exact": ae["thumb_exact"]}},
            {"name": "blenfont_real_sfnt_ttf_metrics",
             "passed": font_ok and af["wrapped"] == ["aether blender", "parity engine", "test"],
             "observed": {"rust": af, "py_ref": py_f}},
            {"name": "cpucheck_host_simd_detection",
             "passed": ae["cpu_arch"] == "x86_64" and ae["cpu_sse2"] and ae["cpu_cores"] == os.cpu_count(),
             "observed": {"arch": ae["cpu_arch"], "avx2": ae["cpu_avx2"], "cores": ae["cpu_cores"], "simd_w": ae["cpu_simd_w"]}},
            {"name": "freestyle_3d_cube_silhouette_crease_edges",
             "passed": ae["freestyle_visible"] == 9 and ae["freestyle_all"] == 12,
             "observed": {"visible": ae["freestyle_visible"], "all": ae["freestyle_all"], "sample": ae["freestyle_sample"]}},
            {"name": "ikplugin_2bone_fabrik_vs_blender_ik",
             "passed": ik_err < 1e-4,
             "observed": {"aether_tip": ae["ik_tip"], "blender_tail": bl_ik["tail"], "max_err": ik_err}},
            {"name": "shader_fx_blur_glow_colorize_exact",
             "passed": fx_err < 1e-6 and ae["fx_pix_4"] == [0.0, 0.0, 0.0, 1.0],
             "observed": {"max_err": fx_err}},
        ]
        passed = sum(1 for c in checks if c["passed"])
        report = {"wave": 138, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed,
                  "failed": len(checks) - passed, "checks": checks}
        out = os.path.join(ROOT, "mapping", "wave138_parity_report.json")
        with open(out, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if passed == len(checks) else 1)

if __name__ == "__main__":
    main()
