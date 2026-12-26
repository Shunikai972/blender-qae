"""Differential BMesh parity verifier (Wave 279) vs Blender 5.2.2 LTS (d13f752e3b9c).
Covers bevel (edge/vertex, offset types, segments, profile, clamp_overlap, corner, open sheet),
2-rail grid_fill_rails (span, offset, use_interp_simple), and extrude_region mat/smooth inheritance.
"""
import json
import math
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
TARGET_DIR = ROOT / "target" / "sub_io_rig"
REPORT = ROOT / "mapping" / "w279_bmesh_parity_report.json"

BLENDER_SCRIPT = r'''
import bpy, bmesh, json

def dump(bm):
    bm.normal_update()
    bm.verts.index_update()
    verts = [[float(v.co.x), float(v.co.y), float(v.co.z)] for v in bm.verts]
    faces = [[v.index for v in f.verts] for f in bm.faces]
    f_mats = [int(f.material_index) for f in bm.faces]
    f_smooth = [bool(f.smooth) for f in bm.faces]
    f_normals = [[float(f.normal.x), float(f.normal.y), float(f.normal.z)] for f in bm.faces]
    area = float(sum(f.calc_area() for f in bm.faces))
    vol = float(bm.calc_volume(signed=True))
    boundary = sum(1 for e in bm.edges if len(e.link_faces) == 1)
    non_man = sum(1 for e in bm.edges if len(e.link_faces) > 2)
    return {
        "verts": verts, "faces": faces, "face_mats": f_mats,
        "face_smooth": f_smooth, "face_normals": f_normals,
        "area": area, "volume": vol,
        "boundary_edges": boundary, "non_manifold_edges": non_man,
        "watertight": (boundary == 0 and non_man == 0 and len(bm.faces) > 0),
    }

def make_cube():
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=2.0)
    bm.normal_update()
    return bm

out = {"blender_version": bpy.app.version_string, "build_hash": bpy.app.build_hash.decode()}

# 1. Offset types
for label, ot, off in [
    ("bev_cube_offset", "OFFSET", 0.2),
    ("bev_cube_width", "WIDTH", 0.2),
    ("bev_cube_depth", "DEPTH", 0.2),
    ("bev_cube_percent", "PERCENT", 20.0),
]:
    bm = make_cube()
    bmesh.ops.bevel(bm, geom=bm.edges[:], offset=off, offset_type=ot, segments=1, profile=0.5, affect='EDGES', clamp_overlap=True)
    out[label] = dump(bm); bm.free()

# 2. Clamp overlap
bm = make_cube()
bmesh.ops.bevel(bm, geom=bm.edges[:], offset=1.5, offset_type='OFFSET', segments=1, profile=0.5, affect='EDGES', clamp_overlap=True)
out["bev_cube_clamp"] = dump(bm); bm.free()

# 3. Multi-segment & profiles
for label, seg, prof in [
    ("bev_cube_s2_p05", 2, 0.5),
    ("bev_cube_s3_p05", 3, 0.5),
    ("bev_cube_s4_p05", 4, 0.5),
    ("bev_cube_s2_p025", 2, 0.25),
    ("bev_cube_s2_p075", 2, 0.75),
]:
    bm = make_cube()
    bmesh.ops.bevel(bm, geom=bm.edges[:], offset=0.2, offset_type='OFFSET', segments=seg, profile=prof, affect='EDGES', clamp_overlap=True)
    out[label] = dump(bm); bm.free()

# 4. 3-edge cube corner
for label, seg in [("bev_corner3_s1", 1), ("bev_corner3_s2", 2)]:
    bm = make_cube()
    cv = [v for v in bm.verts if v.co.x > 0 and v.co.y > 0 and v.co.z > 0][0]
    bmesh.ops.bevel(bm, geom=list(cv.link_edges), offset=0.3, offset_type='OFFSET', segments=seg, profile=0.5, affect='EDGES', clamp_overlap=True)
    out[label] = dump(bm); bm.free()

# 5. Vertex bevel
for label, only_one, seg in [("bev_v1_s1", True, 1), ("bev_v1_s2", True, 2), ("bev_vall_s1", False, 1)]:
    bm = make_cube()
    vs = [[v for v in bm.verts if v.co.x > 0 and v.co.y > 0 and v.co.z > 0][0]] if only_one else bm.verts[:]
    bmesh.ops.bevel(bm, geom=vs, offset=0.3, offset_type='OFFSET', segments=seg, profile=0.5, affect='VERTICES', clamp_overlap=True)
    out[label] = dump(bm); bm.free()

# 6. Open sheet fold edge bevel & flat corner vertex bevel
bm = bmesh.new()
vs = [bm.verts.new(p) for p in [(0,0,0),(2,0,0),(2,1,0),(0,1,0),(0,0,1),(2,0,1)]]
bm.faces.new((vs[0], vs[1], vs[2], vs[3]))
f2 = bm.faces.new((vs[0], vs[4], vs[5], vs[1])); f2.material_index = 1
fold = [e for e in bm.edges if set(e.verts) == {vs[0], vs[1]}][0]
bmesh.ops.bevel(bm, geom=[fold], offset=0.25, offset_type='OFFSET', segments=1, profile=0.5, affect='EDGES', clamp_overlap=True)
out["bev_open_fold_s1"] = dump(bm); bm.free()

bm = bmesh.new()
vs = [bm.verts.new(p) for p in [(0,0,0),(2,0,0),(2,2,0),(0,2,0)]]
bm.faces.new(vs)
bmesh.ops.bevel(bm, geom=[vs[0]], offset=0.3, offset_type='OFFSET', segments=2, profile=0.5, affect='VERTICES', clamp_overlap=True)
out["bev_open_sheet_v_s2"] = dump(bm); bm.free()

# 7. 2-rail grid_fill + closed loop span/offset
for label, simple in [("gf_rails_bary", False), ("gf_rails_simple", True)]:
    bm = bmesh.new()
    vs = [bm.verts.new(p) for p in [
        (0,0,0),(1,0,0.2),(2,0,0),
        (0,2,0),(1,2,0.6),(2,2,0),
        (0,1,0.1),(2,1,0.3),
    ]]
    e_bot = [bm.edges.new((vs[0], vs[1])), bm.edges.new((vs[1], vs[2]))]
    e_top = [bm.edges.new((vs[3], vs[4])), bm.edges.new((vs[4], vs[5]))]
    bm.edges.new((vs[0], vs[6])); bm.edges.new((vs[6], vs[3]))
    bm.edges.new((vs[2], vs[7])); bm.edges.new((vs[7], vs[5]))
    bmesh.ops.grid_fill(bm, edges=e_bot + e_top, mat_nr=0, use_smooth=False, use_interp_simple=simple)
    out[label] = dump(bm); bm.free()

# Closed ring split with span=2, offset=1 (matching ring [0,1,2,7,5,4,3,6] rotated left 1 -> [1,2,7,5,4,3,6,0])
bm = bmesh.new()
vs = [bm.verts.new(p) for p in [
    (0,0,0),(1,0,0.2),(2,0,0),
    (0,2,0),(1,2,0.6),(2,2,0),
    (0,1,0.1),(2,1,0.3),
]]
ring_idx = [0,1,2,7,5,4,3,6]
ring_idx = ring_idx[1:] + ring_idx[:1]
for i in range(8):
    bm.edges.new((vs[ring_idx[i]], vs[ring_idx[(i+1)%8]]))
ea = [e for e in bm.edges if {e.verts[0], e.verts[1]} in ({vs[ring_idx[0]], vs[ring_idx[1]]}, {vs[ring_idx[1]], vs[ring_idx[2]]})]
eb = [e for e in bm.edges if {e.verts[0], e.verts[1]} in ({vs[ring_idx[4]], vs[ring_idx[5]]}, {vs[ring_idx[5]], vs[ring_idx[6]]})]
bmesh.ops.grid_fill(bm, edges=ea + eb, mat_nr=0, use_smooth=False, use_interp_simple=True)
out["gf_closed_span_off"] = dump(bm); bm.free()

# 8. Extrude region mat/smooth inheritance (unselected adjacent faces!)
bm = make_cube()
# Assign unique mat/smooth per face normal so test is independent of face ordering
nrm_to_ms = {
    (1,0,0): (10, False), (-1,0,0): (11, True),
    (0,1,0): (12, False), (0,-1,0): (13, True),
    (0,0,-1): (14, False), (0,0,1): (9, True),
}
for f in bm.faces:
    k = (round(f.normal.x), round(f.normal.y), round(f.normal.z))
    f.material_index, f.smooth = nrm_to_ms[k]
top = [f for f in bm.faces if f.normal.z > 0.9][0]
ret = bmesh.ops.extrude_face_region(bm, geom=[top])
vs = [g for g in ret["geom"] if isinstance(g, bmesh.types.BMVert)]
bmesh.ops.translate(bm, verts=vs, vec=(0,0,1))
bmesh.ops.delete(bm, geom=[top], context='FACES_ONLY')
out["extrude_region_mats"] = dump(bm); bm.free()

print("BLENDER_JSON:" + json.dumps(out))
'''


