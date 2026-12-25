"""Wave 74 differential verification against live Blender 5.2.2 LTS:
1) Pure-Rust Autodesk FBX 7.4 binary full TRS (Location + Rotation deg + Scale) keyframes -> Blender import_scene.fbx.
Writes `mapping/wave74_parity_report.json`.
"""
import json, math, os, subprocess, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"


def main():
    cargo_exe = os.path.join(os.path.expanduser("~"), ".cargo", "bin", "cargo.exe")
    if not os.path.exists(cargo_exe):
        cargo_exe = "cargo"
    env = os.environ.copy()
    env["PATH"] = os.path.dirname(cargo_exe) + os.pathsep + env.get("PATH", "")

    subprocess.run([cargo_exe, "run", "-p", "aether_cli", "--quiet", "--", "write-fbx-trs-test"], cwd=ROOT, env=env, check=True)
    fbx_p = ROOT / "tests" / "aether_trs.fbx"
    probe = ROOT / "tests" / "_verify_w74_tmp.py"
    probe.write_text(f"""
import bpy, json, math
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.fbx(filepath=r"{fbx_p}")
obj = [o for o in bpy.context.scene.objects if o.type == "MESH"][0]
frames = {{}}
for fr in [1, 25]:
    bpy.context.scene.frame_set(fr)
    ev = obj.evaluated_get(bpy.context.evaluated_depsgraph_get())
    frames[str(fr)] = {{
        "loc": [round(ev.location.x, 5), round(ev.location.y, 5), round(ev.location.z, 5)],
        "rot_deg": [round(math.degrees(ev.rotation_euler.x), 4), round(math.degrees(ev.rotation_euler.y), 4), round(math.degrees(ev.rotation_euler.z), 4)],
        "scale": [round(ev.scale.x, 5), round(ev.scale.y, 5), round(ev.scale.z, 5)],
    }}
print("W74_JSON:" + json.dumps({{"frames": frames, "fps": bpy.context.scene.render.fps}}))
""", encoding="utf-8")
    try:
        out = subprocess.check_output(
            [BLENDER, "--background", "--factory-startup", "--python", str(probe)],
            text=True, stderr=subprocess.STDOUT,
        )
    finally:
        if probe.exists():
            probe.unlink()
    res = json.loads([l for l in out.splitlines() if l.startswith("W74_JSON:")][0].split("W74_JSON:", 1)[1])

    f1 = res["frames"]["1"]
    f25 = res["frames"]["25"]
    close = lambda a, b, tol=1e-3: all(abs(a[i] - b[i]) < tol for i in range(3))
    trs_ok = (
        res["fps"] == 24
        and close(f1["loc"], [0.0, 0.0, 0.0])
        and close(f1["rot_deg"], [0.0, 0.0, 0.0])
        and close(f1["scale"], [1.0, 1.0, 1.0])
        and close(f25["loc"], [3.0, 0.0, 1.0])
        and close(f25["rot_deg"], [0.0, 0.0, 90.0], 0.05)
        and close(f25["scale"], [2.0, 1.5, 0.5])
    )
    checks = [{
        "name": "fbx_binary_trs_animated_blender",
        "passed": trs_ok,
        "bytes": fbx_p.stat().st_size,
        "fps": res["fps"],
        "frames": res["frames"],
    }]
    report = {
        "wave": 74,
        "passed": sum(1 for c in checks if c["passed"]),
        "failed": sum(1 for c in checks if not c["passed"]),
        "checks": checks,
    }
    rep_path = ROOT / "mapping" / "wave74_parity_report.json"
    rep_path.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(f"WAVE74 PARITY: {report['passed']}/{len(checks)} PASS -> {rep_path}")
    for c in checks:
        print(f"  [{'PASS' if c['passed'] else 'FAIL'}] {c['name']}")
    sys.exit(0 if report["failed"] == 0 else 1)


if __name__ == "__main__":
    main()
