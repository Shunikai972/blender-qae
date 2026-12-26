"""Differential BMesh parity verifier (Wave 276) vs Blender 5.2.2 LTS (d13f752e3b9c)."""
import json
import math
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
TARGET_DIR = ROOT / "target" / "sub_io_rig"
REPORT = ROOT / "mapping" / "w276_bmesh_parity_report.json"

BLENDER_SCRIPT = r'''
import bpy, bmesh, json, mathutils

def dump(bm, mat_attr=True, uv_layer=None):
    bm.normal_update()
    bm.verts.ensure_lookup_table()
    bm.faces.ensure_lookup_table()
    bm.edges.ensure_lookup_table()
    verts = [[float(v.co.x), float(v.co.y), float(v.co.z)] for v in bm.verts]
    faces = [[v.index for v in f.verts] for f in bm.faces]
    bm.verts.index_update()
    faces = [[v.index for v in f.verts] for f in bm.faces]
    f_mats = [int(f.material_index) for f in bm.faces]
    f_smooth = [bool(f.smooth) for f in bm.faces]
    f_normals = [[float(f.normal.x), float(f.normal.y), float(f.normal.z)] for f in bm.faces]
    area = float(sum(f.calc_area() for f in bm.faces))
    vol = float(bm.calc_volume(signed=True))
    boundary = sum(1 for e in bm.edges if len(e.link_faces) == 1)
    non_man = sum(1 for e in bm.edges if len(e.link_faces) > 2)
    uvs = []
    if uv_layer is not None and uv_layer in bm.loops.layers.uv:
        lay = bm.loops.layers.uv[uv_layer]
        for f in bm.faces:
            uvs.append([[float(l[lay].uv.x), float(l[lay].uv.y)] for l in f.loops])
    return {
        "verts": verts, "faces": faces, "face_mats": f_mats,
        "face_smooth": f_smooth, "face_normals": f_normals, "uvs": uvs,
        "area": area, "volume": vol,
        "boundary_edges": boundary, "non_manifold_edges": non_man,
        "watertight": (boundary == 0 and non_man == 0 and len(bm.faces) > 0),
    }

def skewed_quad():
    bm = bmesh.new()
    pts = [(0,0,0),(3,0,0),(2.2,1.5,0),(-0.4,1.2,0)]
    f = bm.faces.new([bm.verts.new(p) for p in pts])
    f.material_index = 2
    f.smooth = True
    bm.normal_update()
    return bm, f

def concave_l():
    bm = bmesh.new()
    pts = [(0,0,0),(2,0,0),(2,1,0),(1,1,0),(1,2,0),(0,2,0)]
    f = bm.faces.new([bm.verts.new(p) for p in pts])
    f.material_index = 1
    f.smooth = True
    bm.normal_update()
    return bm, f

def asym_box():
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=2.0)
    for v in bm.verts:
        if v.co.x > 0:
            v.co.x *= 1.7
            v.co.z += 0.3
    bm.normal_update()
    return bm

def skewed_grid():
    bm = bmesh.new()
    vs = [bm.verts.new(p) for p in [
        (-1,-1,0),(0.1,-1,0),(1.2,-1,0),
        (-1,0,0),(0.15,0.1,0),(1.1,0.2,0),
        (-1,1,0),(-0.1,1,0),(1,1,0),
    ]]
    for q in [(0,1,4,3),(1,2,5,4),(3,4,7,6),(4,5,8,7)]:
        bm.faces.new([vs[i] for i in q])
    bm.normal_update()
    return bm, vs

out = {"blender_version": bpy.app.version_string, "build_hash": bpy.app.build_hash.decode()}

# 1. Concave 8-gon triangulation
bm = bmesh.new()
pts = [(0,0,0),(3,0,0),(3,1,0),(1,1,0),(1,2,0),(2.5,2,0),(2.5,3,0),(0,3,0)]
f = bm.faces.new([bm.verts.new(p) for p in pts])
bm.normal_update()
bmesh.ops.triangulate(bm, faces=[f], quad_method='SHORT_EDGE', ngon_method='EAR_CLIP')
out["triangulate_concave"] = dump(bm); bm.free()

# 2. Quad split ShortEdge / LongEdge
for name, qm in [("triangulate_quad_short", "SHORT_EDGE"), ("triangulate_quad_long", "LONG_EDGE")]:
    bm, f = skewed_quad()
    bmesh.ops.triangulate(bm, faces=[f], quad_method=qm, ngon_method='EAR_CLIP')
    out[name] = dump(bm); bm.free()

# 3. Inset individual
for label, maker, t, d, even, rel in [
    ("inset_l_even_false", concave_l, 0.2, 0.05, False, False),
    ("inset_l_even_true", concave_l, 0.2, 0.05, True, False),
    ("inset_skew_even_false", skewed_quad, 0.25, 0.0, False, False),
    ("inset_skew_even_true", skewed_quad, 0.25, 0.0, True, False),
    ("inset_skew_relative", skewed_quad, 0.1, 0.05, True, True),
]:
    bm, f = maker()
    bmesh.ops.inset_individual(bm, faces=[f], thickness=t, depth=d, use_even_offset=even, use_relative_offset=rel)
    out[label] = dump(bm); bm.free()

# 4. Poke modes
for label, cm, off, rel in [
    ("poke_median", "MEAN", 0.2, False),
    ("poke_weighted", "MEAN_WEIGHTED", 0.2, True),
    ("poke_bounds", "BOUNDS", 0.15, False),
]:
    bm = bmesh.new()
    f = bm.faces.new([bm.verts.new(p) for p in [(0,0,0),(4,0,0),(2.5,1,0),(0.5,1,0)]])
    bm.normal_update()
    bmesh.ops.poke(bm, faces=[f], offset=off, center_mode=cm, use_relative_offset=rel)
    out[label] = dump(bm); bm.free()

# 5. Extrude region cube (+Z face, remove internal original face as mesh.extrude_region_move does)
bm = bmesh.new()
bmesh.ops.create_cube(bm, size=2.0)
bm.normal_update()
top = [f for f in bm.faces if f.normal.z > 0.9][0]
ret = bmesh.ops.extrude_face_region(bm, geom=[top])
vs = [g for g in ret["geom"] if isinstance(g, bmesh.types.BMVert)]
bmesh.ops.translate(bm, verts=vs, vec=(0,0,1))
bmesh.ops.delete(bm, geom=[top], context='FACES_ONLY')
out["extrude_region_cube"] = dump(bm); bm.free()

# 6. Extrude discrete open skewed quad + UVs
bm, f = skewed_quad()
lay = bm.loops.layers.uv.new("UVMap")
uv0 = [(0.0,0.0),(1.0,0.0),(0.8,0.7),(0.1,0.9)]
for l, uv in zip(f.loops, uv0):
    l[lay].uv = uv
nrm = f.normal.copy()
ret = bmesh.ops.extrude_discrete_faces(bm, faces=[f])
for nf in ret["faces"]:
    bmesh.ops.translate(bm, verts=nf.verts, vec=nrm * 1.0)
out["extrude_discrete_open"] = dump(bm, uv_layer="UVMap"); bm.free()

# 7. Extrude discrete 2 adjacent faces of cube
bm = bmesh.new()
bmesh.ops.create_cube(bm, size=2.0)
bm.normal_update()
f_pz = [f for f in bm.faces if f.normal.z > 0.9][0]
f_px = [f for f in bm.faces if f.normal.x > 0.9][0]
ret = bmesh.ops.extrude_discrete_faces(bm, faces=[f_pz, f_px])
for nf in ret["faces"]:
    nf.normal_update()
    bmesh.ops.translate(bm, verts=nf.verts, vec=nf.normal * 0.5)
out["extrude_discrete_cube2"] = dump(bm); bm.free()

# 8. Bridge loops
bm = bmesh.new()
a = [bm.verts.new(p) for p in [(0,0,0),(1,0,0),(1,1,0),(0,1,0)]]
b = [bm.verts.new(p) for p in [(0.2,0.9,2),(1.1,0.8,2),(1.0,-0.1,2),(0.1,0.0,2)]]
ea = [bm.edges.new((a[i], a[(i+1)%4])) for i in range(4)]
eb = [bm.edges.new((b[i], b[(i+1)%4])) for i in range(4)]
bmesh.ops.bridge_loops(bm, edges=ea+eb)
out["bridge_loops"] = dump(bm); bm.free()

# 9. Bisect plane clear_outer
bm = asym_box()
bmesh.ops.bisect_plane(bm, geom=bm.verts[:]+bm.edges[:]+bm.faces[:], dist=1e-4,
    plane_co=(0.1,0,0), plane_no=(1.0,0.35,0.15), use_snap_center=True, clear_outer=True, clear_inner=False)
out["bisect_clear_outer"] = dump(bm); bm.free()

# 10. Symmetrize X & -X
for name, d in [("symmetrize_x", "X"), ("symmetrize_neg_x", "-X")]:
    bm = asym_box()
    bmesh.ops.symmetrize(bm, input=bm.verts[:]+bm.edges[:]+bm.faces[:], direction=d, dist=1e-4)
    out[name] = dump(bm); bm.free()

# 11. Dissolve edge & vert on skewed 2x2 grid
bm, vs = skewed_grid()
e_mid = [e for e in bm.edges if {e.verts[0].index, e.verts[1].index} == {1, 4} or {vs[1], vs[4]} == set(e.verts)][0]
bmesh.ops.dissolve_edges(bm, edges=[e_mid])
out["dissolve_edge"] = dump(bm); bm.free()

bm, vs = skewed_grid()
bmesh.ops.dissolve_verts(bm, verts=[vs[4]])
out["dissolve_vert"] = dump(bm); bm.free()

# 12. Recalc normals closed two + open bowl
bm = bmesh.new()
ret1 = bmesh.ops.create_cube(bm, size=1.0)
for f in bm.faces:
    f.normal_flip()
ret2 = bmesh.ops.create_cube(bm, size=1.0)
for v in ret2["verts"]:
    v.co.x *= 1.2; v.co.y *= 0.8; v.co.x += 4.0
for f in bm.faces:
    if all(v in ret2["verts"] for v in f.verts) and f.normal.z < -0.9:
        f.normal_flip(); break
bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])
out["recalc_closed_two"] = dump(bm); bm.free()

bm = bmesh.new()
vs = [bm.verts.new(p) for p in [(-1,-1,0.5),(1,-1,0.5),(1,1,0.5),(-1,1,0.5),(-0.4,-0.4,0),(0.4,-0.4,0),(0.4,0.4,0),(-0.4,0.4,0)]]
for q in [(4,7,6,5),(0,4,5,1),(1,5,6,2),(2,6,7,3),(3,7,4,0)]:
    bm.faces.new([vs[i] for i in q])
bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])
out["recalc_open_bowl"] = dump(bm); bm.free()

# 13. Merge doubles
bm = bmesh.new()
bmesh.ops.create_cube(bm, size=2.0)
bm.verts.new((1.0 + 1e-5, 1.0, 1.0))
bm.verts.new((-1.0, -1.0 + 2e-5, -1.0))
bmesh.ops.remove_doubles(bm, verts=bm.verts[:], dist=1e-3)
out["merge_doubles"] = dump(bm); bm.free()

# 14. Diagonal knife bisect through opposite cube corners
bm = bmesh.new()
bmesh.ops.create_cube(bm, size=2.0)
bmesh.ops.bisect_plane(bm, geom=bm.verts[:]+bm.edges[:]+bm.faces[:], dist=1e-6,
    plane_co=(0,0,0), plane_no=(1,-1,0), use_snap_center=True, clear_outer=False, clear_inner=False)
out["knife_diag_cube"] = dump(bm); bm.free()

print("BLENDER_JSON:" + json.dumps(out))
'''


