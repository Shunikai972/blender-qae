"""Wave 63 differential verification against live Blender 5.2.2 LTS:
1) Pure-Rust glTF 2.0 morph targets (`tests/aether_morph.glb` -> `StretchZ` 0.5, delta=0.750000).
2) Pure-Rust Autodesk FBX 7.4 binary skinned armature (`tests/aether_rigged.fbx` -> Root->Upper + vgs + ARMATURE).
Writes `mapping/wave63_parity_report.json`.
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

    subprocess.run([cargo_exe, "run", "-p", "aether_cli", "--quiet", "--", "write-glb-morph-test"], cwd=ROOT, env=env, check=True)
    subprocess.run([cargo_exe, "run", "-p", "aether_cli", "--quiet", "--", "write-fbx-rig-test"], cwd=ROOT, env=env, check=True)

    morph_p = ROOT / "tests" / "aether_morph.glb"
    fbx_p = ROOT / "tests" / "aether_rigged.fbx"
    probe = ROOT / "tests" / "_verify_w63_tmp.py"
    probe.write_text(f"""
import bpy, json
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=r"{morph_p}")
mo = [o for o in bpy.context.scene.objects if o.type == "MESH"][0]
sk = mo.data.shape_keys
keys = [[k.name, round(k.value, 4)] for k in sk.key_blocks] if sk else []
md = max((sk.key_blocks["StretchZ"].data[i].co - sk.key_blocks["Basis"].data[i].co).length for i in range(len(mo.data.vertices)))

bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.fbx(filepath=r"{fbx_p}")
arms = [o for o in bpy.context.scene.objects if o.type == "ARMATURE"]
fms = [o for o in bpy.context.scene.objects if o.type == "MESH"]
bones = [[b.name, b.parent.name if b.parent else None] for b in arms[0].data.bones] if arms else []
vgs = [vg.name for vg in fms[0].vertex_groups] if fms else []
mods = [m.type for m in fms[0].modifiers] if fms else []
print("W63_JSON:" + json.dumps({{"morph_keys": keys, "morph_delta": md, "fbx_bones": bones, "fbx_vgs": vgs, "fbx_mods": mods}}))
""", encoding="utf-8")
    try:
        out = subprocess.check_output([BLENDER, "--background", "--factory-startup", "--python", str(probe)], text=True, stderr=subprocess.STDOUT)
    finally:
        if probe.exists():
            probe.unlink()
    res = json.loads([l for l in out.splitlines() if l.startswith("W63_JSON:")][0].split("W63_JSON:", 1)[1])

    checks = [
        {
            "name": "glb_morph_targets_blender",
            "passed": res["morph_keys"] == [["Basis", 1.0], ["StretchZ", 0.5]] and abs(res["morph_delta"] - 0.75) < 1e-5,
            "bytes": morph_p.stat().st_size,
            "keys": res["morph_keys"],
            "max_delta": res["morph_delta"],
        },
        {
            "name": "fbx_binary_skinned_armature_blender",
            "passed": res["fbx_bones"] == [["Root", None], ["Upper", "Root"]] and res["fbx_vgs"] == ["Root", "Upper"] and res["fbx_mods"] == ["ARMATURE"],
            "bytes": fbx_p.stat().st_size,
            "bones": res["fbx_bones"],
            "vgs": res["fbx_vgs"],
            "mods": res["fbx_mods"],
        },
    ]
    report = {
        "wave": 63,
        "passed": sum(1 for c in checks if c["passed"]),
        "failed": sum(1 for c in checks if not c["passed"]),
        "checks": checks,
    }
    rep_path = ROOT / "mapping" / "wave63_parity_report.json"
    rep_path.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(f"WAVE63 PARITY: {report['passed']}/{len(checks)} PASS -> {rep_path}")
    for c in checks:
        print(f"  [{'PASS' if c['passed'] else 'FAIL'}] {c['name']}")
    sys.exit(0 if report["failed"] == 0 else 1)

if __name__ == "__main__":
    main()
