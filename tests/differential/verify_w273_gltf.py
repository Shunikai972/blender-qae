"""W273 differential parity verifier for `gltf.extensions` against Blender 5.2.2 LTS:
KHR_materials_emissive_strength, KHR_materials_clearcoat, KHR_materials_transmission,
KHR_materials_ior, KHR_texture_transform, KHR_lights_punctual (bidirectional + required guard).
"""
import json
import math
import os
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
EXPECTED_HASH = "d13f752e3b9c"
TARGET_DIR = ROOT / "target/sub_io_rig"

EXPORT_SCRIPT = r"""
import bpy, json, math, pathlib
assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"
D = pathlib.Path(__file__).parent
bpy.ops.wm.read_factory_settings(use_empty=True)

bpy.ops.mesh.primitive_cube_add(size=1.0)
ob = bpy.context.active_object
ob.name = "ExtBox"
me = ob.data
mat = bpy.data.materials.new("FancyMat")
mat.use_nodes = True
nt = mat.node_tree
bsdf = nt.nodes["Principled BSDF"]
bsdf.inputs["Base Color"].default_value = (0.8, 0.2, 0.1, 1.0)
bsdf.inputs["Metallic"].default_value = 0.25
bsdf.inputs["Roughness"].default_value = 0.35
bsdf.inputs["Emission Color"].default_value = (1.0, 0.5, 0.25, 1.0)
bsdf.inputs["Emission Strength"].default_value = 4.5
bsdf.inputs["Coat Weight"].default_value = 0.75
bsdf.inputs["Coat Roughness"].default_value = 0.15
bsdf.inputs["Transmission Weight"].default_value = 0.6
bsdf.inputs["IOR"].default_value = 1.65

# Connect a 2x2 image through a Mapping node -> KHR_texture_transform
img = bpy.data.images.new("Tex", 2, 2)
img.pixels = [1,0,0,1, 0,1,0,1, 0,0,1,1, 1,1,0,1]
img.filepath_raw = str(D / "tex.png"); img.file_format = "PNG"; img.save()
tex = nt.nodes.new("ShaderNodeTexImage"); tex.image = img
mp = nt.nodes.new("ShaderNodeMapping")
mp.inputs["Location"].default_value = (0.25, 0.5, 0.0)
mp.inputs["Scale"].default_value = (2.0, 3.0, 1.0)
uvn = nt.nodes.new("ShaderNodeTexCoord")
nt.links.new(uvn.outputs["UV"], mp.inputs["Vector"])
nt.links.new(mp.outputs["Vector"], tex.inputs["Vector"])
nt.links.new(tex.outputs["Color"], bsdf.inputs["Base Color"])
me.materials.append(mat)

# Punctual light (POINT)
ld = bpy.data.lights.new("PtLight", type="POINT")
ld.color = (1.0, 0.75, 0.5)
ld.energy = 100.0
lo = bpy.data.objects.new("PtLight", ld)
lo.location = (2.0, 3.0, 4.0)
bpy.context.scene.collection.objects.link(lo)

bpy.ops.export_scene.gltf(
    filepath=str(D / "bl_ext.glb"),
    export_format="GLB",
    export_lights=True,
    export_materials="EXPORT",
)
# Reference values in glTF convention
ref = {
    "emissive_strength": 4.5,
    "clearcoat_factor": 0.75,
    "clearcoat_roughness_factor": 0.15,
    "transmission_factor": 0.6,
    "ior": 1.65,
    "light_color": [1.0, 0.75, 0.5],
    "light_kind": "point",
    "light_count": 1,
}
(D / "ref.json").write_text(json.dumps(ref), encoding="utf-8")
"""

REIMPORT_SCRIPT = r"""
import bpy, json, pathlib
assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"
D = pathlib.Path(__file__).parent
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=str(D / "ae_ext.glb"))
lights = [o for o in bpy.data.objects if o.type == "LIGHT"]
mats = [m for m in bpy.data.materials if m.name.startswith("ExtMat")]
assert len(mats) == 1
b = mats[0].node_tree.nodes["Principled BSDF"]
out = {
    "light_count": len(lights),
    "light_types": sorted(o.data.type for o in lights),
    "emissive_strength": float(b.inputs["Emission Strength"].default_value),
    "clearcoat": float(b.inputs["Coat Weight"].default_value),
    "clearcoat_roughness": float(b.inputs["Coat Roughness"].default_value),
    "transmission": float(b.inputs["Transmission Weight"].default_value),
    "ior": float(b.inputs["IOR"].default_value),
    "has_mapping": any(n.type == "MAPPING" for n in mats[0].node_tree.nodes),
}
(D / "reimp.json").write_text(json.dumps(out), encoding="utf-8")
"""


