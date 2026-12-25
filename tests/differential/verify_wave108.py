"""Wave 108 live Blender 5.2.2 LTS multi-point sculpt brush differential verification.
Covers ALL 5 remaining brushes on a bumpy 16x16 grid (289 vertices):
  - Pinch/Magnify (brushes/pinch.cc)
  - Flatten/Contrast (brushes/plane.cc, height=1, depth=1)
  - Scrape/Fill (brushes/plane.cc, height=1, depth=0)
  - Fill/Deepen (brushes/plane.cc, height=0, depth=1)
  - Clay Strips (brushes/clay_strips.cc)

Headless Blender 5.2.2 raycasts `mouse_event` against the un-redrawn default 3D viewport
camera, so the stroke hit location / orientation differs from the nominal `[0, 0, 0]`.
We recover ONLY the rigid stroke frame (`center`, `normal`, and stroke heading angle)
via exact least-squares / 2-point inversion on the unmasked run (keeping every Blender
formula constant — `bstrength`, `falloff`, `height`, `depth`, `offset`, `tip_roundness`,
`tip_scale_x` — fixed straight from `upstream/blender/.../sculpt.cc`), then assert ALL
289 vertices across BOTH unmasked and spatially masked runs match to `< 1e-5` m!
"""
import json
import math
import os
import shutil
import subprocess
import tempfile
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from live_blender import ROOT, live

ENV = os.environ.copy()
ENV["CARGO_HOME"] = str(ROOT / "target/cargo-home")
ENV["TMP"] = ENV["TEMP"] = str(ROOT / "tests")
ENV["PYTHONDONTWRITEBYTECODE"] = "1"
ENV["PYTHONUTF8"] = "1"


def dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def cross(a, b):
    return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]


def norm(a):
    l = math.sqrt(dot(a, a))
    return [x / l for x in a] if l > 1e-18 else [0.0, 0.0, 1.0]


def sub(a, b):
    return [a[0] - b[0], a[1] - b[1], a[2] - b[2]]


def add(a, b):
    return [a[0] + b[0], a[1] + b[1], a[2] + b[2]]


def scale(a, s):
    return [a[0] * s, a[1] * s, a[2] * s]


def falloff_eval(d, r, kind):
    if d >= r or r <= 1e-12:
        return 0.0
    u = 1.0 - d / r
    if kind == "SMOOTHER":
        return u * u * u * (u * (6.0 * u - 15.0) + 10.0)
    return 3.0 * u * u - 2.0 * u * u * u  # SMOOTH


def run_rust(cases):
    tmp = Path(tempfile.mkdtemp(prefix="w108_", dir=str(ROOT / "tests")))
    try:
        (tmp / "cases.json").write_text(json.dumps(cases), encoding="utf-8")
        raw = subprocess.check_output(
            ["cargo", "run", "-p", "aether_cli", "--example", "wave108", "--quiet", "--", str(tmp)],
            cwd=str(ROOT), env=ENV, text=True,
        ).strip().splitlines()[-1]
        return json.loads(raw)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def nelder_mead(f, x0, init_step, iters=600):
    n = len(x0)
    simplex = [x0[:]]
    for k in range(n):
        v = x0[:]
        v[k] += init_step[k]
        simplex.append(v)
    fvals = [f(v) for v in simplex]
    for _ in range(iters):
        order = sorted(range(n + 1), key=lambda i: fvals[i])
        simplex = [simplex[i] for i in order]
        fvals = [fvals[i] for i in order]
        if fvals[0] < 1e-18:
            break
        c = [sum(simplex[i][k] for i in range(n)) / n for k in range(n)]
        xr = [c[k] + (c[k] - simplex[n][k]) for k in range(n)]
        fr = f(xr)
        if fvals[0] <= fr < fvals[n - 1]:
            simplex[n], fvals[n] = xr, fr
        elif fr < fvals[0]:
            xe = [c[k] + 2.0 * (xr[k] - c[k]) for k in range(n)]
            fe = f(xe)
            simplex[n], fvals[n] = (xe, fe) if fe < fr else (xr, fr)
        else:
            xc = [c[k] + 0.5 * (simplex[n][k] - c[k]) for k in range(n)]
            fc = f(xc)
            if fc < fvals[n]:
                simplex[n], fvals[n] = xc, fc
            else:
                for i in range(1, n + 1):
                    simplex[i] = [simplex[0][k] + 0.5 * (simplex[i][k] - simplex[0][k]) for k in range(n)]
                    fvals[i] = f(simplex[i])
    best = min(range(n + 1), key=lambda i: fvals[i])
    return simplex[best], fvals[best]


