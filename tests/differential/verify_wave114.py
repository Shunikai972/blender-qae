"""Wave 114 differential I/O verification against Blender 5.2.2 LTS:
1. Binary FBX `Material` import (`DiffuseColor`, `Shininess`) exported by Blender `export_scene.fbx`.
2. Verify `import_fbx_scene` matches material name & linear/sRGB RGB components to `< 1e-3`.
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
    tmp = Path(tempfile.mkdtemp(prefix="w114_", dir=str(ROOT / "tests")))
    try:
        fbx_path = (tmp / "mat.fbx").as_posix()
        meta = live(f"""
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=1.0)
o = bpy.context.object
mat = bpy.data.materials.new('CrimsonMetal')
mat.use_nodes = True
bsdf = mat.node_tree.nodes['Principled BSDF']
bsdf.inputs['Base Color'].default_value = (0.85, 0.25, 0.15, 1.0)
bsdf.inputs['Roughness'].default_value = 0.35
o.data.materials.append(mat)
bpy.ops.export_scene.fbx(filepath='{fbx_path}', use_selection=False)
print('RESULT:' + json.dumps({{'name': mat.name, 'base': [0.85, 0.25, 0.15]}}))
""")
        raw = subprocess.check_output(
            ["cargo", "run", "-p", "aether_io", "--example", "wave114_io", "--quiet", "--", str(tmp)],
            cwd=str(ROOT), env=ENV, text=True,
        ).strip().splitlines()[-1]
        got = json.loads(raw)
        mats = got["materials"]
        m = next((x for x in mats if x["name"] == meta["name"]), None)
        err = max(abs(a - b) for a, b in zip(m["diffuse"], meta["base"])) if m else 999.0
        checks = [{
            "name": "fbx_binary_material_diffuse_color",
            "passed": m is not None and err < 1e-3 and got["meshes"] == 1,
            "expected": meta["base"],
            "observed": m["diffuse"] if m else None,
            "shininess": m["shininess"] if m else None,
            "max_rgb_error": err,
        }]
        n_pass = sum(x["passed"] for x in checks)
        report = {
            "wave": 114,
            "blender_version": "5.2.2 LTS",
            "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
            "passed": n_pass,
            "failed": len(checks) - n_pass,
            "total": len(checks),
            "checks": checks,
        }
        (ROOT / "mapping/wave114_parity_report.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
        print(json.dumps(report, indent=2))
        assert n_pass == len(checks), report
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    main()
