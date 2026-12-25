"""Wave 72 differential verification against live Blender 5.2.2 LTS:
1) Standalone pure-Rust Pixar USD Crate (.usdc 0.8.0) binary writer -> Blender wm.usd_import.
2) Pure-Rust aether_nodes::catalog FunctionNode* 4x4 matrix & Rodrigues quaternion rotation math vs mathutils.
Writes `mapping/wave72_parity_report.json`.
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

    subprocess.run([cargo_exe, "run", "-p", "aether_cli", "--quiet", "--", "write-usdc-test"], cwd=ROOT, env=env, check=True)
    nm_raw = subprocess.check_output(
        [cargo_exe, "run", "-p", "aether_cli", "--quiet", "--", "wave72-node-math"],
        cwd=ROOT, env=env, text=True,
    ).strip()
    nm = json.loads(nm_raw)

    usdc_p = ROOT / "tests" / "aether_bevel.usdc"
    probe = ROOT / "tests" / "_verify_w72_tmp.py"
    probe.write_text(f"""
import bpy, json
from mathutils import Matrix, Quaternion, Vector

# 1) Standalone Rust USDC 0.8.0 import in Blender 5.2.2 LTS
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.wm.usd_import(filepath=r"{usdc_p}")
ms = [o for o in bpy.context.scene.objects if o.type == "MESH"]
obj_info = []
for o in ms:
    xs = [v.co.x for v in o.data.vertices]
    ys = [v.co.y for v in o.data.vertices]
    zs = [v.co.z for v in o.data.vertices]
    obj_info.append({{
        "name": o.name,
        "verts": len(o.data.vertices),
        "faces": len(o.data.polygons),
        "dims": [round(max(xs)-min(xs), 5), round(max(ys)-min(ys), 5), round(max(zs)-min(zs), 5)],
    }})

# 2) mathutils reference for FunctionNode* matrix & rotation ops
M = Matrix.Translation((1.5, -2.0, 3.25)) @ Matrix.Diagonal((2.0, 3.0, 4.0, 1.0))
det = M.determinant()
inv = M.inverted()
q = Quaternion(Vector((1.0, 2.0, 3.0)).normalized(), 0.75)
rv = q @ Vector((1.0, -1.0, 0.5))

print("W72_JSON:" + json.dumps({{
    "objs": obj_info,
    "det": det,
    "inv": [inv[r][c] for r in range(4) for c in range(4)],
    "rot_vec": [rv.x, rv.y, rv.z],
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
    res = json.loads([l for l in out.splitlines() if l.startswith("W72_JSON:")][0].split("W72_JSON:", 1)[1])

    d_det = abs(nm["det"] - res["det"])
    d_inv = max(abs(nm["inv"][i] - res["inv"][i]) for i in range(16))
    d_rot = max(abs(nm["rot_vec"][i] - res["rot_vec"][i]) for i in range(3))

    usdc_ok = (
        len(res["objs"]) == 1
        and res["objs"][0]["name"] == "AetherUsdcCube"
        and res["objs"][0]["verts"] == 24
        and res["objs"][0]["faces"] == 26
        and res["objs"][0]["dims"] == [2.0, 3.0, 4.0]
    )
    math_ok = d_det < 1e-6 and d_inv < 1e-6 and d_rot < 1e-6

    checks = [
        {
            "name": "usdc_binary_standalone_export_blender",
            "passed": usdc_ok,
            "bytes": usdc_p.stat().st_size,
            "objs": res["objs"],
        },
        {
            "name": "catalog_function_matrix_and_rotation_parity",
            "passed": math_ok,
            "d_det": d_det,
            "d_inv": d_inv,
            "d_rot": d_rot,
        },
    ]
    report = {
        "wave": 72,
        "passed": sum(1 for c in checks if c["passed"]),
        "failed": sum(1 for c in checks if not c["passed"]),
        "checks": checks,
    }
    rep_path = ROOT / "mapping" / "wave72_parity_report.json"
    rep_path.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(f"WAVE72 PARITY: {report['passed']}/{len(checks)} PASS -> {rep_path}")
    for c in checks:
        print(f"  [{'PASS' if c['passed'] else 'FAIL'}] {c['name']}")
    sys.exit(0 if report["failed"] == 0 else 1)


if __name__ == "__main__":
    main()