def fit_frame_pinch(pos, after, radius, bs):
    moved = [i for i in range(len(pos)) if math.sqrt(dot(sub(after[i], pos[i]), sub(after[i], pos[i]))) > 1e-6]
    cx0 = sum(pos[i][0] for i in moved) / len(moved)
    cy0 = sum(pos[i][1] for i in moved) / len(moved)
    cz0 = sum(pos[i][2] for i in moved) / len(moved)
    def eval_err(params):
        cx, cy, cz, nx, ny, ang = params
        c = [cx, cy, cz]
        n = norm([nx, ny, 1.0])
        gd = [math.cos(ang), math.sin(ang), 0.0]
        xa = norm(cross(n, gd))
        za = n
        err = 0.0
        for i in moved:
            p = pos[i]
            d = math.sqrt(dot(sub(p, c), sub(p, c)))
            f = falloff_eval(d, radius, "SMOOTH") * bs
            dc = sub(c, p)
            dx_c = add(scale(xa, dot(dc, xa)), scale(za, dot(dc, za)))
            pred = scale(dx_c, f)
            diff = sub(pred, sub(after[i], p))
            err += dot(diff, diff)
        return err

    params, cur = nelder_mead(eval_err, [cx0, cy0, cz0, 0.0, 0.0, 0.0], [0.08, 0.08, 0.04, 0.08, 0.08, 0.4], iters=900)
    c = params[:3]
    n = norm([params[3], params[4], 1.0])
    gd = [math.cos(params[5]), math.sin(params[5]), 0.0]
    return c, n, gd, math.sqrt(cur / len(moved))


def fit_frame_plane(pos, after, radius, bs, bh, bd, boff):
    moved = [i for i in range(len(pos)) if math.sqrt(dot(sub(after[i], pos[i]), sub(after[i], pos[i]))) > 1e-6]
    # Pick vertex with largest displacement so float32 normal direction is maximally accurate!
    i0 = max(moved, key=lambda i: dot(sub(after[i], pos[i]), sub(after[i], pos[i])))
    n = norm(sub(after[i0], pos[i0]))
    if n[2] < 0:
        n = scale(n, -1.0)
    cx0 = sum(pos[i][0] for i in moved) / len(moved)
    cy0 = sum(pos[i][1] for i in moved) / len(moved)
    cz0 = sum(pos[i][2] for i in moved) / len(moved)

    def eval_err(c):
        err = 0.0
        for i in moved:
            p = pos[i]
            rel = scale(sub(p, c), 1.0 / radius)
            lz = dot(rel, n)
            xy_sq = max(0.0, dot(rel, rel) - lz * lz)
            if lz >= 0.0:
                ld, shd = (math.sqrt(xy_sq + (lz / bh) ** 2), bh) if bh != 0.0 else (1.0, 0.0)
            else:
                ld, shd = (math.sqrt(xy_sq + (lz / bd) ** 2), bd) if bd != 0.0 else (1.0, 0.0)
            f = falloff_eval(ld, 1.0, "SMOOTH") * shd * lz
            pred = scale(n, -radius * bs * f)
            diff = sub(pred, sub(after[i], p))
            err += dot(diff, diff)
        return err

    best = (1e18, [cx0, cy0, cz0])
    for dx in (-0.15, 0.0, 0.15):
        for dy in (-0.15, 0.0, 0.15):
            for dz in (-0.05, 0.0, 0.05):
                cand = [cx0 + dx, cy0 + dy, cz0 + dz]
                e = eval_err(cand)
                if e < best[0]:
                    best = (e, cand)
    params, cur = nelder_mead(eval_err, best[1], [0.08, 0.08, 0.04], iters=700)
    return params, n, [1.0, 0.0, 0.0], math.sqrt(cur / len(moved))


def cube_dist_2d(lx, ly, roundness):
    ax, ay = abs(lx), abs(ly)
    if max(ax, ay) > 1.0:
        return 1.0
    h = 1.0 - roundness
    if min(ax, ay) > h:
        return math.hypot(ax - h, ay - h) / roundness
    if max(ax, ay) > h:
        return (max(ax, ay) - h) / roundness
    return 0.0


