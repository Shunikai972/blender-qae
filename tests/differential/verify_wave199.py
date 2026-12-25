"""Wave 199 (G-7) differential verification — Vulkan GPU sparse OpenVDB streaming on A4's SparseAffineStream
against real Blender 5.2.2 LTS OpenVDB archives (68,719,477,253 active voxels in 3 tiles + 2 leaves, signed x=-1,000,000,
inactive non-background leaf/tile values, sheared affine matrix, budget/frustum refusals, and sparse raymarch).
"""
import json
import math
import os
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"


def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w199_vdb_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(r"""
import openvdb as v, json, sys, os
d = sys.argv[-1]
POS = [(-1000000,12,-32)] + [(i,0,0) for i in range(8)] + [(17,17,17),(257,257,257),(4097,4097,4097),(-555,999,123)]
vals = [1.00048828125, 1.00146484375, 2.**-25, 3*2.**-25, -0.0, 65504.0, -1.11, 4.1273]
matrix = ((1.,0.25,0.,0.),(-0.5,2.,0.,0.),(0.,0.,1.5,0.),(2.,-3.,4.,1.))

g = v.FloatGrid(background=0.33333); g.name = 'scalar'
h = v.Vec3SGrid(background=(0.5,0.66666,-0.33333)); h.name = 'vector'
for x in [g, h]:
    x.transform = v.createLinearTransform(matrix)
    x.saveFloatAsHalf = True
for i, val in enumerate(vals):
    for x, value in [(g, val), (h, (val, val*0.25, -val))]:
        a = x.getAccessor()
        if i % 2: a.setValueOff((i,0,0), value)
        else: a.setValueOn((i,0,0), value)
for a, side, on in [(16,8,True),(256,128,False),(4096,4096,True)]:
    for x, value in [(g, 4.1273), (h, (4.1273,0.125,-1.11))]:
        x.fill((a,a,a), (a+side-1,a+side-1,a+side-1), value, on)
g.getAccessor().setValueOn((-1000000,12,-32), 1.75)
h.getAccessor().setValueOn((-1000000,12,-32), (1.75,-0.5,2.25))
v.write(os.path.join(d, 'half_ref.vdb'), grids=[g, h])

fr = v.FloatGrid(background=0.125); fr.name = 'frustum'
fr.transform = v.createFrustumTransform((-4,-6,-2),(12,10,20),0.35,3.0,1.7)
fr.getAccessor().setValueOn((0,0,0), 4.1273)
v.write(os.path.join(d, 'frustum_ref.vdb'), grids=[fr])

# Sparse raymarch reference: active tile [0..8) density=0.5, inactive non-bg tile [16..24) density=5.0
rd = v.FloatGrid(background=0.0); rd.name = 'density'
rd.transform = v.createLinearTransform(1.0)
rd.fill((0,0,0), (7,7,7), 0.5, True)
rd.fill((16,0,0), (23,7,7), 5.0, False)
v.write(os.path.join(d, 'ray_ref.vdb'), grids=[rd])

# Read back HalfFloat quantized reference from Blender OpenVDB
gs, _ = v.readAll(os.path.join(d, 'half_ref.vdb'))
m = {x.name: x for x in gs}
def dump_sc(grid):
    a = grid.getAccessor()
    return [[float(a.getValue(p)), bool(a.isValueOn(p))] for p in POS]
def dump_vc(grid):
    a = grid.getAccessor()
    return [[[float(c) for c in a.getValue(p)], bool(a.isValueOn(p))] for p in POS]
print("BL_W199:" + json.dumps({
    "scalar": dump_sc(m['scalar']),
    "vector": dump_vc(m['vector']),
    "active_count": int(m['scalar'].activeVoxelCount()),
}))
""")
        bl = subprocess.run(
            [BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", ps, "--", td],
            capture_output=True, text=True,
        )
        if bl.returncode != 0:
            print("BL_STDERR:", bl.stderr[-2000:], file=sys.stderr)
            sys.exit(bl.returncode)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W199:")][0]
        bl_data = json.loads(bl_line.split("BL_W199:", 1)[1])

        ae = subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave199_gpu_sparse_vdb", "--quiet", "--", td],
            cwd=ROOT, capture_output=True, text=True,
        )
        if ae.returncode != 0:
            print("AE_STDERR:", ae.stderr[-3000:], file=sys.stderr)
            sys.exit(ae.returncode)
        ae_data = json.loads(ae.stdout.strip())

        checks = []
        def add(name, ok, err, tol, detail=None):
            c = {"name": name, "passed": bool(ok), "max_err": float(err), "tol": float(tol)}
            if detail is not None:
                c["detail"] = detail
            checks.append(c)

        # 1. Active voxel count & zero dense expansion check
        add("sparse_active_count_68b", ae_data["active_voxels"] == bl_data["active_count"] and ae_data["tiles"] == 3 and ae_data["leaves"] == 2 and ae_data["scalar_gpu_bytes"] < 65536, 0.0, 0.0, {"active_voxels": ae_data["active_voxels"], "scalar_gpu_bytes": ae_data["scalar_gpu_bytes"], "vector_gpu_bytes": ae_data["vector_gpu_bytes"]})
        # 2. Scalar index-space GPU vs Blender OpenVDB (value + active flag distinct!)
        sc_err = 0.0; sc_ok = True
        for i in range(len(bl_data["scalar"])):
            bv, bon = bl_data["scalar"][i]
            av, aon = ae_data["scalar_idx"][i]
            sc_err = max(sc_err, abs(av - bv))
            if aon != bon: sc_ok = False
        add("sparse_scalar_idx_gpu_vs_blender", sc_ok and sc_err <= 1e-5, sc_err, 1e-5)
        # 3. Vector index-space GPU vs Blender OpenVDB
        vc_err = 0.0; vc_ok = True
        for i in range(len(bl_data["vector"])):
            bv, bon = bl_data["vector"][i]
            av, aon = ae_data["vector_idx"][i]
            vc_err = max(vc_err, max(abs(av[c] - bv[c]) for c in range(3)))
            if aon != bon: vc_ok = False
        add("sparse_vector_idx_gpu_vs_blender", vc_ok and vc_err <= 1e-5, vc_err, 1e-5)
        # 4. Scalar world-space affine sheared GPU vs Blender OpenVDB
        sw_err = 0.0; sw_ok = True
        for i in range(len(ae_data["scalar_world"])):
            bv, bon = bl_data["scalar"][i]
            av, aon = ae_data["scalar_world"][i]
            sw_err = max(sw_err, abs(av - bv))
            if aon != bon: sw_ok = False
        add("sparse_scalar_world_affine_gpu", sw_ok and sw_err <= 1e-5, sw_err, 1e-5)
        # 5. CPU A4 vs GPU parity + explicit budget/frustum refusals
        add("sparse_cpu_gpu_exact_parity", ae_data["cpu_gpu_max_err"] == 0.0, ae_data["cpu_gpu_max_err"], 0.0)
        rj = ae_data["rejects"]
        add("sparse_budgets_and_frustum_rejected", all(rj.values()), 0.0 if all(rj.values()) else 1.0, 0.0, rj)
        # 6. Sparse raymarch: active tile Beer-Lambert transmittance vs analytic & inactive non-bg tile transparency
        ra = ae_data["ray_active"]
        ri = ae_data["ray_inactive"]
        # Ray px=5 passes through y in [-0.5, 7.5] (slanted by dx = ((5.5/32)*2-1)*tan(30 deg)) in active tile density=0.5, sigma=0.4
        dx = ((5.5 / 32.0) * 2.0 - 1.0) * math.tan(math.radians(30.0))
        dy_n = ((16.5 / 32.0) * 2.0 - 1.0) * math.tan(math.radians(30.0))
        ray_len = 8.0 * math.sqrt(1.0 + dx * dx + dy_n * dy_n)
        exp_t = math.exp(-0.5 * 0.4 * ray_len)
        ray_t_err = abs(ra[3] - exp_t)
        ray_rgb_err = max(abs(ra[c] - sc * (1.0 - exp_t)) for c, sc in enumerate([0.8, 0.6, 0.4]))
        inact_err = max(abs(ri[0]), abs(ri[1]), abs(ri[2]), abs(ri[3] - 1.0))
        add("sparse_raymarch_active_tile_beer_lambert", max(ray_t_err, ray_rgb_err) < 0.03, max(ray_t_err, ray_rgb_err), 0.03, {"ray_active": ra, "expected_trans": exp_t})
        add("sparse_raymarch_inactive_tile_transparent", inact_err < 1e-6, inact_err, 1e-6, {"ray_inactive": ri})

        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {
            "wave": 199,
            "task": "G-7 sparse OpenVDB GPU streaming",
            "blender": "5.2.2 LTS d13f752e3b9c",
            "passed": passed,
            "failed": failed,
            "footprint": {
                "active_voxels": ae_data["active_voxels"],
                "tiles": ae_data["tiles"],
                "leaves": ae_data["leaves"],
                "scalar_source_bytes": ae_data["scalar_source_bytes"],
                "scalar_gpu_bytes": ae_data["scalar_gpu_bytes"],
                "vector_gpu_bytes": ae_data["vector_gpu_bytes"],
            },
            "checks": checks,
        }
        out_p = os.path.join(ROOT, "mapping", "wave199_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
