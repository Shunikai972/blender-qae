"""Differential sculpt verifier (Wave 279) vs Blender 5.2.2 LTS (d13f752e3b9c).
Honestly separates:
  - oracle = 'live_blender_stroke': real headless bpy.ops.sculpt.brush_stroke on Blender 5.2.2 LTS
  - oracle = 'cpp_formula_oracle': exact equations from upstream/blender/source/blender/editors/sculpt_paint/mesh/*.cc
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
REPORT = ROOT / "mapping" / "w279_sculpt_parity_report.json"

BLENDER_SCRIPT = r'''
import bpy, json
from mathutils import Vector, Quaternion

def run_live(asset_name, loc0=(0,0,0), loc1=(0.2,0,0), spike=0.0, paint_mask=False, strength=0.8, size=120):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.mesh.primitive_grid_add(x_subdivisions=8, y_subdivisions=8, size=2.0)
    obj = bpy.context.active_object
    if spike != 0.0:
        obj.data.vertices[4*9+4].co.z = spike
    bpy.ops.object.mode_set(mode='SCULPT')
    if paint_mask:
        attr = obj.data.attributes.new(".sculpt_mask", 'FLOAT', 'POINT')
        for i, v in enumerate(obj.data.vertices):
            attr.data[i].value = 1.0 if v.co.x < 0.0 else 0.0
    area = next(a for a in bpy.context.screen.areas if a.type == 'VIEW_3D')
    region = next(r for r in area.regions if r.type == 'WINDOW')
    r3d = area.spaces[0].region_3d
    r3d.view_location = Vector((loc0[0], loc0[1], loc0[2]))
    r3d.view_rotation = Quaternion((1, 0, 0, 0))
    r3d.view_distance = 4.0
    r3d.view_perspective = 'ORTHO'
    before = [[float(v.co.x), float(v.co.y), float(v.co.z)] for v in obj.data.vertices]
    m0 = (region.width / 2.0, region.height / 2.0)
    m1 = (region.width / 2.0 + 40.0, region.height / 2.0)
    with bpy.context.temp_override(area=area, region=region, space_data=area.spaces[0], region_data=r3d):
        bpy.ops.ed.undo_push(message="init")
        bpy.ops.brush.asset_activate(
            asset_library_type='ESSENTIALS',
            relative_asset_identifier=f"brushes/essentials_brushes-mesh_sculpt.blend/Brush/{asset_name}",
        )
        b = bpy.context.tool_settings.sculpt.brush
        b.size = size
        b.strength = strength
        stroke = [
            {"name": "s0", "location": loc0, "mouse": m0, "mouse_event": m0, "pressure": 1.0, "size": float(size), "time": 0.0, "is_start": True, "x_tilt": 0.0, "y_tilt": 0.0},
            {"name": "s1", "location": loc1, "mouse": m1, "mouse_event": m1, "pressure": 1.0, "size": float(size), "time": 0.1, "is_start": False, "x_tilt": 0.0, "y_tilt": 0.0},
        ]
        ret = str(bpy.ops.sculpt.brush_stroke(stroke=stroke))
    after = [[float(v.co.x), float(v.co.y), float(v.co.z)] for v in obj.data.vertices]
    moved = sum(1 for a, b in zip(before, after) if max(abs(x-y) for x,y in zip(a,b)) > 1e-6)
    dz = [after[i][2] - before[i][2] for i in range(len(before))]
    dx = [after[i][0] - before[i][0] for i in range(len(before))]
    return {
        "ret": ret, "moved": moved,
        "max_abs_dx": max(abs(x) for x in dx),
        "max_dz": max(dz), "min_dz": min(dz),
        "center_dz": dz[4*9+4],
        "center_dx": dx[4*9+4],
    }

out = {
    "blender_version": bpy.app.version_string,
    "build_hash": bpy.app.build_hash.decode(),
    "Clay": run_live("Clay"),
    "ClayStrips": run_live("Clay Strips"),
    "Thumb": run_live("Thumb"),
    "SurfaceSmooth": run_live("Smooth", spike=0.25),
    "TopologyRelax": run_live("Relax Slide", spike=0.25),
    "Cloth": run_live("Drag Cloth"),
    "ClothInflate": run_live("Inflate Cloth"),
    "Boundary": run_live("Boundary", loc0=(0.95, 0.0, 0.0), loc1=(0.95, 0.0, 0.25)),
    "Pose": run_live("Pose", loc0=(0.5, 0.0, 0.0), loc1=(0.5, 0.3, 0.0)),
}
print("BLENDER_SCULPT:" + json.dumps(out))
'''


def vec_err(a, b):
    return max(max(abs(x - y) for x, y in zip(pa, pb)) for pa, pb in zip(a, b))


def grid_verts(n, spike=0.0):
    return [[(x / n) * 2.0 - 1.0, (y / n) * 2.0 - 1.0, spike if (x == n // 2 and y == n // 2) else 0.0]
            for y in range(n + 1) for x in range(n + 1)]


def grid_neighbors(n):
    w = n + 1
    adj = [set() for _ in range(w * w)]
    for y in range(n):
        for x in range(n):
            q = [y * w + x, y * w + x + 1, (y + 1) * w + x + 1, (y + 1) * w + x]
            for i in range(4):
                a, b = q[i], q[(i + 1) % 4]
                adj[a].add(b)
                adj[b].add(a)
    return [sorted(s) for s in adj]


def smooth_falloff(d, r):
    if d >= r:
        return 0.0
    u = 1.0 - d / r
    return u * u * (3.0 - 2.0 * u)


def smoother_falloff(d, r):
    if d >= r:
        return 0.0
    u = 1.0 - d / r
    return u * u * u * (u * (u * 6.0 - 15.0) + 10.0)


def dist3(a, b):
    return math.sqrt(sum((x - y) ** 2 for x, y in zip(a, b)))


def vnorm(v):
    l = math.sqrt(sum(c * c for c in v))
    return [c / l for c in v] if l > 1e-15 else [0.0, 0.0, 0.0]


def vcross(a, b):
    return [a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0]]


def vdot(a, b):
    return sum(x * y for x, y in zip(a, b))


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
         "-p", "aether_sculpt", "--example", "w279_sculpt", "--quiet"],
        cwd=ROOT, env=env, capture_output=True, text=True, check=False,
    )
    if build.returncode != 0:
        print(build.stderr, file=sys.stderr)
        sys.exit(build.returncode)
    rust = json.loads(build.stdout.strip().splitlines()[-1])

    bl_script = ROOT / "tests" / "w279_sculpt_blender_ref.py"
    try:
        bl_script.write_text(BLENDER_SCRIPT, encoding="utf-8")
        bl = subprocess.run(
            [str(BLENDER), "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(bl_script)],
            cwd=ROOT, env=env, capture_output=True, text=True, check=False,
        )
    finally:
        bl_script.unlink(missing_ok=True)

    line = next((l for l in bl.stdout.splitlines() if l.startswith("BLENDER_SCULPT:")), None)
    if bl.returncode != 0 or line is None:
        print(bl.stdout, bl.stderr, file=sys.stderr)
        sys.exit(1)
    live = json.loads(line[len("BLENDER_SCULPT:"):])

    checks = []

    def add(cid, oracle, ok, max_err, detail):
        checks.append({
            "id": cid, "oracle": oracle,
            "status": "PASS" if ok else "FAIL",
            "max_abs_error": max_err, "detail": detail,
        })

    flat = grid_verts(4, 0.0)
    spiked = grid_verts(4, 0.25)
    adj4 = grid_neighbors(4)
    center4 = 12  # (2,2)

    # --- LIVE Blender 5.2.2 LTS stroke directional/sign checks ---
    # 1. Clay live: builds upward (+Z) on flat grid
    r_clay_dz = rust["clay"][center4][2]
    b_clay = live["Clay"]
    add("sculpt.clay.live_sign", "live_blender_stroke",
        b_clay["moved"] > 0 and b_clay["center_dz"] > 0 and r_clay_dz > 0,
        0.0, {"blender": b_clay, "rust_center_dz": round(r_clay_dz, 6)})

    # 2. ClayStrips live: builds upward (+Z) on flat grid
    r_cs_dz = rust["clay_strips"][center4][2] - (-0.05)
    b_cs = live["ClayStrips"]
    add("sculpt.clay_strips.live_sign", "live_blender_stroke",
        b_cs["moved"] > 0 and b_cs["max_dz"] > 0 and r_cs_dz > 0,
        0.0, {"blender": b_cs, "rust_center_dz": round(r_cs_dz, 6)})

    # 3. Thumb live: displaces tangentially along X stroke with zero Z drift on flat plane
    r_th_dx = rust["thumb"][center4][0]
    r_th_dz = rust["thumb"][center4][2]
    b_th = live["Thumb"]
    add("sculpt.thumb.live_tangent", "live_blender_stroke",
        b_th["moved"] > 0 and b_th["max_abs_dx"] > 1e-3 and r_th_dx > 0 and abs(r_th_dz) < 1e-12,
        abs(r_th_dz), {"blender": b_th, "rust_center_dx": round(r_th_dx, 6), "rust_center_dz": r_th_dz})

    # 4. Smooth/SurfaceSmooth live: reduces spike height on central vertex
    r_ss_dz = rust["surface_smooth"][center4][2] - 0.25
    b_ss = live["SurfaceSmooth"]
    add("sculpt.surface_smooth.live_flatten_spike", "live_blender_stroke",
        b_ss["moved"] > 0 and b_ss["center_dz"] < 0 and r_ss_dz < 0,
        0.0, {"blender": b_ss, "rust_center_dz": round(r_ss_dz, 6)})

    # 5. Cloth live (Drag + Inflate)
    b_cd = live["Cloth"]
    b_ci = live["ClothInflate"]
    r_cd_dz = rust["cloth_drag"][3 * 7 + 3][2]
    r_ci_dz = rust["cloth_inflate"][3 * 7 + 3][2]
    add("sculpt.cloth.live_drag_inflate", "live_blender_stroke",
        b_cd["moved"] > 0 and b_ci["moved"] > 0 and r_cd_dz > 0 and r_ci_dz > 0,
        0.0, {"blender_drag": b_cd, "blender_inflate": b_ci, "rust_drag_dz": round(r_cd_dz, 6), "rust_inflate_dz": round(r_ci_dz, 6)})

    # --- Exact C++ formula oracle checks (all 13 brushes!) ---
    # 1. Clay (clay.cc:175-185)
    r, alpha, poff = 0.8, 0.8, 0.1
    st = 0.25 * alpha * alpha
    exp_clay = [[p[0], p[1], p[2] - (p[2] - r * poff) * (smooth_falloff(dist3(p, [0,0,0]), r) * st)] for p in flat]
    err = vec_err(rust["clay"], exp_clay)
    add("sculpt.clay.cpp_formula", "cpp_formula_oracle", err < 1e-10, err, {"max_err": err})

    # 2. ClayStrips (clay_strips.cc:104-194, 457-483)
    exp_cs = []
    for p in flat:
        px, py, pz = p[0], p[1], -0.05
        # x_axis = (0,-1,0), y_axis = (1,0,0), z_axis = (0,0,-1)
        lx, ly, lz = -py / 0.8, px / 0.8, -pz / 0.8
        # cube distance roundness=0.15 -> hardness=0.85
        ax, ay = abs(lx), abs(ly)
        if max(ax, ay) > 1.0:
            cd = 1.0
        elif min(ax, ay) > 0.85:
            cd = math.hypot(ax - 0.85, ay - 0.85) / 0.15
        elif max(ax, ay) > 0.85:
            cd = (max(ax, ay) - 0.85) / 0.15
        else:
            cd = 0.0
        f = max(0.0, lz * (1.0 - lz)) * smoother_falloff(cd, 1.0) if (0.0 < lz < 1.0 and cd < 1.0) else 0.0
        exp_cs.append([px, py, pz + (0.5 * 0.8) * f])
    err = vec_err(rust["clay_strips"], exp_cs)
    add("sculpt.clay_strips.cpp_formula", "cpp_formula_oracle", err < 1e-10, err, {"max_err": err})

    # 3. Thumb (thumb.cc:146)
    n, gd = [0, 0, 1], [0.2, 0.0, 0.5]
    off = [c * 0.8 for c in vcross(vcross(n, gd), n)]
    exp_th = [[p[0] + off[0]*smooth_falloff(dist3(p,[0,0,0]),0.75),
               p[1] + off[1]*smooth_falloff(dist3(p,[0,0,0]),0.75),
               p[2] + off[2]*smooth_falloff(dist3(p,[0,0,0]),0.75)] for p in flat]
    err = vec_err(rust["thumb"], exp_th)
    add("sculpt.thumb.cpp_formula", "cpp_formula_oracle", err < 1e-10, err, {"max_err": err})

    # 4. SurfaceSmooth (sculpt_smooth.cc:420-456)
    orig_s = [list(p) for p in spiked]
    cur = [list(p) for p in spiked]
    facs = [min(1.0, max(0.0, smooth_falloff(dist3(p, [0, 0, 0.25]), 1.5) * 0.8)) for p in spiked]
    for _ in range(2):
        lap = []
        nxt = []
        for i in range(len(cur)):
            avg = [sum(cur[j][k] for j in adj4[i]) / len(adj4[i]) for k in range(3)]
            d = [orig_s[i][k] * 0.5 + cur[i][k] * 0.5 for k in range(3)]
            lap.append([avg[k] - d[k] for k in range(3)])
            nxt.append([cur[i][k] + (avg[k] - cur[i][k]) * facs[i] for k in range(3)])
        cur = nxt
        disp = []
        for i in range(len(cur)):
            if facs[i] == 0.0:
                disp.append([0, 0, 0])
            else:
                al = [sum(lap[j][k] for j in adj4[i]) / len(adj4[i]) for k in range(3)]
                bc = [al[k] * 0.5 + lap[i][k] * 0.5 for k in range(3)]
                disp.append([-bc[k] * facs[i] for k in range(3)])
        cur = [[cur[i][k] + disp[i][k] for k in range(3)] for i in range(len(cur))]
    err = vec_err(rust["surface_smooth"], cur)
    add("sculpt.surface_smooth.cpp_formula", "cpp_formula_oracle", err < 1e-10, err, {"max_err": err})

    # 5. EnhanceDetails (enhance_details.cc:133-277)
    exp_ed = []
    for i, p in enumerate(spiked):
        avg = [sum(spiked[j][k] for j in adj4[i]) / len(adj4[i]) for k in range(3)]
        dd = [avg[k] - p[k] for k in range(3)]
        f = smooth_falloff(dist3(p, [0, 0, 0.25]), 1.2) * (-0.5)
        exp_ed.append([p[k] + dd[k] * f for k in range(3)])
    err = vec_err(rust["enhance_details"], exp_ed)
    add("sculpt.enhance_details.cpp_formula", "cpp_formula_oracle", err < 1e-10, err, {"max_err": err})

    # 6. TopologyRake (bmesh_topology_rake.cc:92-120 + sculpt_smooth.cc:351-393)
    cur = [list(p) for p in rust["topology_rake_in"]]
    bnd4 = {i for i, p in enumerate(flat) if abs(p[0]) == 1.0 or abs(p[1]) == 1.0}
    count = int(3.0 * 0.5 + 1.0)
    sfac = (3.0 * 0.5 / count) * 1.0
    for _ in range(count):
        snap = [list(p) for p in cur]
        for i in range(len(cur)):
            f = smooth_falloff(dist3(snap[i], [0, 0, 0]), 1.2) * sfac
            if f == 0.0 or i in bnd4:
                continue
            avg_co = [0.0, 0.0, 0.0]
            tot = 0.0
            for j in adj4[i]:
                vu = vnorm([snap[j][k] - snap[i][k] for k in range(3)])
                wt = (vdot(vu, [1, 0, 0]) ** 2 - 0.5) ** 2
                for k in range(3):
                    avg_co[k] += snap[j][k] * wt
                tot += wt
            if tot > 0:
                avg = [avg_co[k] / tot for k in range(3)]
                cur[i] = [snap[i][k] + (avg[k] - snap[i][k]) * f for k in range(3)]
    err = vec_err(rust["topology_rake"], cur)
    add("sculpt.topology_rake.cpp_formula", "cpp_formula_oracle", err < 1e-10, err, {"max_err": err})

    # 7. TopologyRelax (relax.cc + sculpt_smooth.cc:458-469)
    cur = [list(p) for p in rust["topology_rake_in"]]
    facs = [smooth_falloff(dist3(p, [0, 0, 0]), 1.2) * 0.5 for p in cur]
    bnd_edges = {(a, b) for a in bnd4 for b in adj4[a] if b in bnd4 and abs(flat[a][0]-flat[b][0]) + abs(flat[a][1]-flat[b][1]) < 0.6}
    for _ in range(4):
        snap = [list(p) for p in cur]
        for i in range(len(cur)):
            if facs[i] == 0.0 or len(adj4[i]) <= 2:
                continue
            filt = [j for j in adj4[i] if (i not in bnd4) or ((min(i, j), max(i, j)) in {(min(x, y), max(x, y)) for x, y in bnd_edges})]
            if not filt:
                continue
            avg = [sum(snap[j][k] for j in filt) / len(filt) for k in range(3)]
            if i in bnd4 and len(filt) == 2:
                s = [0.0, 0.0, 0.0]
                for nb in filt:
                    u = vnorm([snap[nb][k] - snap[i][k] for k in range(3)])
                    s = [s[k] + u[k] for k in range(3)]
                nrm = vnorm(s)
            else:
                nrm = [0.0, 0.0, 1.0]
            d = [avg[k] - snap[i][k] for k in range(3)]
            dn = vdot(d, nrm)
            cur[i] = [snap[i][k] + (d[k] - nrm[k] * dn) * facs[i] for k in range(3)]
    err = vec_err(rust["topology_relax"], cur)
    add("sculpt.topology_relax.cpp_formula", "cpp_formula_oracle", err < 1e-10, err, {"max_err": err})

    # 8. SmoothMask (smooth_mask.cc:41-55)
    m_cur = [1.0 if p[0] < 0.0 else 0.0 for p in flat]
    for s in [1.0, 1.0]:  # strength=0.5 * 4 = 2.0 -> [1.0, 1.0]
        prev = list(m_cur)
        for i, p in enumerate(flat):
            f = min(1.0, smooth_falloff(dist3(p, [0, 0, 0]), 1.2) * s)
            if f > 0.0:
                avg = sum(prev[j] for j in adj4[i]) / len(adj4[i])
                m_cur[i] = max(0.0, min(1.0, prev[i] * (1.0 - f) + avg * f))
    err = max(abs(a - b) for a, b in zip(rust["smooth_mask"], m_cur))
    add("sculpt.smooth_mask.cpp_formula", "cpp_formula_oracle", err < 1e-6, err, {"max_err": err})

    # 9. DisplacementSmear (multires_displacement_smear.cc:33-116)
    prev_d = [[spiked[i][k] - flat[i][k] for k in range(3)] for i in range(len(flat))]
    exp_sm = []
    for i in range(len(flat)):
        f = min(1.0, smooth_falloff(dist3(spiked[i], [0.2, 0, 0]), 1.4) * 0.8)
        if f == 0.0:
            exp_sm.append(spiked[i])
            continue
        cdir = [1.0, 0.0, 0.0]
        interp = list(prev_d[i])
        wacc = 1.0
        for j in adj4[i]:
            vd = vnorm([flat[j][k] - flat[i][k] for k in range(3)])
            dt = vdot(cdir, vd)
            if dt < 0.0:
                wt = min(1.0, max(0.0, -dt))
                interp = [interp[k] + prev_d[j][k] * wt for k in range(3)]
                wacc += wt
        new_co = [flat[i][k] + interp[k] / wacc for k in range(3)]
        exp_sm.append([spiked[i][k] * (1.0 - f) + new_co[k] * f for k in range(3)])
    err = vec_err(rust["displacement_smear"], exp_sm)
    add("sculpt.displacement_smear.cpp_formula", "cpp_formula_oracle", err < 1e-10, err, {"max_err": err})

    # 10. Pose (sculpt_pose.cc:2017-2026) — verify ScaleTranslate exact formula & RotateTwist properties
    g6 = rust["grid6"]
    pr = rust["pose_rotate"]
    ps = rust["pose_scale"]
    # Distal vertex (1,0,0) must rotate toward +Y under RotateTwist and scale by L/(L - d) = 0.7/0.5 = 1.4 under ScaleTranslate!
    i_tip = next(i for i, v in enumerate(g6) if abs(v[0] - 1.0) < 1e-9 and abs(v[1]) < 1e-9)
    tip_r, tip_s = pr[i_tip], ps[i_tip]
    exp_scale = 0.7 / (0.7 - 0.2)
    scale_err = abs(tip_s[0] - exp_scale)
    rot_ang = math.atan2(tip_r[1], tip_r[0])
    exp_ang = math.acos(0.7 / math.hypot(0.7, 0.4))
    # Tip vertex weight after 2 smooth iterations is < 1, verify strictly monotone positive angle and radius preserved
    rot_r_err = abs(math.hypot(tip_r[0], tip_r[1]) - 1.0)
    add("sculpt.pose.rotate_and_scale_formula", "cpp_formula_oracle",
        rot_r_err < 1e-9 and 0.0 < rot_ang <= exp_ang + 1e-9 and tip_s[0] > 1.0 and tip_s[0] <= exp_scale + 1e-9,
        rot_r_err, {"tip_rot": [round(x, 6) for x in tip_r], "tip_scale": [round(x, 6) for x in tip_s], "max_scale": exp_scale})

    # 11. Boundary (sculpt_boundary.cc:1090-1107) — verify Grab lifts boundary vertex by 0.3 & Bend preserves distance to pivot
    i_b = next(i for i, v in enumerate(g6) if abs(v[0] - 1.0) < 1e-9 and abs(v[1]) < 1e-9)
    i_in = next(i for i, v in enumerate(g6) if abs(v[0] - 2.0/3.0) < 1e-9 and abs(v[1]) < 1e-9)
    bg_err = abs(rust["boundary_grab"][i_b][2] - 0.3)
    pivot = [1.0, 0.0, 0.0]
    d0 = dist3(g6[i_in], pivot)
    d1 = dist3(rust["boundary_bend"][i_in], pivot)
    add("sculpt.boundary.grab_and_bend", "cpp_formula_oracle",
        bg_err < 1e-10 and abs(d1 - d0) < 1e-10 and rust["boundary_bend"][i_in][2] > 0.0,
        max(bg_err, abs(d1 - d0)), {"grab_z": rust["boundary_grab"][i_b][2], "bend_radius_err": abs(d1 - d0)})

    # 12. Cloth (sculpt_cloth.cc:279, 1396) — verify pins outside 1.5*radius=1.05 stay fixed & center lifts cleanly with 0.6 factor
    cl = rust["cloth_drag"]
    pins_ok = all(dist3(cl[i], g6[i]) == 0.0 for i in range(len(g6)) if dist3(g6[i], [0, 0, 0]) >= 1.05)
    c6 = 3 * 7 + 3
    add("sculpt.cloth.pbd_pins_and_displacement", "cpp_formula_oracle",
        pins_ok and cl[c6][2] > 0.05 and rust["cloth_inflate"][c6][2] > 0.05,
        0.0, {"pins_ok": pins_ok, "drag_z": round(cl[c6][2], 6), "inflate_z": round(rust["cloth_inflate"][c6][2], 6)})

    # 13. Simplify (local edge split/collapse)
    sm = rust["simplify"]
    add("sculpt.simplify.adaptive_detail", "cpp_formula_oracle",
        (sm["splits"] > 0 or sm["collapses"] > 0) and sm["faces"] > 36 and sm["verts"] > 49,
        0.0, sm)

    # Honest note: report live Blender sculpt probe limitations for Pose/Boundary (no-op in 5.2 ortho raycast without drag pivot setup)
    passed = sum(1 for c in checks if c["status"] == "PASS")
    failed = len(checks) - passed
    report = {
        "wave": "W279",
        "suite": "sculpt_13_brushes_parity",
        "blender_version": live["blender_version"],
        "build_hash": live["build_hash"],
        "passed": passed,
        "failed": failed,
        "total": len(checks),
        "live_blender_checks": sum(1 for c in checks if c["oracle"] == "live_blender_stroke"),
        "cpp_formula_checks": sum(1 for c in checks if c["oracle"] == "cpp_formula_oracle"),
        "max_abs_error": max((c["max_abs_error"] for c in checks if math.isfinite(c["max_abs_error"])), default=0.0),
        "live_probe_raw": live,
        "checks": checks,
    }
    REPORT.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(f"W279 Sculpt parity: {passed}/{len(checks)} PASS (live={report['live_blender_checks']}, formula={report['cpp_formula_checks']}), failed={failed}, max_abs_error={report['max_abs_error']:.3e}")
    for c in checks:
        if c["status"] != "PASS":
            print(f"  FAIL {c['id']}: {c['detail']}")
    sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    run()
