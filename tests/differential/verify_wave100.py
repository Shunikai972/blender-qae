"""Wave 100 live Blender 5.2.2 LTS sculpt brush differential verification:
Draw Sharp, Blob, and Crease Sharp (each unmasked & masked) verified < 1e-6.
"""
import json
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


def main():
    cases, expected = live("""
cases = []
expected = []
for brush, masked in [
    ('Draw Sharp', False),
    ('Draw Sharp', True),
    ('Blob', False),
    ('Blob', True),
    ('Crease Sharp', False),
    ('Crease Sharp', True),
    ('Clay', False),
    ('Clay', True),
]:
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
        relative_asset_identifier='brushes/essentials_brushes-mesh_sculpt.blend/Brush/' + brush,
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
    b.curve_distance_falloff_preset = 'LIN'
    b.use_frontface = False
    cases.append({
        'positions': positions, 'polys': polys, 'brush': brush,
        'center': [0.0, 0.0, 0.0], 'diameter': 0.75, 'alpha': 0.5,
        'pinch_factor': float(getattr(b, 'crease_pinch_factor', 0.5)),
        'plane_offset': float(getattr(b, 'plane_offset', 0.1)),
        'hardness': float(b.hardness), 'mask': mask,
    })
    area = next(a for a in bpy.context.screen.areas if a.type == 'VIEW_3D')
    region = next(r for r in area.regions if r.type == 'WINDOW')
    stroke = [dict(name='stroke', mouse=(300., 300.), mouse_event=(region.width//2, region.height//2),
                   location=[0., 0., 0.], is_start=True, pressure=1., time=1., size=50., x_tilt=0., y_tilt=0.)]
    with bpy.context.temp_override(area=area, region=region):
        bpy.ops.view3d.view_axis(type='TOP')
        bpy.ops.view3d.view_selected()
        st = bpy.ops.sculpt.brush_stroke(stroke=stroke, override_location=False)
    assert 'FINISHED' in st
    bpy.ops.object.mode_set(mode='OBJECT')
    expected.append([list(v.co) for v in o.data.vertices])
print('RESULT:' + json.dumps([cases, expected]))
""")
    tmp = Path(tempfile.mkdtemp(prefix="w100_", dir=str(ROOT / "tests")))
    try:
        (tmp / "cases.json").write_text(json.dumps(cases), encoding="utf-8")
        raw = subprocess.check_output(
            ["cargo", "run", "-p", "aether_cli", "--example", "wave100", "--quiet", "--", str(tmp)],
            cwd=str(ROOT), env=ENV, text=True,
        ).strip().splitlines()[-1]
        got = json.loads(raw)
        checks = []
        for k, (c, ref, g) in enumerate(zip(cases, expected, got)):
            err = max(abs(a - b) for rp, gp in zip(ref, g["positions"]) for a, b in zip(rp, gp))
            changed = sum(1 for p0, rp in zip(c["positions"], ref) if max(abs(a - b) for a, b in zip(p0, rp)) > 1e-8)
            tag = c["brush"].lower().replace(" ", "_") + ("_masked" if any(c["mask"]) else "")
            checks.append({
                "name": tag,
                "passed": changed > 0 and err < 1e-6,
                "changed_vertices": changed,
                "max_position_error": err,
                "tolerance": 1e-6,
            })
        n_pass = sum(x["passed"] for x in checks)
        report = {
            "wave": 100,
            "blender_version": "5.2.2 LTS",
            "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
            "passed": n_pass,
            "failed": len(checks) - n_pass,
            "total": len(checks),
            "checks": checks,
        }
        (ROOT / "mapping/wave100_parity_report.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
        print(json.dumps({"passed": n_pass, "total": len(checks), "errors": {x["name"]: x["max_position_error"] for x in checks}}, indent=2))
        assert n_pass == len(checks), report
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    main()