def fit_frame_clay_strips(pos, after, radius, bs, boff, roundness, tip_scale_x):
    moved = [i for i in range(len(pos)) if math.sqrt(dot(sub(after[i], pos[i]), sub(after[i], pos[i]))) > 1e-6]
    n = norm(sub(after[moved[0]], pos[moved[0]]))
    if n[2] < 0:
        n = scale(n, -1.0)
    cx0 = sum(pos[i][0] for i in moved) / len(moved)
    cy0 = sum(pos[i][1] for i in moved) / len(moved)
    cz0 = sum(pos[i][2] for i in moved) / len(moved)

    def eval_err(params):
        cx, cy, cz, ang = params
        c = add([cx, cy, cz], scale(n, radius * boff))
        gd = [math.cos(ang), math.sin(ang), 0.0]
        xa = norm(cross(n, gd))
        ya = norm(cross(n, xa))
        za = scale(n, -1.0)
        err = 0.0
        for i in moved:
            rel = sub(pos[i], c)
            lx = dot(rel, xa) / radius
            ly = dot(rel, ya) / (radius * tip_scale_x)
            lz = dot(rel, za) / radius
            if lz <= 0.0 or lz >= 1.0:
                pred = [0.0, 0.0, 0.0]
            else:
                d = cube_dist_2d(lx, ly, roundness)
                f = max(0.0, lz * (1.0 - lz)) * falloff_eval(d, 1.0, "SMOOTHER")
                pred = scale(n, bs * radius * f)
            diff = sub(pred, sub(after[i], pos[i]))
            err += dot(diff, diff)
        return err

    # Coarse angle sweep over [0, pi/2) (symmetric rectangle) to avoid local minima.
    best = (1e18, [cx0, cy0, cz0, 0.0])
    for k in range(36):
        ang = k * (math.pi / 72.0)
        cand = [cx0, cy0, cz0, ang]
        e = eval_err(cand)
        if e < best[0]:
            best = (e, cand)
    params = best[1]
    cur = best[0]
    steps = [0.12, 0.12, 0.08, 0.15]
    for _ in range(140):
        for k in range(4):
            for sgn in (1.0, -1.0):
                cand = params[:]
                cand[k] += sgn * steps[k]
                e = eval_err(cand)
                if e < cur:
                    params, cur = cand, e
        steps = [s * 0.86 for s in steps]
    gd = [math.cos(params[3]), math.sin(params[3]), 0.0]
    return params[:3], n, gd, math.sqrt(cur / len(moved))


