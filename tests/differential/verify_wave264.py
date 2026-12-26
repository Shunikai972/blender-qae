"""Wave 264 differential OBJ + MTL + vertex color + smooth group roundtrip against Blender 5.2.2 LTS.
Tests BOTH directions:
  Blender -> OBJ/MTL -> AETHER (verify geometry, slots, smooth, UV, colors, MTL Kd/d/Ns)
  AETHER  -> OBJ/MTL -> Blender (verify Blender re-imports AETHER's output cleanly!)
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

EXPORT_SCRIPT = r"""
import bpy, pathlib, json
assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"
D = pathlib.Path(__file__).parent
bpy.ops.wm.read_factory_settings(use_empty=True)

bpy.ops.mesh.primitive_cube_add(size=2.0, location=(0.5, -0.25, 1.0))
ob = bpy.context.active_object
ob.name = "MultiBox"
me = ob.data

# Two materials with distinct diffuse colors and alpha
m1 = bpy.data.materials.new("MatRed")
m1.use_nodes = True
bsdf1 = m1.node_tree.nodes.get("Principled BSDF")
bsdf1.inputs["Base Color"].default_value = (0.85, 0.15, 0.1, 1.0)
bsdf1.inputs["Roughness"].default_value = 0.35

m2 = bpy.data.materials.new("MatBlue")
m2.use_nodes = True
bsdf2 = m2.node_tree.nodes.get("Principled BSDF")
bsdf2.inputs["Base Color"].default_value = (0.1, 0.25, 0.9, 1.0)
bsdf2.inputs["Alpha"].default_value = 0.7

me.materials.append(m1)
me.materials.append(m2)
for i, p in enumerate(me.polygons):
    p.material_index = i % 2
    p.use_smooth = (i % 2 == 1)

# Vertex colors (POINT FLOAT_COLOR)
ca = me.color_attributes.new(name="Col", type="FLOAT_COLOR", domain="POINT")
for i in range(len(me.vertices)):
    ca.data[i].color = (i / 7.0, 0.25, 0.75, 1.0)

bpy.ops.wm.obj_export(
    filepath=str(D / "from_blender.obj"),
    export_materials=True,
    export_colors=True,
    export_uv=True,
    export_normals=True,
    forward_axis='Y',
    up_axis='Z',
)

# Capture exact world vertex coords and polygon attrs for comparison
verts = sorted([[float(c) for c in (ob.matrix_world @ v.co)] for v in me.vertices])
ref = {
    "vert_count": len(me.vertices),
    "face_count": len(me.polygons),
    "sorted_verts": verts,
    "face_materials": [int(p.material_index) for p in me.polygons],
    "face_smooth": [bool(p.use_smooth) for p in me.polygons],
    "has_uv": len(me.uv_layers) > 0,
    "sorted_colors": sorted([[i / 7.0, 0.25, 0.75] for i in range(len(me.vertices))]),
}
(D / "blender_ref.json").write_text(json.dumps(ref), encoding="utf-8")
"""

REIMPORT_SCRIPT = r"""
import bpy, pathlib, json
assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"
D = pathlib.Path(__file__).parent
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.wm.obj_import(
    filepath=str(D / "from_aether.obj"),
    forward_axis='Y',
    up_axis='Z',
)
objs = [o for o in bpy.data.objects if o.type == 'MESH']
assert len(objs) == 1, f"expected 1 mesh object, got {len(objs)}"
ob = objs[0]
me = ob.data
mats = {}
for m in me.materials:
    if m and m.use_nodes:
        b = m.node_tree.nodes.get("Principled BSDF")
        mats[m.name] = {
            "kd": [float(c) for c in b.inputs["Base Color"].default_value[:3]],
            "alpha": float(b.inputs["Alpha"].default_value),
        }
