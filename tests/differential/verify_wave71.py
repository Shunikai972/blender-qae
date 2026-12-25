"""Wave 71 differential verification against live Blender 5.2.2 LTS:
1) Pure-Rust OpenVDB multi-leaf (2x2x2 = 8 sparse 8^3 leaves) write -> Blender object.volume_import + VOLUME_TO_MESH.
2) Pure-Rust Autodesk FBX 7.4 binary animated keyframes -> Blender import_scene.fbx (frames 1, 13, 25 @ 24fps).
3) Blender multi-object Alembic Ogawa (.abc) export with normals & UVs -> pure-Rust import_alembic_ogawa_meshes.
4) Pure-Rust OpenEXR ZIP RGB f32 & MultiLayer AOV header recognition in Blender 5.2.2 LTS.
Writes `mapping/wave71_parity_report.json`.
"""
import json, os, subprocess, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"


def main():
    cargo_exe = os.path.join(os.path.expanduser("~"), ".cargo", "bin", "cargo.exe")
    if not os.path.exists(cargo_exe):
        cargo_exe = "cargo"
    env = os.environ.copy()
    env["PATH"] = os.path.dirname(cargo_exe) + os.pathsep + env.get("PATH", "")

    subprocess.run([cargo_exe, "run", "-p", "aether_cli", "--quiet", "--", "write-vdb-multi-test"], cwd=ROOT, env=env, check=True)
    subprocess.run([cargo_exe, "run", "-p", "aether_cli", "--quiet", "--", "write-fbx-anim-test"], cwd=ROOT, env=env, check=True)
    abc_raw = subprocess.check_output(
        [cargo_exe, "run", "-p", "aether_cli", "--quiet", "--", "check-multi-abc", str(ROOT / "tests" / "ref_multi_uv_522.abc")],
        cwd=ROOT, env=env, text=True,
    ).strip()
    abc_meshes = json.loads(abc_raw)

    vdb_p = ROOT / "tests" / "aether_multi_sphere.vdb"
    fbx_p = ROOT / "tests" / "aether_anim.fbx"
    exr_p = ROOT / "tests" / "aether_zip.exr"
    ml_p = ROOT / "tests" / "aether_multilayer_zip.exr"

    probe = ROOT / "tests" / "_verify_w71_tmp.py"
    probe.write_text(f"""
import bpy, json

# 1) Multi-leaf OpenVDB import + VOLUME_TO_MESH
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.object.volume_import(filepath=r"{vdb_p}")
vol_obj = bpy.context.selected_objects[0]
vol_grids = [(g.name, g.data_type) for g in vol_obj.data.grids]
md = bpy.data.meshes.new("V2M")
mo = bpy.data.objects.new("V2MObj", md)
bpy.context.scene.collection.objects.link(mo)
mod = mo.modifiers.new("V2M", "VOLUME_TO_MESH")
mod.object = vol_obj
mod.grid_name = "density"
mod.threshold = 0.05
deps = bpy.context.evaluated_depsgraph_get()
ev = mo.evaluated_get(deps)
me = ev.to_mesh()
nv, nf = len(me.vertices), len(me.polygons)
center = [round(sum(v.co[k] for v in me.vertices)/nv, 6) for k in range(3)] if nv else None
ev.to_mesh_clear()

# 2) Animated FBX 7.4 binary import
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.fbx(filepath=r"{fbx_p}")
fobj = [o for o in bpy.context.scene.objects if o.type == "MESH"][0]
locs = {{}}
for fr in [1, 13, 25]:
    bpy.context.scene.frame_set(fr)
    evf = fobj.evaluated_get(bpy.context.evaluated_depsgraph_get())
    locs[str(fr)] = [round(evf.location.x, 5), round(evf.location.y, 5), round(evf.location.z, 5)]
has_action = bool(fobj.animation_data and fobj.animation_data.action)
fps = bpy.context.scene.render.fps

# 3) EXR ZIP RGB & MultiLayer type recognition
img1 = bpy.data.images.load(r"{exr_p}")
exr1 = {{"size": list(img1.size), "channels": img1.channels, "is_float": img1.is_float, "format": img1.file_format}}
bpy.data.images.remove(img1)
img2 = bpy.data.images.load(r"{ml_p}")
ml_sz = list(img2.size)
exr2 = {{"type": img2.type, "size": ml_sz}}
bpy.data.images.remove(img2)

print("W71_JSON:" + json.dumps({{
    "vdb_grids": vol_grids, "vdb_verts": nv, "vdb_faces": nf, "vdb_center": center,
    "fbx_has_action": has_action, "fbx_fps": fps, "fbx_locs": locs,
    "exr_zip": exr1, "exr_multilayer": exr2,
}}))
""", encoding="utf-8")
    try:
        out = subprocess.check_output(
            [BLENDER, "--background", "--factory-startup", "--python", str(probe)],
            text=True, stderr=subprocess.STDOUT,
        )
    finally:
        if probe.exists():
            probe.unlink()
    res = json.loads([l for l in out.splitlines() if l.startswith("W71_JSON:")][0].split("W71_JSON:", 1)[1])

    abc_by_name = {m["name"]: m for m in abc_meshes}
    cube_ok = (
        "Cube" in abc_by_name
        and abc_by_name["Cube"]["verts"] == 8
        and abc_by_name["Cube"]["faces"] == 6
        and abc_by_name["Cube"]["normals"] == 8
        and abc_by_name["Cube"]["uv_layers"] == 1
    )
    sph_ok = (
        "Sphere" in abc_by_name
        and abc_by_name["Sphere"]["verts"] == 42
        and abc_by_name["Sphere"]["faces"] == 48
        and abc_by_name["Sphere"]["normals"] == 42
        and abc_by_name["Sphere"]["uv_layers"] == 1
    )

    expected_locs = {"1": [0.0, 0.0, 0.0], "13": [2.0, 0.0, 0.0], "25": [2.0, 3.0, 1.0]}
    fbx_ok = (
        res["fbx_has_action"]
        and res["fbx_fps"] == 24
        and all(
            all(abs(res["fbx_locs"][fr][k] - expected_locs[fr][k]) < 1e-4 for k in range(3))
            for fr in expected_locs
        )
    )

    checks = [
        {
            "name": "openvdb_multi_leaf_16x16x16_blender",
            "passed": res["vdb_verts"] == 530 and res["vdb_faces"] == 528 and res["vdb_center"] == [1.875, 1.875, 1.875],
            "bytes": vdb_p.stat().st_size,
            "verts": res["vdb_verts"],
            "faces": res["vdb_faces"],
            "center": res["vdb_center"],
        },
        {
            "name": "fbx_binary_animated_keyframes_blender",
            "passed": fbx_ok,
            "bytes": fbx_p.stat().st_size,
            "fps": res["fbx_fps"],
            "locs": res["fbx_locs"],
        },
        {
            "name": "alembic_ogawa_multi_mesh_uv_normals",
            "passed": len(abc_meshes) == 2 and cube_ok and sph_ok,
            "meshes": abc_meshes,
        },
        {
            "name": "exr_zip_and_multilayer_type_blender",
            "passed": (
                res["exr_zip"]["size"] == [32, 32]
                and res["exr_zip"]["is_float"]
                and res["exr_zip"]["format"] == "OPEN_EXR"
                and res["exr_multilayer"]["type"] == "MULTILAYER"
            ),
            "exr_zip": res["exr_zip"],
            "exr_multilayer": res["exr_multilayer"],
        },
    ]
    report = {
        "wave": 71,
        "passed": sum(1 for c in checks if c["passed"]),
        "failed": sum(1 for c in checks if not c["passed"]),
        "checks": checks,
    }
    rep_path = ROOT / "mapping" / "wave71_parity_report.json"
    rep_path.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(f"WAVE71 PARITY: {report['passed']}/{len(checks)} PASS -> {rep_path}")
    for c in checks:
        print(f"  [{'PASS' if c['passed'] else 'FAIL'}] {c['name']}")
    sys.exit(0 if report["failed"] == 0 else 1)


if __name__ == "__main__":
    main()