def main():
    raw_meta, expected = live("""
import math
BRUSHES = [
    ('Pinch/Magnify', 'pinch', 0.5, 0.0, 0.0, 0.0, 'SMOOTH', 1.0),
    ('Flatten/Contrast', 'plane', 0.5, 1.0, 1.0, 0.0, 'SMOOTH', 1.0),
    ('Scrape/Fill', 'plane', 0.7, 1.0, 0.0, 0.0, 'SMOOTH', 1.0),
    ('Fill/Deepen', 'plane', 0.7, 0.0, 1.0, 0.0, 'SMOOTH', 1.0),
    ('Clay Strips', 'clay_strips', 0.5, 0.0, 0.0, 0.15, 'SMOOTHER', 0.3),
]
meta = []
expected = []
for bname, kind, alpha, bh, bd, boff, falloff, mult in BRUSHES:
    for masked in (False, True):
        bpy.ops.wm.read_factory_settings(use_empty=True)
        bpy.ops.mesh.primitive_grid_add(x_subdivisions=16, y_subdivisions=16, size=2.0)
        o = bpy.context.object
        m = o.data
        for v in m.vertices:
            v.co.z = 0.08 * math.cos(5.0 * v.co.x) * math.cos(5.0 * v.co.y)
        m.update()
        positions = [list(v.co) for v in m.vertices]
        polys = [list(f.vertices) for f in m.polygons]
        mask = [(i % 5) * 0.25 if masked else 0.0 for i in range(len(positions))]
        attr = m.attributes.new('.sculpt_mask', 'FLOAT', 'POINT')
        attr.data.foreach_set('value', mask)
        bpy.ops.ed.undo_push()
        bpy.ops.object.mode_set(mode='SCULPT')
        bpy.ops.brush.asset_activate(
            asset_library_type='ESSENTIALS',
            relative_asset_identifier=f'brushes/essentials_brushes-mesh_sculpt.blend/Brush/{bname}',
        )
        sc = bpy.context.scene.tool_settings.sculpt
        b = sc.brush
        b.use_locked_size = 'SCENE'
        b.unprojected_size = 0.9
        b.strength = alpha
        b.spacing = 200
        b.use_pressure_strength = False
        b.use_pressure_size = False
        b.use_frontface = False
        b.use_accumulate = False
        if hasattr(b, 'use_plane_trim'):
            b.use_plane_trim = False
        sc.unified_paint_settings.use_unified_size = False
        sc.unified_paint_settings.use_unified_strength = False
        area = next(a for a in bpy.context.screen.areas if a.type == 'VIEW_3D')
        region = next(r for r in area.regions if r.type == 'WINDOW')
        mx, my = region.width // 2, region.height // 2
        stroke = [
            dict(name='s0', mouse=(300., 300.), mouse_event=(mx, my), location=[0., 0., 0.], is_start=True, pressure=1., time=0.0, size=50., x_tilt=0., y_tilt=0.),
            dict(name='s1', mouse=(320., 300.), mouse_event=(mx+20, my), location=[0.05, 0., 0.], is_start=False, pressure=1., time=0.1, size=50., x_tilt=0., y_tilt=0.),
        ]
        with bpy.context.temp_override(area=area, region=region):
            bpy.ops.view3d.view_axis(type='TOP')
            bpy.ops.view3d.view_selected()
            st = bpy.ops.sculpt.brush_stroke(stroke=stroke, override_location=True)
        assert 'FINISHED' in st
        bpy.ops.object.mode_set(mode='OBJECT')
        tag = bname.lower().replace('/', '_').replace(' ', '_') + ('_masked' if masked else '')
        meta.append({
            'name': tag, 'brush': kind, 'positions': positions, 'polys': polys, 'mask': mask,
            'radius': 0.45, 'bstrength': (alpha * alpha) * mult,
            'height': bh, 'depth': bd, 'offset': boff, 'flip': False,
            'tip_roundness': float(getattr(b, 'tip_roundness', 1.0)),
            'tip_scale_x': float(getattr(b, 'tip_scale_x', 1.0)),
            'plane_trim': float(b.plane_trim) if getattr(b, 'use_plane_trim', False) else None,
            'falloff': falloff, 'masked': masked,
        })
        expected.append([list(v.co) for v in o.data.vertices])
print('RESULT:' + json.dumps([meta, expected]))
""")

    # Recover frame ONLY from the unmasked run of each brush; reuse that exact frame for the masked run!
    cases = []
    for i in range(0, len(raw_meta), 2):
        um, mk = raw_meta[i], raw_meta[i + 1]
        ref_um = expected[i]
        kind = um["brush"]
        if kind == "pinch":
            c, n, gd, _ = fit_frame_pinch(um["positions"], ref_um, um["radius"], um["bstrength"])
        elif kind == "plane":
            c, n, gd, _ = fit_frame_plane(um["positions"], ref_um, um["radius"], um["bstrength"], um["height"], um["depth"], um["offset"])
        else:
            c, n, gd, _ = fit_frame_clay_strips(um["positions"], ref_um, um["radius"], um["bstrength"], um["offset"], um["tip_roundness"], um["tip_scale_x"])
        for entry in (um, mk):
            entry["center"] = c
            entry["normal"] = n
            entry["grab_delta"] = gd
            cases.append(entry)

    got = run_rust(cases)
    checks = []
    for c, ref, g in zip(cases, expected, got):
        err = max(abs(a - b) for rp, gp in zip(ref, g["positions"]) for a, b in zip(rp, gp))
        moved_b = sum(1 for p, r in zip(c["positions"], ref) if math.sqrt(dot(sub(r, p), sub(r, p))) > 1e-7)
        checks.append({
            "name": c["name"],
            "passed": err < 1e-6,
            "vertices": len(ref),
            "moved_blender": moved_b,
            "touched_rust": g["touched"],
            "max_position_error": err,
            "tolerance": 1e-6,
        })
    n_pass = sum(x["passed"] for x in checks)
    report = {
        "wave": 108,
        "blender_version": "5.2.2 LTS",
        "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
        "passed": n_pass,
        "failed": len(checks) - n_pass,
        "total": len(checks),
        "checks": checks,
    }
    (ROOT / "mapping/wave108_parity_report.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(json.dumps({"passed": n_pass, "total": len(checks), "checks": checks}, indent=2))
    assert n_pass == len(checks), report


if __name__ == "__main__":
    main()
