"""W273 differential parity verifier for `io.other` against Blender 5.2.2 LTS:
PC2, MDD, STL (binary & ASCII), PLY (binary LE & ASCII) roundtrips + hardening guards.
"""
import json
import math
import os
import struct
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
EXPECTED_HASH = "d13f752e3b9c"
TARGET_DIR = ROOT / "target/sub_io_rig"

EXPORT_SCRIPT = r"""
import bpy, json, pathlib, struct
assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"
D = pathlib.Path(__file__).parent
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=2.0, location=(0.25, -0.5, 0.75))
ob = bpy.context.active_object
bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
me = ob.data
bpy.ops.wm.stl_export(filepath=str(D / "bl_bin.stl"), ascii_format=False)
bpy.ops.wm.stl_export(filepath=str(D / "bl_asc.stl"), ascii_format=True)
bpy.ops.wm.ply_export(filepath=str(D / "bl_bin.ply"), ascii_format=False, export_normals=True, export_uv=True)
bpy.ops.wm.ply_export(filepath=str(D / "bl_asc.ply"), ascii_format=True, export_normals=True, export_uv=True)
# Also export a weld-preserved 8-vert PLY so MeshCache (PC2/MDD) vertex count matches `len(me.vertices)`.
bpy.ops.wm.ply_export(filepath=str(D / "bl_pos_only.ply"), ascii_format=False, export_normals=False, export_uv=False)

# Capture exact unique seam-split verts from Blender's exported ASCII PLY (cube UV net = 14 verts)
ply_lines = (D / "bl_asc.ply").read_text(encoding="utf-8").splitlines()
hdr_end = ply_lines.index("end_header")
nv_ply = next(int(l.split()[2]) for l in ply_lines[:hdr_end] if l.startswith("element vertex "))
corner_verts = sorted([[float(x) for x in l.split()[:3]] for l in ply_lines[hdr_end + 1:hdr_end + 1 + nv_ply]])

base = [[float(v.co.x), float(v.co.y), float(v.co.z)] for v in me.vertices]
frames = [
    base,
    [[x + 0.25, y - 0.125, z + 0.5] for x, y, z in base],
    [[x + 0.75, y + 0.25, z + 1.0] for x, y, z in base],
]
nv = len(base)
nf = len(frames)
# Write independent reference PC2 (LE) and MDD (BE) matching Blender MOD_meshcache_{pc2,mdd}.cc
pc2 = bytearray(b"POINTCACHE2\x00")
pc2 += struct.pack("<iiffi", 1, nv, 0.0, 1.0, nf)
for fr in frames:
    for v in fr:
        pc2 += struct.pack("<fff", *v)
(D / "bl_cache.pc2").write_bytes(bytes(pc2))

times = [0.0, 1.0 / 24.0, 2.0 / 24.0]
mdd = bytearray(struct.pack(">ii", nf, nv))
for t in times:
    mdd += struct.pack(">f", t)
for fr in frames:
    for v in fr:
        mdd += struct.pack(">fff", *v)
(D / "bl_cache.mdd").write_bytes(bytes(mdd))

# Evaluate our base reference via Blender MeshCache modifier on both bl_cache files
def eval_cache(kind, path):
    c_ob = ob.copy()
    c_ob.data = ob.data.copy()
    bpy.context.scene.collection.objects.link(c_ob)
    mod = c_ob.modifiers.new("Cache", "MESH_CACHE")
    mod.cache_format = kind
    mod.filepath = str(path)
    mod.time_mode = "FRAME"
    mod.forward_axis = "POS_Y"
    mod.up_axis = "POS_Z"
    res = []
    for fidx in range(nf):
        mod.eval_frame = float(fidx)
        dg = bpy.context.evaluated_depsgraph_get()
        dg.update()
        ev = c_ob.evaluated_get(dg)
        em = ev.to_mesh()
        res.append([[float(v.co.x), float(v.co.y), float(v.co.z)] for v in em.vertices])
        ev.to_mesh_clear()
    bpy.data.objects.remove(c_ob, do_unlink=True)
    return res

ref = {
    "vert_count": nv,
    "face_count": len(me.polygons),
    "sorted_verts": sorted(base),
    "sorted_corner_verts": corner_verts,
    "frames": frames,
    "times": times,
    "bl_pc2_eval": eval_cache("PC2", D / "bl_cache.pc2"),
    "bl_mdd_eval": eval_cache("MDD", D / "bl_cache.mdd"),
}
(D / "ref.json").write_text(json.dumps(ref), encoding="utf-8")
"""

