"""Wave 99 differential round-trip vs Blender 5.2.2 LTS:
AETHER standalone template-free .blend (raw & Zstd) containing:
- bArmature + 3-bone hierarchy (Pelvis -> Spine -> Head)
- Layered/slotted Blender 5.2.2 bAction + FCurve (location.x & location.z) evaluated live
- Mesh Key/KeyBlock ShapeKeys (Basis + Spike curval=0.5)
-> Opened, evaluated, and re-saved by Blender 5.2.2 LTS -> Re-read by AETHER BlendFile::open.
"""
import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"

ENV = os.environ.copy()
ENV["CARGO_HOME"] = str(ROOT / "target/cargo-home")
ENV["TMP"] = ENV["TEMP"] = str(ROOT / "tests")
ENV["PYTHONDONTWRITEBYTECODE"] = "1"
ENV["PYTHONUTF8"] = "1"

PROBE = r"""
import bpy, json, sys
argv = sys.argv[sys.argv.index('--') + 1:]
out_json, resave_path = argv[0], argv[1]
sc = bpy.context.scene
hero = bpy.data.objects['Hero']
rig = bpy.data.objects['HeroRig']
bones = []
for b in rig.data.bones:
    bones.append({
        'name': b.name,
        'parent': b.parent.name if b.parent else None,
        'head': [round(c, 5) for c in b.head_local],
        'tail': [round(c, 5) for c in b.tail_local],
    })
sks = []
if hero.data.shape_keys:
    for kb in hero.data.shape_keys.key_blocks:
        sks.append({'name': kb.name, 'value': round(kb.value, 5), 'max_z': round(max(v.co.z for v in kb.data), 5)})
frames = {}
for f in (1, 6, 11, 16, 21):
    sc.frame_set(f)
    frames[str(f)] = [round(c, 5) for c in hero.location]
if resave_path:
    bpy.ops.wm.save_as_mainfile(filepath=resave_path)
res = {
    'bones': bones,
    'shape_keys': sks,
    'action': hero.animation_data.action.name if hero.animation_data and hero.animation_data.action else None,
    'frames': frames,
}
open(out_json, 'w', encoding='utf-8').write(json.dumps(res))
"""


def main():
    tmp = Path(tempfile.mkdtemp(prefix="w99_", dir=str(ROOT / "tests")))
    probe_py = tmp / "probe.py"
    try:
        probe_py.write_text(PROBE, encoding="utf-8")
        subprocess.run(
            ["cargo", "run", "-p", "aether_dna", "--example", "scene99", "--quiet", "--", str(tmp)],
            cwd=str(ROOT), env=ENV, check=True,
        )
        checks = []
        for idx, fname in enumerate(("rig_anim_raw.blend", "rig_anim_zstd.blend")):
            in_blend = tmp / fname
            out_json = tmp / f"out_{idx}.json"
            resave = tmp / f"resave_{idx}.blend"
            subprocess.run(
                [BLENDER, "--background", "--factory-startup", str(in_blend), "--python", str(probe_py), "--", str(out_json), str(resave)],
                check=True, capture_output=True, text=True,
            )
            data = json.loads(out_json.read_text(encoding="utf-8"))
            bmap = {b["name"]: b for b in data["bones"]}
            ok_rig = (
                len(bmap) == 3
                and bmap["Pelvis"]["parent"] is None
                and bmap["Spine"]["parent"] == "Pelvis"
                and bmap["Head"]["parent"] == "Spine"
                and abs(bmap["Head"]["tail"][2] - 2.9) < 1e-4
            )
            skmap = {s["name"]: s for s in data["shape_keys"]}
            ok_sk = (
                "Basis" in skmap and "Spike" in skmap
                and abs(skmap["Spike"]["value"] - 0.5) < 1e-4
                and abs(skmap["Spike"]["max_z"] - 2.5) < 1e-4
            )
            fr = data["frames"]
            # f=1 -> (0,0,1), f=6 -> (5,0,3), f=11 -> (10,0,5), f=16 -> (6,0,5), f=21 -> (2,0,5)
            ok_anim = (
                data["action"] == "HeroMove"
                and abs(fr["1"][0] - 0.0) < 1e-4 and abs(fr["1"][2] - 1.0) < 1e-4
                and abs(fr["6"][0] - 5.0) < 1e-4 and abs(fr["6"][2] - 3.0) < 1e-4
                and abs(fr["11"][0] - 10.0) < 1e-4 and abs(fr["11"][2] - 5.0) < 1e-4
                and abs(fr["16"][0] - 6.0) < 1e-4
                and abs(fr["21"][0] - 2.0) < 1e-4
            )
            # Re-read Blender-saved file in Rust
            r_rr = subprocess.run(
                ["cargo", "run", "-p", "aether_dna", "--example", "scene99", "--quiet", "--", str(tmp), str(resave)],
                cwd=str(ROOT), env=ENV, capture_output=True, text=True,
            )
            ok_rr = r_rr.returncode == 0
            passed = ok_rig and ok_sk and ok_anim and ok_rr
            checks.append({
                "name": f"standalone_rig_anim_shapekey_{fname}",
                "passed": passed,
                "expected": {"bones": 3, "spike_max_z": 2.5, "f6": [5.0, 0.0, 3.0], "f11": [10.0, 0.0, 5.0], "f16_x": 6.0, "rust_reread": True},
                "observed": data,
                "flags": {"rig": ok_rig, "shape_keys": ok_sk, "anim": ok_anim, "rust_reread": ok_rr},
            })
        n_pass = sum(c["passed"] for c in checks)
        report = {
            "wave": 99,
            "blender_version": "5.2.2 LTS",
            "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
            "passed": n_pass,
            "failed": len(checks) - n_pass,
            "total": len(checks),
            "checks": checks,
        }
        (ROOT / "mapping/wave99_parity_report.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
        print(json.dumps({"passed": n_pass, "total": len(checks), "flags": [c["flags"] for c in checks]}, indent=2))
        assert n_pass == len(checks), report
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    main()