def sorted_verts_err(a, b):
    if len(a) != len(b):
        return float("inf")
    used = [False] * len(b)
    worst = 0.0
    for pa in a:
        best_j = -1
        best_d = float("inf")
        for j, pb in enumerate(b):
            if used[j]:
                continue
            d = max(abs(x - y) for x, y in zip(pa, pb))
            if d < best_d:
                best_d = d
                best_j = j
        if best_j >= 0:
            used[best_j] = True
            worst = max(worst, best_d)
    return worst


def sorted_normals_err(a, b):
    sa = sorted(tuple(round(c, 5) for c in n) for n in a)
    sb = sorted(tuple(round(c, 5) for c in n) for n in b)
    if len(sa) != len(sb):
        return float("inf")
    # Match greedily by nearest dot product (order-independent)
    used = [False] * len(b)
    worst = 0.0
    for na in a:
        best_j = -1
        best_d = float("inf")
        for j, nb in enumerate(b):
            if used[j]:
                continue
            d = max(abs(na[k] - nb[k]) for k in range(3))
            if d < best_d:
                best_d = d
                best_j = j
        if best_j >= 0:
            used[best_j] = True
            worst = max(worst, best_d)
    return worst


def run():
    env = os.environ.copy()
    env["PYTHONUTF8"] = "1"
    env["CARGO_NET_OFFLINE"] = "true"
    reg = ROOT / "target" / "cargo-home" / "registry"
    if reg.exists():
        env["CARGO_HOME"] = str(ROOT / "target" / "cargo-home")

    build = subprocess.run(
        ["cargo", "run", "--offline", "--target-dir", str(TARGET_DIR),
         "-p", "aether_bmesh", "--example", "w276_bmesh", "--quiet"],
        cwd=ROOT, env=env, capture_output=True, text=True, check=False
    )
    if build.returncode != 0:
        print(build.stderr, file=sys.stderr)
        sys.exit(build.returncode)
    rust = json.loads(build.stdout.strip().splitlines()[-1])

    bl_script = Path(os.environ.get("TEMP", str(ROOT / "tests"))) / "w276_blender_ref.py"
    bl_script.write_text(BLENDER_SCRIPT, encoding="utf-8")
    bl = subprocess.run(
        [str(BLENDER), "--background", "--factory-startup", "--python", str(bl_script)],
        cwd=ROOT, env=env, capture_output=True, text=True, check=False
    )
    line = next((l for l in bl.stdout.splitlines() if l.startswith("BLENDER_JSON:")), None)
    if bl.returncode != 0 or line is None:
        print(bl.stdout, bl.stderr, file=sys.stderr)
        sys.exit(1)
    ref = json.loads(line[len("BLENDER_JSON:"):])

    checks = []

    def check(cid, ok, max_err=0.0, detail=None):
        checks.append({
            "id": cid,
            "status": "PASS" if ok else "FAIL",
            "max_abs_error": max_err,
            "detail": detail or {},
        })

    # Cases with exact sorted vertex + face count + area parity
    exact_vert_cases = [
        ("triangulate_concave", 1e-5, True),
        ("triangulate_quad_short", 1e-5, True),
        ("triangulate_quad_long", 1e-5, True),
        ("inset_l_even_false", 1e-5, True),
        ("inset_l_even_true", 1e-5, True),
        ("inset_skew_even_false", 1e-5, True),
        ("inset_skew_even_true", 1e-5, True),
        ("inset_skew_relative", 1e-5, True),
        ("poke_median", 1e-5, True),
        ("poke_weighted", 1e-5, True),
        ("poke_bounds", 1e-5, True),
        ("extrude_region_cube", 1e-5, True),
        ("extrude_discrete_open", 1e-5, False),
        ("extrude_discrete_cube2", 1e-5, True),
        ("bridge_loops", 1e-5, True),
        ("bisect_clear_outer", 1e-4, True),
        ("symmetrize_x", 1e-4, True),
        ("symmetrize_neg_x", 1e-4, True),
        ("dissolve_edge", 1e-5, True),
        ("dissolve_vert", 1e-5, True),
        ("recalc_closed_two", 1e-5, True),
        ("recalc_open_bowl", 1e-5, True),
        ("merge_doubles", 1e-5, True),
        ("knife_diag_cube", 1e-5, True),
    ]

    for cid, tol, check_vol in exact_vert_cases:
        a, b = rust[cid], ref[cid]
        v_err = sorted_verts_err(a["verts"], b["verts"])
        # Blender `BMFace.calc_area()` is Newell polygon area (`polygon_area_sum`).
        a_err = abs(a["polygon_area"] - b["area"])
        n_err = sorted_normals_err(a["face_normals"], b["face_normals"])
        fc_ok = len(a["faces"]) == len(b["faces"])
        wt_ok = a["watertight"] == b["watertight"]
        mat_ok = sorted(a["face_mats"]) == sorted(b["face_mats"])
        sm_ok = sorted(a["face_smooth"]) == sorted(b["face_smooth"])
        vol_ok = True
        vol_err = 0.0
        if check_vol and b["watertight"]:
            vol_err = abs(a["volume"] - b["volume"])
            vol_ok = vol_err <= tol * 10
        worst = max(v_err, a_err, n_err, vol_err)
        ok = (v_err <= tol and a_err <= tol * 10 and n_err <= 1e-4 and fc_ok and wt_ok and mat_ok and sm_ok and vol_ok)
        check(
            f"bmesh.{cid}", ok, worst,
            {
                "verts": [len(a["verts"]), len(b["verts"])],
                "faces": [len(a["faces"]), len(b["faces"])],
                "v_err": v_err, "area_err": a_err, "nrm_err": n_err,
                "vol": [round(a["volume"], 6), round(b["volume"], 6)],
                "wt": [a["watertight"], b["watertight"]],
                "mats_match": mat_ok, "smooth_match": sm_ok,
            },
        )

    # Extra UV check on extrude_discrete_open
    r_uv = rust["extrude_discrete_open"]["uvs"]
    b_uv = ref["extrude_discrete_open"]["uvs"]
    uv_ok = len(r_uv) == len(b_uv) == 5
    check("bmesh.extrude_discrete_open.uv_count", uv_ok, 0.0, {"rust": len(r_uv), "blender": len(b_uv)})

    # Loopcut analytic check (3-quad strip at t=0.3 along rail [0,4] + UV preservation)
    lc = rust["loopcut_strip"]
    uv_u_vals = sorted({round(c[0], 6) for row in lc["uvs"] for c in row})
    # Exact area of strip = sum of 3 trapezoids (bottom y=0, top y=[1,1.1,1,1.2])
    def quad_area_2d(pts):
        return 0.5 * abs(sum(pts[i][0]*pts[(i+1)%4][1] - pts[(i+1)%4][0]*pts[i][1] for i in range(4)))
    exp_area = (
        quad_area_2d([(0,0),(1,0),(1,1.1),(0,1)])
        + quad_area_2d([(1,0),(2.2,0),(2.1,1),(1,1.1)])
        + quad_area_2d([(2.2,0),(3.5,0),(3.4,1.2),(2.1,1)])
    )
    lc_ok = (len(lc["verts"]) == 12 and len(lc["faces"]) == 6 and abs(lc["area"] - exp_area) < 1e-6 and len(uv_u_vals) == 4)
    check("bmesh.loopcut_strip.analytic_uv", lc_ok, abs(lc["area"] - exp_area),
          {"verts": len(lc["verts"]), "faces": len(lc["faces"]), "area": lc["area"], "expected_area": exp_area, "uv_u_set": uv_u_vals})

    # Grid fill curved 8-vert loop (9 verts, 4 quads, exact Coons center) + open chain rejected
    gf = rust["grid_fill_curved"]
    c00, c10, c11, c01 = [0, 0, 0], [2, 0, 0], [2, 2, 0], [0, 2, 0]
    expected_z = 0.1 * 0.5 + 0.3 * 0.5 + 0.1 * 0.5 + 0.2 * 0.5
    center_z = max(v[2] for v in gf["verts"] if abs(v[0] - 1.0) < 1e-9 and abs(v[1] - 1.0) < 1e-9)
    gf_err = abs(center_z - expected_z)
    gf_ok = len(gf["verts"]) == 9 and len(gf["faces"]) == 4 and gf_err < 1e-9 and rust["grid_fill_open_rejected"]
    check("bmesh.grid_fill_curved.coons_and_open_reject", gf_ok, gf_err,
          {"verts": len(gf["verts"]), "faces": len(gf["faces"]), "center_z": center_z, "expected_z": expected_z, "open_rejected": rust["grid_fill_open_rejected"]})

    # Negative check: merge_doubles removed exact count 2
    check("bmesh.merge_doubles.removed_count", rust["merge_doubles_removed"] == 2, 0.0,
          {"removed": rust["merge_doubles_removed"]})

    passed = sum(1 for c in checks if c["status"] == "PASS")
    failed = len(checks) - passed
    report = {
        "wave": "W276",
        "suite": "bmesh_geometry_parity",
        "blender_version": ref["blender_version"],
        "build_hash": ref["build_hash"],
        "passed": passed,
        "failed": failed,
        "total": len(checks),
        "max_abs_error": max((c["max_abs_error"] for c in checks if math.isfinite(c["max_abs_error"])), default=0.0),
        "checks": checks,
    }
    REPORT.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(f"W276 BMesh parity: {passed}/{len(checks)} PASS, failed={failed}, max_abs_error={report['max_abs_error']:.3e}")
    for c in checks:
        if c["status"] != "PASS":
            print(f"  FAIL {c['id']}: {c['detail']}")
    sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    run()
