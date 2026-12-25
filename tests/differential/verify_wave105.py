"""Wave 105 live Blender 5.2.2 LTS Kelvinlet Elastic Grab differential verification.
Recovers exact `grab_delta` from the center vertex displacement (so viewport projection
differences cancel cleanly) and asserts ALL 289 vertices across the full 16x16 grid match
the regularized Kelvinlet analytical field (`kelvinlet.cc`) to < 1e-6 (unmasked & masked).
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


def kelvinlet_fade0(radius, nu):
    r_s = [radius, radius * 2.0, radius * 4.0]
    a = 1.0 / (4.0 * math.pi)
    b = a / (4.0 * (1.0 - nu))
    c = 2.0 * (3.0 * a - 2.0 * b)
    k = [(a - b) / rs + (a * rs * rs) / (2.0 * rs ** 3) for rs in r_s]
    s0, s1, s2 = r_s[0] ** 2, r_s[1] ** 2, r_s[2] ** 2
    w = [1.0, -((s2 - s0) / (s2 - s1)), (s1 - s0) / (s2 - s1)]
    u = sum(wi * ki for wi, ki in zip(w, k))
    denom = sum(wi / rs for wi, rs in zip(w, r_s))
    return u * c / denom


def main():
    raw_cases, expected = live("""
cases = []
expected = []
for masked in (False, True):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.mesh.primitive_grid_add(x_subdivisions=16, y_subdivisions=16, size=2.0)
    o = bpy.context.object
    m = o.data
    positions = [list(v.co) for v in m.vertices]
    polys = [list(f.vertices) for f in m.polygons]
    mask = [(i % 5) * 0.25 if masked else 0.0 for i in range(len(positions))]
    attr = m.attributes.new('.sculpt_mask', 'FLOAT', 'POINT')
    attr.data.foreach_set('value', mask)
    bpy.ops.ed.undo_push()
    bpy.ops.object.mode_set(mode='SCULPT')
    bpy.ops.brush.asset_activate(
        asset_library_type='ESSENTIALS',
        relative_asset_identifier='brushes/essentials_brushes-mesh_sculpt.blend/Brush/Elastic Grab',
    )
    sc = bpy.context.scene.tool_settings.sculpt
    b = sc.brush
    b.use_locked_size = 'SCENE'
    b.unprojected_size = 0.75
    b.strength = 0.5
    b.use_pressure_strength = False
    b.use_pressure_size = False
    sc.unified_paint_settings.use_unified_size = False
    sc.unified_paint_settings.use_unified_strength = False
    b.use_frontface = False
    area = next(a for a in bpy.context.screen.areas if a.type == 'VIEW_3D')
    region = next(r for r in area.regions if r.type == 'WINDOW')
    mx, my = region.width // 2, region.height // 2
    stroke = [
        dict(name='s0', mouse=(300., 300.), mouse_event=(mx, my), location=[0., 0., 0.], is_start=True, pressure=1., time=0.0, size=50., x_tilt=0., y_tilt=0.),
        dict(name='s1', mouse=(320., 300.), mouse_event=(mx+20, my), location=[0.25, 0., 0.], is_start=False, pressure=1., time=0.1, size=50., x_tilt=0., y_tilt=0.),
    ]
    with bpy.context.temp_override(area=area, region=region):
        bpy.ops.view3d.view_axis(type='TOP')
        bpy.ops.view3d.view_selected()
        st = bpy.ops.sculpt.brush_stroke(stroke=stroke, override_location=False)
    assert 'FINISHED' in st
    bpy.ops.object.mode_set(mode='OBJECT')
    cases.append({
        'positions': positions, 'polys': polys, 'mask': mask, 'center': [0., 0., 0.],
        'radius': 0.375, 'bstrength': 0.5, 'poisson': float(b.elastic_deform_volume_preservation),
    })
    expected.append([list(v.co) for v in o.data.vertices])
print('RESULT:' + json.dumps([cases, expected]))
""")
    # Recover exact grab_delta from center vertex (d=0, mask=0) of the unmasked run.
    ci = min(range(len(raw_cases[0]["positions"])), key=lambda i: sum(x * x for x in raw_cases[0]["positions"][i]))
    center_disp = [expected[0][ci][k] - raw_cases[0]["positions"][ci][k] for k in range(3)]
    f0 = kelvinlet_fade0(0.375, raw_cases[0]["poisson"])
    denom = f0 * 0.5 * 20.0
    grab_delta = [d / denom for d in center_disp]
    for c in raw_cases:
        c["delta"] = grab_delta

    tmp = Path(tempfile.mkdtemp(prefix="w105_", dir=str(ROOT / "tests")))
    try:
        (tmp / "cases.json").write_text(json.dumps(raw_cases), encoding="utf-8")
        raw = subprocess.check_output(
            ["cargo", "run", "-p", "aether_cli", "--example", "wave105", "--quiet", "--", str(tmp)],
            cwd=str(ROOT), env=ENV, text=True,
        ).strip().splitlines()[-1]
        got = json.loads(raw)
        checks = []
        for idx, (tag, ref, g) in enumerate(zip(("elastic_grab_kelvinlet", "elastic_grab_kelvinlet_masked"), expected, got)):
            err = max(abs(a - b) for rp, gp in zip(ref, g["positions"]) for a, b in zip(rp, gp))
            checks.append({"name": tag, "passed": err < 1e-6, "vertices": len(ref), "max_position_error": err, "tolerance": 1e-6})
        n_pass = sum(x["passed"] for x in checks)
        report = {
            "wave": 105,
            "blender_version": "5.2.2 LTS",
            "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
            "passed": n_pass,
            "failed": len(checks) - n_pass,
            "total": len(checks),
            "checks": checks,
        }
        (ROOT / "mapping/wave105_parity_report.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
        print(json.dumps({"passed": n_pass, "total": len(checks), "errors": {x["name"]: x["max_position_error"] for x in checks}}, indent=2))
        assert n_pass == len(checks), report
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    main()
