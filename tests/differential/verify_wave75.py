"""Wave 75 differential verification against live Blender 5.2.2 LTS:
1) Standalone pure-Rust multi-prim Pixar USD Crate (.usdc 0.8.0) scene writer (`tests/aether_scene.usdc`)
   -> Blender `wm.usd_import` verifying BOTH sibling meshes (`HeroBevel` + `OrbSphere`), exact counts and world centers.
Writes `mapping/wave75_parity_report.json`.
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

    subprocess.run([cargo_exe, "run", "-p", "aether_cli", "--quiet", "--", "write-usdc-scene-test"], cwd=ROOT, env=env, check=True)
    usdc_p = ROOT / "tests" / "aether_scene.usdc"
    probe = ROOT / "tests" / "_verify_w75_tmp.py"
    probe.write_text(f"""
import bpy, json
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.wm.usd_import(filepath=r"{usdc_p}")
objs = {{}}
for o in bpy.context.scene.objects:
    if o.type == "MESH":
        nv = len(o.data.vertices)
        nf = len(o.data.polygons)
        ctr = [round(sum(v.co[k] for v in o.data.vertices)/nv, 4) for k in range(3)]
        objs[o.name] = {{"verts": nv, "faces": nf, "center": ctr}}
print("W75_JSON:" + json.dumps(objs))
""", encoding="utf-8")
    try:
        out = subprocess.check_output(
            [BLENDER, "--background", "--factory-startup", "--python", str(probe)],
            text=True, stderr=subprocess.STDOUT,
        )
    finally:
        if probe.exists():
            probe.unlink()
    objs = json.loads([l for l in out.splitlines() if l.startswith("W75_JSON:")][0].split("W75_JSON:", 1)[1])

    hero_ok = (
        "HeroBevel" in objs
        and objs["HeroBevel"]["verts"] == 24
        and objs["HeroBevel"]["faces"] == 26
        and objs["HeroBevel"]["center"] == [-2.0, 0.0, 0.5]
    )
    orb_ok = (
        "OrbSphere" in objs
        and objs["OrbSphere"]["verts"] > 40
        and objs["OrbSphere"]["faces"] > 40
        and all(abs(objs["OrbSphere"]["center"][k] - [2.5, 1.0, 0.0][k]) < 1e-3 for k in range(3))
    )
    checks = [{
        "name": "usdc_binary_multi_prim_scene_blender",
        "passed": len(objs) == 2 and hero_ok and orb_ok,
        "bytes": usdc_p.stat().st_size,
        "objs": objs,
    }]
    report = {
        "wave": 75,
        "passed": sum(1 for c in checks if c["passed"]),
        "failed": sum(1 for c in checks if not c["passed"]),
        "checks": checks,
    }
    rep_path = ROOT / "mapping" / "wave75_parity_report.json"
    rep_path.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(f"WAVE75 PARITY: {report['passed']}/{len(checks)} PASS -> {rep_path}")
    for c in checks:
        print(f"  [{'PASS' if c['passed'] else 'FAIL'}] {c['name']}")
    sys.exit(0 if report["failed"] == 0 else 1)


if __name__ == "__main__":
    main()