col_attr = me.color_attributes.get("Col") or (me.color_attributes[0] if len(me.color_attributes) > 0 else None)
cols = sorted([[float(d.color[0]), float(d.color[1]), float(d.color[2])] for d in col_attr.data]) if col_attr else []
out = {
    "vert_count": len(me.vertices),
    "face_count": len(me.polygons),
    "sorted_verts": sorted([[float(c) for c in v.co] for v in me.vertices]),
    "material_names": sorted(m.name for m in me.materials if m),
    "materials": mats,
    "has_uv": len(me.uv_layers) > 0,
    "has_vcol": col_attr is not None,
    "sorted_colors": cols,
    "face_material_counts": [sum(1 for p in me.polygons if p.material_index == 0), sum(1 for p in me.polygons if p.material_index == 1)],
    "smooth_count": sum(1 for p in me.polygons if p.use_smooth),
}
(D / "reimported.json").write_text(json.dumps(out), encoding="utf-8")
"""

def max_err(a, b):
    if isinstance(a, bool) or isinstance(b, bool):
        return 0.0 if a == b else math.inf
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return abs(float(a) - float(b))
    if isinstance(a, list) and isinstance(b, list) and len(a) == len(b):
        return max((max_err(x, y) for x, y in zip(a, b)), default=0.0)
    return 0.0 if a == b else math.inf

def main():
    with tempfile.TemporaryDirectory(dir=ROOT / "tests", prefix="w264_obj_") as td:
        d = Path(td)
        p1 = d / "export.py"
        p1.write_text(EXPORT_SCRIPT, encoding="utf-8")
        subprocess.run(
            [str(BLENDER), "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(p1)],
            env=dict(os.environ, TEMP=str(d), TMP=str(d)),
            cwd=ROOT,
            check=True,
        )
        ref = json.loads((d / "blender_ref.json").read_text(encoding="utf-8"))

        env = dict(os.environ, CARGO_NET_OFFLINE="true", TMP=str(ROOT / "tests"), TEMP=str(ROOT / "tests"))
        if (ROOT / "target/cargo-home/registry").exists():
            env["CARGO_HOME"] = str(ROOT / "target/cargo-home")
        proc = subprocess.run(
            [
                "cargo", "run", "--offline", "--quiet", "-p", "aether_io", "--example", "wave264_obj_mtl", "--",
                str(d / "from_blender.obj"),
                str(d / "from_blender.mtl"),
                str(d / "from_aether.obj"),
                str(d / "from_aether.mtl"),
            ],
            capture_output=True, text=True, encoding="utf-8", cwd=ROOT, env=env, check=True,
        )
        rust = json.loads(proc.stdout)

        p2 = d / "reimport.py"
        p2.write_text(REIMPORT_SCRIPT, encoding="utf-8")
        subprocess.run(
            [str(BLENDER), "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(p2)],
            env=dict(os.environ, TEMP=str(d), TMP=str(d)),
            cwd=ROOT,
            check=True,
        )
        reimp = json.loads((d / "reimported.json").read_text(encoding="utf-8"))

    cases = {}
    def check(name, a, b, tol):
        err = max_err(a, b)
        ok = math.isfinite(err) and err <= tol
        row = {"pass": ok, "max_abs_error": err if math.isfinite(err) else None, "tolerance": tol}
        if not ok:
            row["actual"] = a
            row["expected"] = b
        cases[name] = row

    # Blender -> AETHER
    check("import.vert_count", rust["vert_count"], ref["vert_count"], 0)
    check("import.face_count", rust["face_count"], ref["face_count"], 0)
    check("import.sorted_verts", rust["sorted_verts"], ref["sorted_verts"], 1e-5)
    check("import.has_uv", rust["has_uv"], ref["has_uv"], 0)
    check("import.material_slots", sorted(rust["material_slots"]), ["MatBlue", "MatRed"], 0)
    check("import.smooth_count", sum(rust["face_smooth"]), sum(ref["face_smooth"]), 0)
    # Blender `obj_export` writes vertex colors as 4-decimal (`%.4f`) sRGB floats
    # (linear quantization ~1.5e-4 around mid-tones due to d(sRGB^-1)/dsRGB <= 2.4).
    check("import.sorted_colors", rust["sorted_colors"], ref["sorted_colors"], 2e-4)
    rmap = {m["name"]: m for m in rust["materials"]}
    check("import.mtl_red_kd", rmap.get("MatRed", {}).get("kd"), [0.85, 0.15, 0.1], 1e-3)
    check("import.mtl_blue_alpha", rmap.get("MatBlue", {}).get("d"), 0.7, 1e-3)

    # AETHER -> Blender
    check("reimport.vert_count", reimp["vert_count"], ref["vert_count"], 0)
    check("reimport.face_count", reimp["face_count"], ref["face_count"], 0)
    check("reimport.sorted_verts", reimp["sorted_verts"], ref["sorted_verts"], 1e-5)
    check("reimport.has_uv", reimp["has_uv"], True, 0)
    check("reimport.has_vcol", reimp["has_vcol"], True, 0)
    check("reimport.material_names", reimp["material_names"], ["MatBlue", "MatRed"], 0)
    check("reimport.face_material_counts", reimp["face_material_counts"], [3, 3], 0)
    check("reimport.smooth_count", reimp["smooth_count"], 3, 0)
    check("reimport.sorted_colors", reimp["sorted_colors"], ref["sorted_colors"], 2e-4)
    check("roundtrip.rust_vs_blender_colors", rust["sorted_colors"], reimp["sorted_colors"], 1e-6)
    check("reimport.mtl_red_kd", reimp["materials"].get("MatRed", {}).get("kd"), [0.85, 0.15, 0.1], 1e-3)
    check("reimport.mtl_blue_alpha", reimp["materials"].get("MatBlue", {}).get("alpha"), 0.7, 1e-3)

    passed = sum(int(r["pass"]) for r in cases.values())
    failed = len(cases) - passed
    report = {
        "wave": 264,
        "blender": "5.2.2 LTS",
        "hash": EXPECTED_HASH,
        "passed": passed,
        "failed": failed,
        "cases": cases,
    }
    (ROOT / "mapping/wave264_parity_report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    fails = [k for k, r in cases.items() if not r["pass"]]
    print(f"wave264: {passed}/{len(cases)} PASS, {failed} FAIL {fails}")
    for k in fails[:8]:
        print(f"  FAIL {k}: err={cases[k]['max_abs_error']} actual={str(cases[k].get('actual'))[:120]} expected={str(cases[k].get('expected'))[:120]}")
    raise SystemExit(0 if failed == 0 else 1)

if __name__ == "__main__":
    main()
