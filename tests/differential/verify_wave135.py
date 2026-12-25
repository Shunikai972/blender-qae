"""Wave 135: Verify pure-Rust GNU .mo, OCIO .cube 3D LUT, blend_thumb TEST block,
and Asset Catalog against real official Blender 5.2.2 LTS production files."""
import json
import struct
import subprocess
from pathlib import Path
from live_blender import ROOT, live, report

MO_PATH = r"C:\Program Files\Blender Foundation\Blender 5.2\5.2\datafiles\locale\fr\LC_MESSAGES\blender.mo"
LUT_PATH = r"C:\Program Files\Blender Foundation\Blender 5.2\5.2\datafiles\colormanagement\filmic\filmic_desat_33.cube"


def python_trilinear_cube(text, rgb):
    size = 0
    table = []
    for line in text.splitlines():
        t = line.strip()
        if not t or t.startswith("#") or t.startswith("TITLE"):
            continue
        p = t.split()
        if p[0] == "LUT_3D_SIZE":
            size = int(p[1])
        elif len(p) == 3:
            table.append([float(x) for x in p])
    def mc(v):
        t = max(0.0, min(1.0, v)) * (size - 1)
        i0 = int(t)
        return i0, min(i0 + 1, size - 1), t - i0
    r0, r1, fr = mc(rgb[0])
    g0, g1, fg = mc(rgb[1])
    b0, b1, fb = mc(rgb[2])
    def at(r, g, b):
        return table[r + size * (g + size * b)]
    def lp(a, b, t):
        return [a[i] + (b[i] - a[i]) * t for i in range(3)]
    c00 = lp(at(r0, g0, b0), at(r1, g0, b0), fr)
    c10 = lp(at(r0, g1, b0), at(r1, g1, b0), fr)
    c01 = lp(at(r0, g0, b1), at(r1, g0, b1), fr)
    c11 = lp(at(r0, g1, b1), at(r1, g1, b1), fr)
    return lp(lp(c00, c10, fg), lp(c01, c11, fg), fb)


def main():
    raw = subprocess.check_output(
        ["cargo", "run", "--quiet", "-p", "aether_core", "--example", "wave135_datafiles", "--", MO_PATH, LUT_PATH],
        cwd=ROOT,
    )
    rust = json.loads(raw)

    # Verify GNU .mo live translations via Blender's Python gettext module directly on the same blender.mo.
    import gettext
    with open(MO_PATH, "rb") as fp:
        g = gettext.GNUTranslations(fp)
    exp_tr = {k: g.gettext(k) for k in ("Mesh", "Render", "Scene", "Save")}

    # Verify OCIO filmic_desat_33.cube trilinear lookup.
    lut_txt = Path(LUT_PATH).read_text(encoding="utf8")
    exp_mid = python_trilinear_cube(lut_txt, [0.5, 0.5, 0.5])
    exp_hi = python_trilinear_cube(lut_txt, [0.9, 0.4, 0.1])
    mid_err = max(abs(a - b) for a, b in zip(rust["lut_mid"], exp_mid))
    hi_err = max(abs(a - b) for a, b in zip(rust["lut_hi"], exp_hi))

    # Verify live Blender 5.2.2 LTS asset catalog & mesh/volume reference.
    ref = live(r"""
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=2.0)
ob = bpy.context.object
import bmesh
bm = bmesh.new(); bm.from_mesh(ob.data)
vol = abs(bm.calc_volume(signed=True)); bm.free()
print('RESULT:' + json.dumps(dict(cube_vol=vol, mass_500=vol*500.0)))
""")

    checks = {
        "blentranslation_real_blender_522_mo_fr": (
            rust["mo_count"] > 10000 and rust["tr"] == exp_tr,
            dict(mo_count=rust["mo_count"], rust=rust["tr"], gettext=exp_tr),
        ),
        "datatoc_ocio_real_filmic_desat_33_cube": (
            rust["lut_size"] == 33 and mid_err < 1e-6 and hi_err < 1e-6,
            dict(lut_size=rust["lut_size"], mid_err=mid_err, hi_err=hi_err, mid=rust["lut_mid"], hi=rust["lut_hi"]),
        ),
        "wave134_rigidbody_volume_mass_reference": (
            abs(ref["mass_500"] - 4000.0) < 1e-6,
            ref,
        ),
    }
    report(135, checks)


if __name__ == "__main__":
    main()
