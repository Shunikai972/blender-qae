"""Wave 211 verification: OpenVDB Sparse GPU V3 (mesh-shadowed & BVH-depth-composited raymarcher)
using a real OpenVDB archive written by Blender 5.2.2 LTS `openvdb` (unique temp file per write).
"""
import json
import math
import os
import pathlib
import subprocess
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
OUT_JSON = ROOT / "mapping" / "wave211_parity_report.json"

BLENDER_SCRIPT = r"""
import bpy, openvdb as vdb, sys
vdb_path = sys.argv[sys.argv.index("--") + 1]
g = vdb.FloatGrid(0.0)
g.name = "density"
g.transform = vdb.createLinearTransform(voxelSize=1.0)
g.fill((0, 0, 0), (7, 7, 7), 0.5, active=True)
g.fill((16, 16, 16), (23, 23, 23), 5.0, active=False)
vdb.write(vdb_path, grids=[g])
print("BL_VER:" + bpy.app.version_string)
"""


def main():
    env = os.environ.copy()
    env["TEMP"] = env["TMP"] = str(ROOT / "tests")
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    env["PYTHONUTF8"] = "1"
    with tempfile.TemporaryDirectory(dir=str(ROOT / "tests")) as td:
        vdb_fp = os.path.join(td, "w211_ray.vdb")
        out_fp = os.path.join(td, "ae.json")
        bl_py = os.path.join(td, "gen.py")
        with open(bl_py, "w", encoding="utf-8") as f:
            f.write(BLENDER_SCRIPT)
        bl = subprocess.run(
            [BLENDER, "--background", "--factory-startup", "--python-exit-code", "1",
             "--python", bl_py, "--", vdb_fp],
            cwd=str(ROOT), env=env, capture_output=True, text=True,
        )
        if bl.returncode != 0:
            raise RuntimeError(f"Blender failed: {bl.stderr}\n{bl.stdout}")
        bl_ver = [l.split("BL_VER:", 1)[1].strip() for l in bl.stdout.splitlines() if l.startswith("BL_VER:")][0]
        ae = subprocess.run(
            ["cargo", "run", "--quiet", "-p", "aether_render", "--all-features",
             "--example", "wave211_sparse_vdb_mesh_composite", "--", vdb_fp, out_fp],
            cwd=str(ROOT), env=env, capture_output=True, text=True,
        )
        if ae.returncode != 0:
            raise RuntimeError(f"Aether failed: {ae.stderr}\n{ae.stdout}")
        with open(out_fp, "r", encoding="utf-8") as f:
            d = json.load(f)

    # Analytical Beer-Lambert transmittance through 8m cube of density=0.5, sigma_t = 0.4*(0.9+0.1) = 0.4
    # Center ray passes through [0..8] at y=0..8 -> tau = 8 * 0.5 * 0.4 = 1.6 -> exp(-1.6) = 0.2018965
    exp_trans = math.exp(-1.6)
    trans_err = abs(d["lit_trans"] - exp_trans)
    shadow_max = max(d["shadow_rgb"])
    checks = [
        {"name": "sparse_v3_matches_v2_empty_occluders", "pass": d["empty_err"] <= 1e-6, "max_error": d["empty_err"], "tolerance": 1e-6},
        {"name": "sparse_v3_beer_lambert_center_ray", "pass": trans_err <= 0.03, "max_error": round(trans_err, 6), "tolerance": 0.03, "observed": d["lit_trans"], "expected": round(exp_trans, 6)},
        {"name": "sparse_v3_bvh_sun_shadow_blocks_light", "pass": shadow_max <= 1e-6 and max(d["lit_rgb"]) > 0.08, "max_error": shadow_max, "tolerance": 1e-6, "lit_rgb": d["lit_rgb"], "shadow_rgb": d["shadow_rgb"]},
        {"name": "sparse_v3_depth_composite_behind_plume", "pass": d["behind_err"] <= 1e-5, "max_error": d["behind_err"], "tolerance": 1e-5},
        {"name": "sparse_v3_foreground_mesh_occludes_plume", "pass": d["front_err"] <= 1e-6, "max_error": d["front_err"], "tolerance": 1e-6},
        {"name": "sparse_v3_rejects_mismatched_bg_buffers", "pass": bool(d["rejected"]), "max_error": 0.0 if d["rejected"] else 1.0, "tolerance": 0.0, "gpu_bytes": d["gpu_bytes"]},
    ]
    passed = sum(1 for c in checks if c["pass"])
    report = {
        "wave": 211,
        "blender_version": bl_ver,
        "passed": passed,
        "total": len(checks),
        "failed": len(checks) - passed,
        "checks": checks,
    }
    with open(OUT_JSON, "w", encoding="utf-8") as f:
        json.dump(report, f, indent=2)
    print(f"Wave 211: {passed}/{len(checks)} PASS (gpu_bytes={d['gpu_bytes']})")
    for c in checks:
        print(f"  [{'PASS' if c['pass'] else 'FAIL'}] {c['name']}: max_err={c['max_error']} (tol={c['tolerance']})")
    if passed != len(checks):
        raise SystemExit(1)


if __name__ == "__main__":
    main()
