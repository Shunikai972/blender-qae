"""Wave 154 differential verification:
1) Live Blender 5.2.2 LTS wm.alembic_export of a 5-frame shape-key-animated mesh -> pure-Rust import_alembic_ogawa_sequences
2) Live Blender 5.2.2 LTS wm.alembic_export of a 3D POLY curve -> pure-Rust curves extraction
(Plus Vulkan multi-probe IrradianceVolume test checked via cargo test -p aether_render --all-features.)
"""
import json
import os
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"


def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w154_", dir=tmp_dir) as td:
        abc_mesh = os.path.join(td, "anim_mesh.abc")
        abc_curve = os.path.join(td, "poly_curve.abc")
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(rf"""
import bpy
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.context.scene.frame_start = 1
bpy.context.scene.frame_end = 5
bpy.ops.mesh.primitive_cube_add(size=2.0)
obj = bpy.context.active_object
obj.shape_key_add(name="Basis")
sk = obj.shape_key_add(name="StretchX")
for v in sk.data:
    if v.co.x > 0:
        v.co.x += 2.0
sk.value = 0.0
sk.keyframe_insert("value", frame=1)
sk.value = 1.0
sk.keyframe_insert("value", frame=5)
bpy.ops.wm.alembic_export(filepath=r"{abc_mesh}", start=1, end=5, selected=True)

bpy.ops.wm.read_factory_settings(use_empty=True)
cd = bpy.data.curves.new("MyCurve", type='CURVE')
cd.dimensions = '3D'
sp = cd.splines.new('POLY')
sp.points.add(2)
pts = [(0.0, 0.0, 0.0, 1.0), (1.0, 2.0, 3.0, 1.0), (4.0, 5.0, 6.0, 1.0)]
for i, co in enumerate(pts):
    sp.points[i].co = co
co = bpy.data.objects.new("MyCurveObj", cd)
bpy.context.collection.objects.link(co)
co.select_set(True)
bpy.context.view_layer.objects.active = co
bpy.ops.wm.alembic_export(filepath=r"{abc_curve}", start=1, end=1, selected=True)
""")
        subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                       check=True, capture_output=True, text=True)

        r_mesh = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_io", "--example", "wave154_abc_seq", "--quiet", "--", abc_mesh],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())
        # Frame 1 max_x = 1.0, Frame 5 max_x = 3.0, 5 frames monotonically increasing
        xs = r_mesh["mesh_max_xs"]
        mesh_ok = (r_mesh["mesh_frames"] == 5
                   and abs(xs[0] - 1.0) < 1e-5
                   and abs(xs[-1] - 3.0) < 1e-5
                   and xs[0] < xs[2] < xs[-1])

        r_cur = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_io", "--example", "wave154_abc_seq", "--quiet", "--", abc_curve],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())
        expected_pts = [[0.0, 0.0, 0.0], [1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]
        cpts = r_cur["curve_pts"]
        max_cerr = 999.0
        if len(cpts) == 3:
            max_cerr = max(abs(cpts[i][k] - expected_pts[i][k]) for i in range(3) for k in range(3))
        curve_ok = r_cur["curve_seqs"] == 1 and r_cur["curve_nverts"] == [3] and max_cerr < 1e-5

        checks = [
            {"name": "alembic_ogawa_polymesh_5frame_shapekey_sequence", "passed": mesh_ok, "observed": r_mesh},
            {"name": "alembic_ogawa_3d_poly_curve_decode", "passed": curve_ok, "max_err": max_cerr, "observed": r_cur},
        ]
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {
            "wave": 154,
            "blender": "5.2.2 LTS d13f752e3b9c",
            "passed": passed,
            "failed": failed,
            "checks": checks,
        }
        out_p = os.path.join(ROOT, "mapping", "wave154_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
