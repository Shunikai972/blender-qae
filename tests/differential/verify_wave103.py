"""Wave 103 differential verification: Blender 5.2.2 LTS exports a multi-object PBR .glb
(Cube + UV Sphere with Principled BSDF materials, UVs, and world translation), and AETHER's
pure-Rust `import_glb_scene` reads exact vertex/face counts, UVs, PBR properties, and transforms.
"""
import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"

ENV = os.environ.copy()
ENV["CARGO_HOME"] = str(ROOT / "target/cargo-home")
ENV["TMP"] = ENV["TEMP"] = str(ROOT / "tests")
ENV["PYTHONDONTWRITEBYTECODE"] = "1"
ENV["PYTHONUTF8"] = "1"

EXPORT = r"""
import bpy, sys
out_glb = sys.argv[sys.argv.index('--') + 1]
bpy.ops.wm.read_factory_settings(use_empty=True)

def make_mat(name, color, met, rgh):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    bsdf = m.node_tree.nodes['Principled BSDF']
    bsdf.inputs['Base Color'].default_value = color
    bsdf.inputs['Metallic'].default_value = met
    bsdf.inputs['Roughness'].default_value = rgh
    return m

bpy.ops.mesh.primitive_cube_add(size=2.0, location=(3.0, 0.0, 0.0))
c = bpy.context.active_object
c.name = 'Crate'
c.data.materials.append(make_mat('Copper', (0.8, 0.4, 0.2, 1.0), 0.9, 0.2))

bpy.ops.mesh.primitive_uv_sphere_add(segments=12, ring_count=8, radius=1.0, location=(0.0, 2.0, 1.0))
s = bpy.context.active_object
s.name = 'Orb'
s.data.materials.append(make_mat('GlassMat', (0.2, 0.6, 0.9, 1.0), 0.0, 0.1))

bpy.ops.export_scene.gltf(filepath=out_glb, export_format='GLB', export_texcoords=True, export_normals=True, export_materials='EXPORT', export_yup=False)
"""


def main():
    tmp = Path(tempfile.mkdtemp(prefix="w103_", dir=str(ROOT / "tests")))
    exp_py = tmp / "exp.py"
    glb_p = tmp / "scene.glb"
    try:
        exp_py.write_text(EXPORT, encoding="utf-8")
        subprocess.run([BLENDER, "--background", "--factory-startup", "--python", str(exp_py), "--", str(glb_p)], check=True, capture_output=True, text=True)
        raw = subprocess.check_output(
            ["cargo", "run", "-p", "aether_io", "--example", "wave103_glb", "--quiet", "--", str(glb_p)],
            cwd=str(ROOT), env=ENV, text=True,
        ).strip().splitlines()[-1]
        got = json.loads(raw)
        omap = {o["name"]: o for o in got["objects"]}
        mmap = {m["name"]: m for m in got["materials"]}
        ok_objs = "Crate" in omap and "Orb" in omap
        ok_crate = ok_objs and omap["Crate"]["faces"] == 12 and omap["Crate"]["uv_corners"] == 36 and abs(omap["Crate"]["tx"][0] - 3.0) < 1e-4
        ok_orb = ok_objs and omap["Orb"]["faces"] == 168 and omap["Orb"]["uv_corners"] == 504 and abs(omap["Orb"]["tx"][1] - 2.0) < 1e-4 and abs(omap["Orb"]["tx"][2] - 1.0) < 1e-4
        ok_mats = (
            "Copper" in mmap and abs(mmap["Copper"]["metallic"] - 0.9) < 1e-4 and abs(mmap["Copper"]["roughness"] - 0.2) < 1e-4
            and "GlassMat" in mmap and abs(mmap["GlassMat"]["metallic"] - 0.0) < 1e-4 and abs(mmap["GlassMat"]["roughness"] - 0.1) < 1e-4
        )
        checks = [
            {"name": "glb_crate_mesh_uv_transform", "passed": ok_crate, "observed": omap.get("Crate")},
            {"name": "glb_orb_mesh_uv_transform", "passed": ok_orb, "observed": omap.get("Orb")},
            {"name": "glb_pbr_materials", "passed": ok_mats, "observed": mmap},
        ]
        n_pass = sum(c["passed"] for c in checks)
        report = {
            "wave": 103,
            "blender_version": "5.2.2 LTS",
            "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
            "passed": n_pass,
            "failed": len(checks) - n_pass,
            "total": len(checks),
            "checks": checks,
        }
        (ROOT / "mapping/wave103_parity_report.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
        print(json.dumps({"passed": n_pass, "total": len(checks)}, indent=2))
        assert n_pass == len(checks), report
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    main()
