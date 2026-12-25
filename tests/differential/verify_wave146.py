"""Wave 146 verification:
1) Real OpenEXR SDK DEEPTILED multipart (4x3, tile 3x2 partial edge tiles, NONE + ZIPS, FLOAT/HALF/UINT).
2) Real Blender 5.2.2 LTS linked library + library override `.blend` inspection via pure-Rust aether_dna.
3) Real Blender 5.2.2 LTS multi-object animated `.usdc` decoded by pure-Rust import_usdc_multi_prim_animation."""
import json
import os
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
MSVC_BIN = os.path.join(ROOT, "target", "win-build", "VC", "Tools", "MSVC", "14.44.35207", "bin", "Hostx64", "x64")
MSVC_INC = os.path.join(ROOT, "target", "win-build", "VC", "Tools", "MSVC", "14.44.35207", "include")
MSVC_LIB = os.path.join(ROOT, "target", "win-build", "VC", "Tools", "MSVC", "14.44.35207", "lib", "x64")
SDK_INC = os.path.join(ROOT, "target", "win-build", "sdk", "c", "Include", "10.0.26100.0")
SDK_LIB = os.path.join(ROOT, "target", "win-build", "sdk", "c")
EXR_DIR = os.path.join(ROOT, "upstream", "blender", "lib", "windows_x64", "openexr")
IMATH_DIR = os.path.join(ROOT, "upstream", "blender", "lib", "windows_x64", "imath")
ZLIB_DIR = os.path.join(ROOT, "upstream", "blender", "lib", "windows_x64", "zlib")
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"


def run_exr_tiled_sdk(td):
    exe = os.path.join(td, "wave146_exr_tiled_gen.exe")
    exr_path = os.path.join(td, "sdk_deeptile_multipart.exr")
    env = os.environ.copy()
    env["INCLUDE"] = ";".join([
        MSVC_INC,
        os.path.join(SDK_INC, "ucrt"), os.path.join(SDK_INC, "um"), os.path.join(SDK_INC, "shared"),
        os.path.join(EXR_DIR, "include"), os.path.join(EXR_DIR, "include", "OpenEXR"),
        os.path.join(IMATH_DIR, "include"), os.path.join(IMATH_DIR, "include", "Imath"),
    ])
    env["LIB"] = ";".join([
        MSVC_LIB,
        os.path.join(SDK_LIB, "ucrt", "x64"), os.path.join(SDK_LIB, "um", "x64"),
        os.path.join(EXR_DIR, "lib"), os.path.join(IMATH_DIR, "lib"), os.path.join(ZLIB_DIR, "lib"),
    ])
    env["PATH"] = ";".join([
        MSVC_BIN,
        os.path.join(ROOT, "target", "blender522", "install", "blender.shared"),
        os.path.join(EXR_DIR, "bin"), os.path.join(IMATH_DIR, "bin"), os.path.join(ZLIB_DIR, "bin"),
        env.get("PATH", ""),
    ])
    cl = subprocess.run(
        [os.path.join(MSVC_BIN, "cl.exe"), "/nologo", "/EHsc", "/std:c++17", "/MD",
         os.path.join(ROOT, "tests", "wave146_exr_tiled_gen.cpp"),
         f"/Fo:{os.path.join(td, 'tgen.obj')}", f"/Fe:{exe}",
         "/link", "OpenEXR.lib", "Iex.lib", "IlmThread.lib", "Imath.lib"],
        env=env, capture_output=True, text=True,
    )
    if cl.returncode != 0:
        return {"name": "openexr_sdk_deeptile_multipart_none_zips", "passed": False, "error": cl.stdout + cl.stderr}
    gen = subprocess.run([exe, exr_path], env=env, capture_output=True, text=True)
    if gen.returncode != 0:
        return {"name": "openexr_sdk_deeptile_multipart_none_zips", "passed": False, "error": f"rc={hex(gen.returncode & 0xFFFFFFFF)}"}
    rs = subprocess.run(
        ["cargo", "run", "-p", "aether_io", "--example", "wave144_exr_deep", "--quiet", "--", exr_path],
        cwd=ROOT, check=True, capture_output=True, text=True,
    )
    parts = json.loads(rs.stdout.strip().splitlines()[-1])
    W, H = 4, 3
    exp_offsets = [0]
    exp_z0, exp_a0, exp_id0, exp_z1 = [], [], [], []
    for y in range(H):
        for x in range(W):
            i = y * W + x
            n = 0 if (x == 3 and y == 2) else ((x + y * 2) % 3 + 1)
            exp_offsets.append(exp_offsets[-1] + n)
            for s in range(n):
                exp_z0.append(2.0 + 0.25 * x + 1.5 * y + 0.5 * s)
                exp_a0.append(0.5 * (s + 1))
                exp_id0.append(500 + i * 7 + s)
                exp_z1.append(5.0 + 0.125 * i + s)
    p0, p1 = parts[0], parts[1]
    ch0 = {name: p0["data"][idx] for idx, (name, _) in enumerate(p0["channels"])}
    ch1 = {name: p1["data"][idx] for idx, (name, _) in enumerate(p1["channels"])}
    err_z0 = max(abs(a - b) for a, b in zip(ch0["Z"], exp_z0))
    err_a0 = max(abs(a - b) for a, b in zip(ch0["A"], exp_a0))
    err_z1 = max(abs(a - b) for a, b in zip(ch1["Z"], exp_z1))
    ok = (
        len(parts) == 2 and p0["name"] == "deeptile_none" and p1["name"] == "deeptile_zips"
        and p0["offsets"] == exp_offsets and p1["offsets"] == exp_offsets
        and ch0["ID"] == exp_id0 and err_z0 < 1e-6 and err_a0 < 1e-3 and err_z1 < 1e-6
    )
    return {
        "name": "openexr_sdk_deeptile_multipart_none_zips",
        "passed": ok,
        "max_error": max(err_z0, err_a0, err_z1),
        "observed": {"parts": len(parts), "err_z0": err_z0, "err_a0": err_a0, "err_z1": err_z1, "id_exact": ch0["ID"] == exp_id0},
    }


