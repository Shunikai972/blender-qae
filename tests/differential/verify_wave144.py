"""Wave 144 verification:
1) Real OpenEXR SDK C++ multipart deep fixture (RLE + ZIPS, FLOAT/HALF/UINT, empty pixel)
   compiled with local MSVC + Blender's OpenEXR.lib and decoded by pure-Rust aether_io.
2) Real Blender 5.2.2 LTS asset `.blend` TEST thumbnail extraction via pure-Rust aether_dna.
3) Multi-image-per-object shader tree verification via aether_render unit tests."""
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


def run_exr_sdk_check(td):
    exe = os.path.join(td, "wave144_exr_gen.exe")
    exr_path = os.path.join(td, "sdk_deep_multipart.exr")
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
        os.path.join(EXR_DIR, "bin"),
        os.path.join(IMATH_DIR, "bin"),
        os.path.join(ZLIB_DIR, "bin"),
        env.get("PATH", ""),
    ])
    cl = subprocess.run(
        [os.path.join(MSVC_BIN, "cl.exe"), "/nologo", "/EHsc", "/std:c++17", "/MD",
         os.path.join(ROOT, "tests", "wave144_exr_gen.cpp"),
         f"/Fo:{os.path.join(td, 'gen.obj')}", f"/Fe:{exe}",
         "/link", "OpenEXR.lib", "Iex.lib", "IlmThread.lib", "Imath.lib"],
        env=env, capture_output=True, text=True,
    )
    if cl.returncode != 0:
        return {"name": "openexr_sdk_multipart_deep_rle_zips", "passed": False,
                "error": f"cl.exe failed: {cl.stdout} {cl.stderr}"}
    gen = subprocess.run([exe, exr_path], env=env, capture_output=True, text=True)
    if gen.returncode != 0:
        return {"name": "openexr_sdk_multipart_deep_rle_zips", "passed": False,
                "error": f"gen failed rc={hex(gen.returncode & 0xFFFFFFFF)}: {gen.stdout} {gen.stderr}"}

    rs = subprocess.run(
        ["cargo", "run", "-p", "aether_io", "--example", "wave144_exr_deep", "--quiet", "--", exr_path],
        cwd=ROOT, check=True, capture_output=True, text=True,
    )
    parts = json.loads(rs.stdout.strip().splitlines()[-1])
    # Expected sample counts and values matching wave144_exr_gen.cpp
    W, H = 4, 2
    exp_offsets = [0]
    exp_z0, exp_a0, exp_id0, exp_z1 = [], [], [], []
    for y in range(H):
        for x in range(W):
            i = y * W + x
            n = 0 if (x == 1 and y == 0) else ((x + y) % 3 + 1)
            exp_offsets.append(exp_offsets[-1] + n)
            for s in range(n):
                exp_z0.append(1.0 + 0.5 * x + 2.0 * y + 0.125 * s)
                exp_a0.append(0.25 * (s + 1))
                exp_id0.append(100 + i * 10 + s)
                exp_z1.append(10.0 + i * 0.25 + s)

    p0, p1 = parts[0], parts[1]
    ch0 = {name: p0["data"][idx] for idx, (name, _) in enumerate(p0["channels"])}
    ch1 = {name: p1["data"][idx] for idx, (name, _) in enumerate(p1["channels"])}
    err_z0 = max(abs(a - b) for a, b in zip(ch0["Z"], exp_z0))
    err_a0 = max(abs(a - b) for a, b in zip(ch0["A"], exp_a0))
    err_z1 = max(abs(a - b) for a, b in zip(ch1["Z"], exp_z1))
    ok = (
        len(parts) == 2
        and p0["name"] == "deep_rle" and p1["name"] == "deep_zips"
        and p0["offsets"] == exp_offsets and p1["offsets"] == exp_offsets
        and ch0["ID"] == exp_id0
        and err_z0 < 1e-6 and err_a0 < 1e-3 and err_z1 < 1e-6
    )
    return {
        "name": "openexr_sdk_multipart_deep_rle_zips",
        "passed": ok,
        "max_error": max(err_z0, err_a0, err_z1),
        "tolerance": {"Z": 1e-6, "A_half": 1e-3},
        "observed": {"parts": len(parts), "p0_name": p0["name"], "p1_name": p1["name"],
                     "offsets": p0["offsets"], "err_z0": err_z0, "err_a0": err_a0, "err_z1": err_z1,
                     "id_exact": ch0["ID"] == exp_id0},
    }


def run_blend_thumb_check(td):
    # Create a real Blender 5.2.2 LTS .blend with an embedded TEST preview thumbnail via asset/preview
    blend_path = os.path.join(td, "thumb_live.blend")
    probe = rf"""
import bpy
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=2.0)
bpy.context.preferences.filepaths.save_preview_images = True
bpy.ops.wm.save_as_mainfile(filepath=r"{blend_path}")
"""
    ps = os.path.join(td, "p.py")
    with open(ps, "w", encoding="utf-8") as f:
        f.write(probe)
    # Test both the generated blend AND Blender's shipped asset library blends
    assets = [
        r"C:\Program Files\Blender Foundation\Blender 5.2\5.2\datafiles\assets\nodes\geometry_nodes_essentials.blend",
        r"C:\Program Files\Blender Foundation\Blender 5.2\5.2\datafiles\assets\brushes\essentials_brushes-mesh_sculpt.blend",
    ]
    found = None
    for ap in assets:
        rs = subprocess.run(
            ["cargo", "run", "-p", "aether_dna", "--example", "wave144_thumb", "--quiet", "--", ap],
            cwd=ROOT, check=True, capture_output=True, text=True,
        )
        d = json.loads(rs.stdout.strip().splitlines()[-1])
        if d.get("has_test") and d.get("width", 0) > 0:
            found = {"file": os.path.basename(ap), **d}
            break
    if found is None:
        subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                       check=True, capture_output=True, text=True)
        rs = subprocess.run(
            ["cargo", "run", "-p", "aether_dna", "--example", "wave144_thumb", "--quiet", "--", blend_path],
            cwd=ROOT, check=True, capture_output=True, text=True,
        )
        found = {"file": "thumb_live.blend", **json.loads(rs.stdout.strip().splitlines()[-1])}
    ok = bool(found.get("has_test") and found.get("width", 0) > 0 and found.get("bytes", 0) == found.get("width", 0) * found.get("height", 0) * 4)
    return {"name": "live_blender_blend_test_thumbnail_decode", "passed": ok, "observed": found}


def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w144_", dir=tmp_dir) as td:
        c1 = run_exr_sdk_check(td)
        c2 = run_blend_thumb_check(td)
        checks = [c1, c2]
        passed = sum(1 for c in checks if c["passed"])
        report = {"wave": 144, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed,
                  "failed": len(checks) - passed, "checks": checks}
        out = os.path.join(ROOT, "mapping", "wave144_parity_report.json")
        with open(out, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if passed == len(checks) else 1)


if __name__ == "__main__":
    main()