REIMPORT_SCRIPT = r"""
import bpy, json, pathlib
assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"
D = pathlib.Path(__file__).parent

def check_import(op, fname):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    op(filepath=str(D / fname))
    obs = [o for o in bpy.data.objects if o.type == "MESH"]
    assert len(obs) == 1
    me = obs[0].data
    vs = sorted([[float(v.co.x), float(v.co.y), float(v.co.z)] for v in me.vertices])
    return {"vert_count": len(me.vertices), "face_count": len(me.polygons), "sorted_verts": vs}

def check_cache(kind, ply_name, cache_name):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.wm.ply_import(filepath=str(D / ply_name))
    ob = [o for o in bpy.data.objects if o.type == "MESH"][0]
    mod = ob.modifiers.new("Cache", "MESH_CACHE")
    mod.cache_format = kind
    mod.filepath = str(D / cache_name)
    mod.time_mode = "FRAME"
    mod.forward_axis = "POS_Y"
    mod.up_axis = "POS_Z"
    res = []
    for fidx in range(3):
        mod.eval_frame = float(fidx)
        dg = bpy.context.evaluated_depsgraph_get()
        dg.update()
        ev = ob.evaluated_get(dg)
        em = ev.to_mesh()
        res.append([[float(v.co.x), float(v.co.y), float(v.co.z)] for v in em.vertices])
        ev.to_mesh_clear()
    return res

out = {
    "ae_bin_stl": check_import(bpy.ops.wm.stl_import, "ae_bin.stl"),
    "ae_asc_stl": check_import(bpy.ops.wm.stl_import, "ae_asc.stl"),
    "ae_bin_ply": check_import(bpy.ops.wm.ply_import, "ae_bin.ply"),
    "ae_asc_ply": check_import(bpy.ops.wm.ply_import, "ae_asc.ply"),
    "ae_pc2_eval": check_cache("PC2", "bl_pos_only.ply", "ae_cache.pc2"),
    "ae_mdd_eval": check_cache("MDD", "bl_pos_only.ply", "ae_cache.mdd"),
}
(D / "reimp.json").write_text(json.dumps(out), encoding="utf-8")
"""


def max_err(a, b):
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return abs(float(a) - float(b))
    if isinstance(a, list) and isinstance(b, list) and len(a) == len(b):
        return max((max_err(x, y) for x, y in zip(a, b)), default=0.0)
    return 0.0 if a == b else math.inf


def main():
    with tempfile.TemporaryDirectory(dir=ROOT / "tests", prefix="w273_other_") as td:
        d = Path(td)
        p1 = d / "exp.py"
        p1.write_text(EXPORT_SCRIPT, encoding="utf-8")
        subprocess.run(
            [str(BLENDER), "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(p1)],
            env=dict(os.environ, TEMP=str(d), TMP=str(d)), cwd=ROOT, check=True,
        )
        ref = json.loads((d / "ref.json").read_text(encoding="utf-8"))

        env = dict(os.environ, CARGO_NET_OFFLINE="true", TMP=str(ROOT / "tests"), TEMP=str(ROOT / "tests"))
        if (ROOT / "target/cargo-home/registry").exists():
            env["CARGO_HOME"] = str(ROOT / "target/cargo-home")
        proc = subprocess.run(
            ["cargo", "run", "--offline", "--quiet", "--target-dir", str(TARGET_DIR),
             "-p", "aether_io", "--example", "w273_other_io", "--", str(d)],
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

    cases = {}
    def chk(nm, a, b, tol):
        err = max_err(a, b)
        ok = math.isfinite(err) and err <= tol
        cases[nm] = {"pass": ok, "max_abs_error": err if math.isfinite(err) else None, "tolerance": tol}

    for key in ["stl_bin_in", "stl_asc_in", "ply_bin_in", "ply_asc_in"]:
        chk(f"import.{key}.volume", rust[key]["signed_volume"], 8.0, 1e-4)
    for key in ["ply_bin_in", "ply_asc_in"]:
        chk(f"import.{key}.verts", rust[key]["sorted_verts"], ref["sorted_corner_verts"], 1e-5)
        chk(f"import.{key}.face_count", rust[key]["face_count"], ref["face_count"], 0)
    for key in ["stl_bin_in", "stl_asc_in"]:
        chk(f"import.{key}.face_count", rust[key]["face_count"], 12, 0)
    chk("import.pc2.frames", rust["pc2_in"]["frames"], ref["frames"], 1e-6)
    chk("import.mdd.frames", rust["mdd_in"]["frames"], ref["frames"], 1e-6)
    chk("import.mdd.times", rust["mdd_in"]["times"], ref["times"], 1e-6)

    for key in ["ae_bin_stl", "ae_asc_stl"]:
        chk(f"reimport.{key}.verts", reimp[key]["sorted_verts"], ref["sorted_verts"], 1e-5)
    for key in ["ae_bin_ply", "ae_asc_ply"]:
        chk(f"reimport.{key}.verts", reimp[key]["sorted_verts"], ref["sorted_corner_verts"], 1e-5)
    chk("reimport.ae_pc2_vs_bl_eval", reimp["ae_pc2_eval"], ref["bl_pc2_eval"], 1e-6)
    chk("reimport.ae_mdd_vs_bl_eval", reimp["ae_mdd_eval"], ref["bl_mdd_eval"], 1e-6)
    for gk, gv in rust["guards"].items():
        cases[f"guard.{gk}"] = {"pass": bool(gv), "expected_error": True}

    passed = sum(int(v["pass"]) for v in cases.values())
    failed = len(cases) - passed
    report = {
        "tranche": "W273",
        "feature": "io.other",
        "blender": "5.2.2 LTS",
        "hash": EXPECTED_HASH,
        "passed": passed,
        "failed": failed,
        "cases": cases,
    }
    (ROOT / "mapping/w273_other_io_parity_report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    fails = [k for k, v in cases.items() if not v["pass"]]
    print(f"w273_other_io: {passed}/{len(cases)} PASS, {failed} FAIL {fails}")
    raise SystemExit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