def sorted_verts_err(a, b):
    if len(a) != len(b):
        return float("inf")
    used = [False] * len(b)
    worst = 0.0
    for pa in a:
        best_j, best_d = -1, float("inf")
        for j, pb in enumerate(b):
            if used[j]:
                continue
            d = max(abs(x - y) for x, y in zip(pa, pb))
            if d < best_d:
                best_d, best_j = d, j
        if best_j >= 0:
            used[best_j] = True
            worst = max(worst, best_d)
    return worst


def run():
    env = os.environ.copy()
    env["PYTHONUTF8"] = "1"
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    env["CARGO_NET_OFFLINE"] = "true"
    reg = ROOT / "target" / "cargo-home" / "registry"
    if reg.exists():
        env["CARGO_HOME"] = str(ROOT / "target" / "cargo-home")
    env["TMP"] = str(ROOT / "tests")
    env["TEMP"] = str(ROOT / "tests")

    build = subprocess.run(
        ["cargo", "run", "--offline", "--target-dir", str(TARGET_DIR),
         "-p", "aether_bmesh", "--example", "w279_bmesh", "--quiet"],
        cwd=ROOT, env=env, capture_output=True, text=True, check=False,
    )
    if build.returncode != 0:
        print(build.stderr, file=sys.stderr)
        sys.exit(build.returncode)
    rust = json.loads(build.stdout.strip().splitlines()[-1])

    bl_script = ROOT / "tests" / "w279_bmesh_blender_ref.py"
    try:
        bl_script.write_text(BLENDER_SCRIPT, encoding="utf-8")
        bl = subprocess.run(
            [str(BLENDER), "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(bl_script)],
            cwd=ROOT, env=env, capture_output=True, text=True, check=False,
        )
    finally:
        bl_script.unlink(missing_ok=True)

    line = next((l for l in bl.stdout.splitlines() if l.startswith("BLENDER_JSON:")), None)
    if bl.returncode != 0 or line is None:
        print(bl.stdout, bl.stderr, file=sys.stderr)
        sys.exit(1)
    ref = json.loads(line[len("BLENDER_JSON:"):])

    checks = []

    def add_check(cid, ok, max_err, detail):
        checks.append({
            "id": cid,
            "status": "PASS" if ok else "FAIL",
            "max_abs_error": max_err,
            "detail": detail,
        })

    cases = [
        ("bev_cube_offset", 1e-5, True, False),
        ("bev_cube_width", 1e-5, True, False),
        ("bev_cube_depth", 1e-5, True, False),
        ("bev_cube_percent", 1e-5, True, False),
        ("bev_cube_clamp", 1e-5, True, False),
        ("bev_cube_s2_p05", 1e-4, True, False),
        ("bev_cube_s3_p05", 1e-4, True, False),
        ("bev_cube_s4_p05", 1e-4, True, False),
        ("bev_cube_s2_p025", 1e-4, True, False),
        ("bev_cube_s2_p075", 1e-4, True, False),
        ("bev_corner3_s1", 1e-5, True, False),
        ("bev_corner3_s2", 1e-4, True, False),
        ("bev_v1_s1", 1e-5, True, False),
        ("bev_v1_s2", 1e-4, True, False),
        ("bev_vall_s1", 1e-5, True, False),
        ("bev_open_fold_s1", 1e-5, False, False),
        ("bev_open_sheet_v_s2", 1e-5, False, False),
        ("gf_rails_bary", 1e-5, False, False),
        ("gf_rails_simple", 1e-5, False, False),
        ("gf_closed_span_off", 1e-5, False, False),
    ]

    for cid, tol, check_vol, check_mats in cases:
        a, b = rust[cid], ref[cid]
        v_err = sorted_verts_err(a["verts"], b["verts"])
        a_err = abs(a["polygon_area"] - b["area"])
        vol_err = abs(a["volume"] - b["volume"]) if (check_vol and b["watertight"]) else 0.0
        vc_ok = len(a["verts"]) == len(b["verts"])
        fc_ok = len(a["faces"]) == len(b["faces"])
        wt_ok = a["watertight"] == b["watertight"]
        vol_ok = (not check_vol) or (not b["watertight"]) or (vol_err <= tol * 10)
        mat_ok = (not check_mats) or (sorted(a["face_mats"]) == sorted(b["face_mats"]) and sorted(a["face_smooth"]) == sorted(b["face_smooth"]))
        worst = max(v_err, a_err, vol_err)
        ok = vc_ok and fc_ok and wt_ok and v_err <= tol and a_err <= tol * 20 and vol_ok and mat_ok
        add_check(f"bmesh.{cid}", ok, worst, {
            "verts": [len(a["verts"]), len(b["verts"])],
            "faces": [len(a["faces"]), len(b["faces"])],
            "v_err": v_err,
            "area_err": a_err,
            "vol": [round(a["volume"], 6), round(b["volume"], 6)],
            "vol_err": vol_err,
            "wt": [a["watertight"], b["watertight"]],
        })

    # Extrude region side-quad material/smooth inheritance:
    # Verify exact match of side-quad (mat, smooth) multiset by face normal direction!
    # Rust fixture used face indices 0..5, so check directly that NO side quad inherited top face's mat=9
    # AND every side quad matches the adjacent unselected face sharing its normal.
    er = rust["extrude_region_mats"]
    eb = ref["extrude_region_mats"]
    top_count_r = sum(1 for m in er["face_mats"] if m == 9)
    top_count_b = sum(1 for m in eb["face_mats"] if m == 9)
    side_inherit_ok = True
    for i, f in enumerate(er["faces"]):
        if i >= 6:
            # Side quad added during extrude: must match one of the original side faces (faces 0..6 excluding top_idx where mat==9)
            n = er["face_normals"][i]
            match_orig = [
                (er["face_mats"][j], er["face_smooth"][j])
                for j in range(6)
                if sum(abs(er["face_normals"][j][k] - n[k]) for k in range(3)) < 1e-6
            ]
            if not match_orig or (er["face_mats"][i], er["face_smooth"][i]) != match_orig[0]:
                side_inherit_ok = False
    er_v_err = sorted_verts_err(er["verts"], eb["verts"])
    er_vol_err = abs(er["volume"] - eb["volume"])
    er_ok = (top_count_r == 1 and top_count_b == 1 and side_inherit_ok and er_v_err <= 1e-5 and er_vol_err <= 1e-5 and er["watertight"])
    add_check("bmesh.extrude_region_side_mat_smooth", er_ok, max(er_v_err, er_vol_err), {
        "top_mat_faces": [top_count_r, top_count_b],
        "side_inherit_ok": side_inherit_ok,
        "face_mats": er["face_mats"],
        "face_smooth": er["face_smooth"],
        "v_err": er_v_err,
        "vol_err": er_vol_err,
    })

    passed = sum(1 for c in checks if c["status"] == "PASS")
    failed = len(checks) - passed
    report = {
        "wave": "W279",
        "suite": "bmesh_bevel_gridfill_extrude_parity",
        "blender_version": ref["blender_version"],
        "build_hash": ref["build_hash"],
        "passed": passed,
        "failed": failed,
        "total": len(checks),
        "max_abs_error": max((c["max_abs_error"] for c in checks if math.isfinite(c["max_abs_error"])), default=0.0),
        "checks": checks,
    }
    REPORT.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(f"W279 BMesh parity: {passed}/{len(checks)} PASS, failed={failed}, max_abs_error={report['max_abs_error']:.3e}")
    for c in checks:
        if c["status"] != "PASS":
            print(f"  FAIL {c['id']}: {c['detail']}")
    sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    run()