def run_blend_override(td):
    lib_p = os.path.join(td, "lib.blend")
    ov_p = os.path.join(td, "override.blend")
    ps = os.path.join(td, "ov.py")
    with open(ps, "w", encoding="utf-8") as f:
        f.write(rf"""
import bpy
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=2.0, location=(0.0, 0.0, 0.0))
ob = bpy.context.active_object
ob.name = "LibCube"
bpy.ops.wm.save_as_mainfile(filepath=r"{lib_p}")

bpy.ops.wm.read_factory_settings(use_empty=True)
with bpy.data.libraries.load(r"{lib_p}", link=True) as (df, dt):
    dt.objects = ["LibCube"]
linked = dt.objects[0]
bpy.context.collection.objects.link(linked)
local_ov = linked.override_create(remap_local_usages=True)
local_ov.location = (3.5, -1.25, 2.0)
bpy.ops.wm.save_as_mainfile(filepath=r"{ov_p}")
""")
    subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps], check=True, capture_output=True, text=True)
    rs = subprocess.run(
        ["cargo", "run", "-p", "aether_dna", "--example", "wave146_override", "--quiet", "--", ov_p],
        cwd=ROOT, check=True, capture_output=True, text=True,
    )
    d = json.loads(rs.stdout.strip().splitlines()[-1])
    ov_obs = [o for o in d["objects"] if "LibCube" in o["name"]]
    loc_ok = any(max(abs(a - b) for a, b in zip(o["location"], [3.5, -1.25, 2.0])) < 1e-5 for o in ov_obs)
    ok = len(d["libraries"]) >= 1 and len(d["overrides"]) >= 1 and loc_ok
    return {"name": "live_blender_library_override_decode", "passed": ok, "observed": d}


def run_usdc_multi_prim_anim(td):
    usd_p = os.path.join(td, "anim2.usdc")
    ps = os.path.join(td, "u.py")
    with open(ps, "w", encoding="utf-8") as f:
        f.write(rf"""
import bpy
bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene
sc.frame_start = 1; sc.frame_end = 10
bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0.0, 0.0, 0.0))
a = bpy.context.active_object; a.name = "BoxA"
a.keyframe_insert("location", frame=1)
a.location = (4.0, 0.0, 1.0); a.keyframe_insert("location", frame=10)
bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0.0, 2.0, 0.0))
b = bpy.context.active_object; b.name = "BoxB"
b.keyframe_insert("location", frame=1)
b.location = (0.0, -3.0, 5.0); b.keyframe_insert("location", frame=10)
bpy.ops.wm.usd_export(filepath=r"{usd_p}", export_animation=True, export_materials=False)
""")
    subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps], check=True, capture_output=True, text=True)
    rs = subprocess.run(
        ["cargo", "run", "-p", "aether_io", "--example", "wave146_usdc_anim", "--quiet", "--", usd_p],
        cwd=ROOT, check=True, capture_output=True, text=True,
    )
    anim = json.loads(rs.stdout.strip().splitlines()[-1])
    tracks = anim.get("tracks", [])
    boxa = [t for t in tracks if "BoxA" in t["prim_path"] and "translate" in t["property"]]
    boxb = [t for t in tracks if "BoxB" in t["prim_path"] and "translate" in t["property"]]
    ok = len(boxa) >= 1 and len(boxb) >= 1 and len(boxa[0]["samples"]) >= 2 and len(boxb[0]["samples"]) >= 2
    err = 0.0
    if ok:
        ea = max(abs(x - y) for x, y in zip(boxa[0]["samples"][-1][1], [4.0, 0.0, 1.0]))
        eb = max(abs(x - y) for x, y in zip(boxb[0]["samples"][-1][1], [0.0, -3.0, 5.0]))
        err = max(ea, eb)
        ok = err < 1e-4
    return {"name": "usdc_multi_prim_animation_import_vs_blender", "passed": ok, "max_error": err,
            "observed": {"track_count": len(tracks), "tracks": tracks[:4]}}


def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w146_", dir=tmp_dir) as td:
        c1 = run_exr_tiled_sdk(td)
        c2 = run_blend_override(td)
        c3 = run_usdc_multi_prim_anim(td)
        checks = [c1, c2, c3]
        passed = sum(1 for c in checks if c["passed"])
        report = {"wave": 146, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed,
                  "failed": len(checks) - passed, "checks": checks}
        out = os.path.join(ROOT, "mapping", "wave146_parity_report.json")
        with open(out, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if passed == len(checks) else 1)


if __name__ == "__main__":
    main()
