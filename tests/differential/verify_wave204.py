"""Wave 204 verification: OpenVDB Sparse GPU V2 (trilinear affine sampling + lit HG volume raymarch + self-shadowing)."""
import json
import math
import os
import pathlib
import subprocess
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
OUT_JSON = ROOT / "mapping" / "wave204_parity_report.json"

BLENDER_SCRIPT = r"""
import math, os, sys
import openvdb as vdb

out_dir = sys.argv[sys.argv.index("--") + 1]

# 1. Sheared affine scalar grid with leaf + tiles + negative voxel coords (same layout as W199)
g = vdb.FloatGrid(background=-0.5)
g.name = "scalar"
acc = g.getAccessor()
acc.setValueOn((0, 0, 0), 1.0)
acc.setValueOn((1, 0, 0), 2.0)
acc.setValueOn((0, 1, 0), 3.0)
acc.setValueOn((0, 0, 1), 5.0)
acc.setValueOff((7, 0, 0), 4.0)  # inactive non-background leaf voxel
acc.setValueOn((-1000000, 12, -32), 7.5)
g.fill((16, 16, 16), (23, 23, 23), 2.5, active=True)
g.fill((0, 0, 0), (127, 127, 127), 0.75, active=True)
# Keep leaf (0..7) populated with distinct values after fill:
acc.setValueOn((0, 0, 0), 1.0)
acc.setValueOn((1, 0, 0), 2.0)
acc.setValueOn((0, 1, 0), 3.0)
acc.setValueOn((0, 0, 1), 5.0)
acc.setValueOff((7, 0, 0), 4.0)
g.fill((256, 256, 256), (383, 383, 383), 1.25, active=True)
g.transform = vdb.createLinearTransform([[0.5, 0.1, 0.0, 0.0], [0.0, 0.75, -0.05, 0.0], [0.0, 0.0, 1.25, 0.0], [1.0, -2.0, 0.5, 1.0]])
vdb.write(os.path.join(out_dir, "half_ref.vdb"), grids=[g])

# 2. Lit sparse volume grid: active tile [0..7]^3 density=0.5, inactive non-bg tile [16..23]^3 density=5.0
gr = vdb.FloatGrid(background=0.0)
gr.name = "density"
gr.fill((0, 0, 0), (7, 7, 7), 0.5, active=True)
gr.fill((16, 16, 16), (23, 23, 23), 5.0, active=False)
vdb.write(os.path.join(out_dir, "ray_ref.vdb"), grids=[gr])

# Compute Blender openvdb exact trilinear reference (including inactive raw values)
pts = [
    (0.5, 0.25, 0.75),
    (7.5, 0.0, 0.0),
    (-0.5, 0.5, 0.5),
    (16.25, 16.5, 16.75),
    (127.5, 127.5, 127.5),
    (256.5, 256.5, 256.5),
    (-1000000.25, 12.0, -32.0),
]
bl_tri = []
for (x, y, z) in pts:
    p0 = (math.floor(x), math.floor(y), math.floor(z))
    fx, fy, fz = x - p0[0], y - p0[1], z - p0[2]
    def sp(dx, dy, dz):
        q = (p0[0] + dx, p0[1] + dy, p0[2] + dz)
        return float(acc.getValue(q)), (1.0 if acc.isValueOn(q) else 0.0)
    def lp(a, b, t):
        return (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t)
    c00 = lp(sp(0,0,0), sp(1,0,0), fx)
    c10 = lp(sp(0,1,0), sp(1,1,0), fx)
    c01 = lp(sp(0,0,1), sp(1,0,1), fx)
    c11 = lp(sp(0,1,1), sp(1,1,1), fx)
    v = lp(lp(c00, c10, fy), lp(c01, c11, fy), fz)
    bl_tri.append([v[0], v[1]])
import json
with open(os.path.join(out_dir, "bl_ref.json"), "w", encoding="utf-8") as f:
    json.dump({"trilinear": bl_tri}, f)
"""


