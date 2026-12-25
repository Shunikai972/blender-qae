"""Wave 57 differential verification against live Blender 5.2.2 LTS:
1) Pure-Rust OpenVDB sparse 8x8x8 float grid (`tests/aether_sphere.vdb`) loaded & meshed by Blender.
2) Pure-Rust USD Crate `.usdc` decoder reading `tests/ref_cube_522.usdc` and `tests/ref_bevel_522.usdc`.
Writes `mapping/wave57_parity_report.json`.
"""
import json, os, subprocess, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"

def main():
    env = os.environ.copy()
    env["PATH"] = os.path.join(os.path.expanduser("~"), ".cargo", "bin") + os.pathsep + env.get("PATH", "")

    # 1. Regenerate tests/aether_sphere.vdb from pure Rust
    cargo_exe = os.path.join(os.path.expanduser("~"), ".cargo", "bin", "cargo.exe")
    if not os.path.exists(cargo_exe):
        cargo_exe = "cargo"
    subprocess.run([cargo_exe, "run", "-p", "aether_cli", "--quiet", "--", "write-vdb-test"], cwd=ROOT, env=env, check=True)
    vdb_path = ROOT / "tests" / "aether_sphere.vdb"

    probe = ROOT / "tests" / "_verify_w57_tmp.py"
    probe.write_text(f"""
import bpy, json
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.object.volume_import(filepath=r"{vdb_path}")
v = bpy.context.active_object
v.data.grids.load()
bpy.ops.mesh.primitive_cube_add(size=1.0)
c = bpy.context.active_object
m = c.modifiers.new("V2M", "VOLUME_TO_MESH")
m.object = v; m.grid_name = "density"; m.threshold = 0.05
me = c.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()
xs = [vt.co.x for vt in me.vertices]
ys = [vt.co.y for vt in me.vertices]
zs = [vt.co.z for vt in me.vertices]
res = {{
    "grids": [(g.name, g.data_type) for g in v.data.grids],
    "verts": len(me.vertices),
    "polys": len(me.polygons),
    "center": [(min(xs)+max(xs))/2, (min(ys)+max(ys))/2, (min(zs)+max(zs))/2] if xs else None,
    "err": v.data.grids.error_message,
}}
print("W57_JSON:" + json.dumps(res))
""", encoding="utf-8")
    try:
        out = subprocess.check_output([BLENDER, "--background", "--factory-startup", "--python", str(probe)], text=True, stderr=subprocess.STDOUT)
    finally:
        if probe.exists():
            probe.unlink()
    line = [l for l in out.splitlines() if l.startswith("W57_JSON:")][0]
    vdb_res = json.loads(line.split("W57_JSON:", 1)[1])

    checks = []
    ok_vdb = (
        vdb_res["grids"] == [["density", "FLOAT"]]
        and vdb_res["verts"] == 146
        and vdb_res["polys"] == 144
        and vdb_res["err"] == ""
        and all(abs(c - 0.875) < 1e-3 for c in vdb_res["center"])
    )
    checks.append({
        "name": "openvdb_sparse_8x8x8_blender_import",
        "passed": ok_vdb,
        "bytes": vdb_path.stat().st_size,
        "blender_result": vdb_res,
    })

    # 2. Pure-Rust aether_io USDC & OpenVDB unit verification
    t_out = subprocess.check_output(
        [cargo_exe, "test", "-p", "aether_io", "--lib", "--", "usdc::tests", "openvdb::tests"],
        cwd=ROOT, env=env, text=True, stderr=subprocess.STDOUT,
    )
    ok_usdc = "imports_real_blender_522_usdc_cube_with_uvs ... ok" in t_out and "imports_real_blender_522_usdc_beveled_cube ... ok" in t_out
    ok_vdb_rd = "parses_real_blender_522_smoke_vdb_descriptors ... ok" in t_out
    checks.append({"name": "usdc_binary_cube_and_bevel_import", "passed": ok_usdc})
    checks.append({"name": "openvdb_225_blender_descriptors_read", "passed": ok_vdb_rd})

    report = {
        "wave": 57,
        "passed": sum(1 for c in checks if c["passed"]),
        "failed": sum(1 for c in checks if not c["passed"]),
        "checks": checks,
    }
    rep_path = ROOT / "mapping" / "wave57_parity_report.json"
    rep_path.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(f"WAVE57 PARITY: {report['passed']}/{len(checks)} PASS -> {rep_path}")
    for c in checks:
        print(f"  [{'PASS' if c['passed'] else 'FAIL'}] {c['name']}")
    sys.exit(0 if report["failed"] == 0 else 1)

if __name__ == "__main__":
    main()
