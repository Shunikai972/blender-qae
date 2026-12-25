"""Wave 115 differential glTF 2.0 `.glb` import test against Blender 5.2.2 LTS:
embedded PNG `baseColorTexture` image + `ShapeKeys` morph target (`StretchZ`, exact delta!).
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
    tmp = Path(tempfile.mkdtemp(prefix="w115_", dir=str(ROOT / "tests")))
    try:
        glb_path = (tmp / "morph_tex.glb").as_posix()
        meta = live(f"""
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=1.0)
o = bpy.context.object
o.name = 'MorphTextured'
# Add ShapeKey StretchZ shifting top verts by +0.75 m in Z
o.shape_key_add(name='Basis', from_mix=False)
sk = o.shape_key_add(name='StretchZ', from_mix=False)
sk.value = 0.4
for i, v in enumerate(o.data.vertices):
    if v.co.z > 0:
        sk.data[i].co.z += 0.75

# Create 4x4 packed RGBA image and wire into Principled BSDF Base Color
img = bpy.data.images.new('CheckerTex', width=4, height=4, alpha=True)
img.pixels[:] = [1.0, 0.2, 0.1, 1.0] * 16
img.pack()
mat = bpy.data.materials.new('TexMat')
mat.use_nodes = True
nt = mat.node_tree
bsdf = nt.nodes['Principled BSDF']
tex = nt.nodes.new('ShaderNodeTexImage')
tex.image = img
nt.links.new(tex.outputs['Color'], bsdf.inputs['Base Color'])
o.data.materials.append(mat)

bpy.ops.export_scene.gltf(
    filepath='{glb_path}', export_format='GLB', export_morph=True, export_yup=True,
    export_image_format='AUTO', export_texcoords=True, export_materials='EXPORT'
)
print('RESULT:' + json.dumps({{'expected_delta': 0.75, 'expected_val': 0.4}}))
""")
        raw = subprocess.check_output(
            ["cargo", "run", "-p", "aether_io", "--example", "wave115_glb", "--quiet", "--", str(tmp / "morph_tex.glb")],
            cwd=str(ROOT), env=ENV, text=True,
        ).strip().splitlines()[-1]
        got = json.loads(raw)
        img_ok = len(got["images"]) == 1 and got["images"][0]["is_png"] and got["materials"][0]["base_color_image_index"] == 0
        sks = got["objects"][0]["shape_keys"]
        st = next((k for k in sks if k["name"] == "StretchZ"), None)
        sk_ok = st is not None and abs(st["max_delta"] - meta["expected_delta"]) < 1e-5 and abs(st["value"] - meta["expected_val"]) < 1e-5
        checks = [
            {"name": "glb_embedded_png_texture_import", "passed": img_ok, "images": got["images"], "materials": got["materials"]},
            {"name": "glb_morph_target_shapekey_import", "passed": sk_ok, "shape_keys": sks},
        ]
        n_pass = sum(x["passed"] for x in checks)
        report = {
            "wave": 115,
            "blender_version": "5.2.2 LTS",
            "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
            "passed": n_pass,
            "failed": len(checks) - n_pass,
            "total": len(checks),
            "checks": checks,
        }
        (ROOT / "mapping/wave115_parity_report.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
        print(json.dumps(report, indent=2))
        assert n_pass == len(checks), report
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    main()