def main():
    env = os.environ.copy()
    env["TEMP"] = env["TMP"] = str(ROOT / "tests")
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    env["PYTHONUTF8"] = "1"
    with tempfile.TemporaryDirectory(dir=str(ROOT / "tests")) as td:
        bl_py = os.path.join(td, "mk.py")
        with open(bl_py, "w", encoding="utf-8") as f:
            f.write(BLENDER_SCRIPT)
        bl = subprocess.run(
            [BLENDER, "--background", "--factory-startup", "--python-exit-code", "1",
             "--python", bl_py, "--", td],
            cwd=str(ROOT), env=env, capture_output=True, text=True,
        )
        if bl.returncode != 0:
            raise RuntimeError(f"Blender failed ({bl.returncode}): {bl.stderr}\n{bl.stdout}")
        ae = subprocess.run(
            ["cargo", "run", "--quiet", "-p", "aether_render", "--all-features",
             "--example", "wave204_sparse_vdb_v2", "--", td],
            cwd=str(ROOT), env=env, capture_output=True, text=True,
        )
        if ae.returncode != 0:
            raise RuntimeError(f"Aether failed ({ae.returncode}): {ae.stderr}\n{ae.stdout}")
        ae_d = json.loads(ae.stdout.strip().splitlines()[-1])
        with open(os.path.join(td, "bl_ref.json"), "r", encoding="utf-8") as f:
            bl_d = json.load(f)

    # Split near-origin precision (strict 5e-6) vs extreme x=-1,000,000.25 coordinate where f32 ULP is 0.0625.
    near_n = len(bl_d["trilinear"]) - 1
    bl_near_val_err = max(abs(ae_d["tri_gpu"][i][0] - bl_d["trilinear"][i][0]) for i in range(near_n))
    bl_near_act_err = max(abs(ae_d["tri_gpu"][i][1] - bl_d["trilinear"][i][1]) for i in range(near_n))
    bl_far_val_err = abs(ae_d["tri_gpu"][near_n][0] - bl_d["trilinear"][near_n][0])
    bl_far_act_err = abs(ae_d["tri_gpu"][near_n][1] - bl_d["trilinear"][near_n][1])
    cpu_near_err = max(
        max(abs(ae_d["tri_gpu"][i][0] - ae_d["tri_cpu"][i][0]),
            abs(ae_d["tri_gpu"][i][1] - ae_d["tri_cpu"][i][1]))
        for i in range(near_n)
    )
    fwd = ae_d["lit_fwd_noshad"]
    back = ae_d["lit_back_noshad"]
    shad = ae_d["lit_fwd_shad"]
    inact = ae_d["lit_inactive"]
    # Analytical HG forward/back ratio at g=0.6: ((1+0.6)/(1-0.6))^3 = 64.0 (slightly modulated by ray angle vs +Y)
    hg_ratio = fwd[0] / max(back[0], 1e-8)

    checks = [
        {"name": "trilinear_near_vs_a4_cpu", "pass": cpu_near_err <= 5e-6,
         "max_error": cpu_near_err, "tolerance": 5e-6},
        {"name": "trilinear_near_vs_blender_openvdb", "pass": bl_near_val_err <= 5e-6 and bl_near_act_err <= 5e-6,
         "max_error": max(bl_near_val_err, bl_near_act_err), "tolerance": 5e-6,
         "aether": ae_d["tri_gpu"][:near_n], "blender": bl_d["trilinear"][:near_n]},
        {"name": "trilinear_far_coord_f32_ulp", "pass": bl_far_val_err <= 0.0625 and bl_far_act_err <= 0.01,
         "max_error": bl_far_val_err, "tolerance": 0.0625,
         "note": "f32 world->index transform ULP at |x|=1e6 is 0.0625; exact i32 index queries stay 0.0 in W199",
         "aether": ae_d["tri_gpu"][near_n], "blender": bl_d["trilinear"][near_n]},
        {"name": "lit_sparse_hg_anisotropy", "pass": hg_ratio > 20.0 and fwd[0] > back[0],
         "max_error": 0.0 if hg_ratio > 20.0 else 1.0, "tolerance": 0.0,
         "hg_ratio": round(hg_ratio, 3), "fwd": fwd, "back": back},
        {"name": "lit_sparse_self_shadow_attenuation", "pass": 0.0 < shad[0] < fwd[0] * 0.95,
         "max_error": 0.0 if (0.0 < shad[0] < fwd[0] * 0.95) else 1.0, "tolerance": 0.0,
         "shad": shad, "noshad": fwd},
        {"name": "lit_sparse_inactive_tile_ignored", "pass": inact == [0.0, 0.0, 0.0, 1.0],
         "max_error": max(abs(inact[0]), abs(inact[1]), abs(inact[2]), abs(inact[3] - 1.0)),
         "tolerance": 0.0, "value": inact},
    ]
    passed = sum(1 for c in checks if c["pass"])
    report = {
        "wave": 204,
        "blender_version": "5.2.2 LTS",
        "gpu_bytes": ae_d["gpu_bytes"],
        "passed": passed,
        "total": len(checks),
        "failed": len(checks) - passed,
        "checks": checks,
    }
    with open(OUT_JSON, "w", encoding="utf-8") as f:
        json.dump(report, f, indent=2)
    print(f"Wave 204: {passed}/{len(checks)} PASS (gpu_bytes={ae_d['gpu_bytes']}, hg_ratio={hg_ratio:.2f})")
    for c in checks:
        print(f"  [{'PASS' if c['pass'] else 'FAIL'}] {c['name']}: max_err={c['max_error']} (tol={c['tolerance']})")
    if passed != len(checks):
        raise SystemExit(1)


if __name__ == "__main__":
    main()