def main():
    env = dict(os.environ, CARGO_NET_OFFLINE="true", TMP=str(ROOT / "tests"), TEMP=str(ROOT / "tests"))
    if (ROOT / "target/cargo-home/registry").exists():
        env["CARGO_HOME"] = str(ROOT / "target/cargo-home")
    with tempfile.TemporaryDirectory(dir=ROOT / "tests", prefix="w273_gltf_") as td:
        d = Path(td)
        p1 = d / "exp.py"
        p1.write_text(EXPORT_SCRIPT, encoding="utf-8")
        subprocess.run(
            [str(BLENDER), "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(p1)],
            env=dict(os.environ, TEMP=str(d), TMP=str(d)), cwd=ROOT, check=True,
        )
        ref = json.loads((d / "ref.json").read_text(encoding="utf-8"))
        proc = subprocess.run(
            ["cargo", "run", "--offline", "--quiet", "--target-dir", str(TARGET_DIR),
             "-p", "aether_io", "--example", "w273_gltf", "--", str(d / "bl_ext.glb"), str(d / "ae_ext.glb")],
            capture_output=True, text=True, encoding="utf-8", cwd=ROOT, env=env, check=True,
        )
        rust = json.loads(proc.stdout)
        p2 = d / "imp.py"
        p2.write_text(REIMPORT_SCRIPT, encoding="utf-8")
        subprocess.run(
            [str(BLENDER), "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(p2)],
            env=dict(os.environ, TEMP=str(d), TMP=str(d)), cwd=ROOT, check=True,
        )
        reimp = json.loads((d / "reimp.json").read_text(encoding="utf-8"))

    m = rust["materials"][0]
    cases = {}
    def chk(nm, a, b, tol=1e-5):
        err = abs(a - b) if isinstance(a, (int, float)) and isinstance(b, (int, float)) else (0.0 if a == b else math.inf)
        cases[nm] = {"pass": math.isfinite(err) and err <= tol, "actual": a, "expected": b, "error": err if math.isfinite(err) else None}

    chk("import.emissive_strength", m["emissive_strength"], ref["emissive_strength"])
    chk("import.clearcoat_factor", m["clearcoat_factor"], ref["clearcoat_factor"])
    chk("import.clearcoat_roughness", m["clearcoat_roughness_factor"], ref["clearcoat_roughness_factor"])
    chk("import.transmission_factor", m["transmission_factor"], ref["transmission_factor"])
    chk("import.ior", m["ior"], ref["ior"])
    cases["import.has_tex_transform"] = {"pass": m["tex_transform"] is not None, "got": m["tex_transform"]}
    cases["import.lights_count"] = {"pass": len(rust["lights"]) == 1, "got": len(rust["lights"])}
    if rust["lights"]:
        l = rust["lights"][0]
        chk("import.light_kind", l["kind"], "point", 0)
        chk("import.light_color_r", l["color"][0], 1.0)
        chk("import.light_color_g", l["color"][1], 0.75)
        chk("import.light_color_b", l["color"][2], 0.5)
    chk("reimport.lights_count", reimp["light_count"], 2, 0)
    chk("reimport.light_types", reimp["light_types"], ["POINT", "SPOT"], 0)
    chk("reimport.emissive_strength", reimp["emissive_strength"], 4.5)
    chk("reimport.clearcoat", reimp["clearcoat"], 0.75)
    chk("reimport.clearcoat_roughness", reimp["clearcoat_roughness"], 0.15)
    chk("reimport.transmission", reimp["transmission"], 0.6)
    chk("reimport.ior", reimp["ior"], 1.65)
    cases["reimport.has_mapping"] = {"pass": bool(reimp["has_mapping"])}
    cases["self.ae_roundtrip_ext"] = {"pass": rust["ae_back_lights"] == 2 and rust["ae_back_has_tt"]}
    cases["guard.unknown_required_rejected"] = {"pass": bool(rust["rejects_unknown_required"])}

    passed = sum(int(v["pass"]) for v in cases.values())
    failed = len(cases) - passed
    report = {
        "tranche": "W273",
        "feature": "gltf.extensions",
        "blender": "5.2.2 LTS",
        "hash": EXPECTED_HASH,
        "passed": passed,
        "failed": failed,
        "cases": cases,
    }
    (ROOT / "mapping/w273_gltf_parity_report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    fails = [k for k, v in cases.items() if not v["pass"]]
    print(f"w273_gltf: {passed}/{len(cases)} PASS, {failed} FAIL {fails}")
    for k in fails:
        print(f"  FAIL {k}: {cases[k]}")
    raise SystemExit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
