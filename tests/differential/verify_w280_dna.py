"""Wave 280 differential verifier for dna.sdna (live Blender 5.2.2 LTS DNA1 + 32/64-bit & evolution)."""
import json
import math
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
TARGET_DIR = ROOT / "target" / "sub_io_dna"
REPORT = ROOT / "mapping" / "w280_dna_parity_report.json"

BUILD_BLEND_SCRIPT = r'''
import bpy, json, sys
out_path = sys.argv[sys.argv.index("--") + 1]
bpy.ops.wm.read_factory_settings(use_empty=True)

long_name = "HeroObj_" + ("LongSegment_" * 7) + "End"  # 95 chars (> legacy MAX_ID_NAME 66!)
me = bpy.data.meshes.new("TestMesh")
me.from_pydata([(-1,-1,-1),(1,-1,-1),(1,1,-1),(-1,1,-1),(-1,-1,1),(1,-1,1),(1,1,1),(-1,1,1)], [],
               [(0,3,2,1),(4,5,6,7),(0,1,5,4),(2,3,7,6),(1,2,6,5),(3,0,4,7)])
obj = bpy.data.objects.new(long_name, me)
bpy.context.scene.collection.objects.link(obj)
mat = bpy.data.materials.new("TestMat")
obj.data.materials.append(mat)
bev = obj.modifiers.new("Bev", "BEVEL")
bev.width = 0.2

arm = bpy.data.armatures.new("TestArm")
arm_obj = bpy.data.objects.new("ArmObj", arm)
bpy.context.scene.collection.objects.link(arm_obj)
act = bpy.data.actions.new("TestAct")
act.use_fake_user = True

bpy.ops.wm.save_as_mainfile(filepath=out_path, compress=True)
print("BLENDER_JSON:" + json.dumps({
    "blender_version": bpy.app.version_string,
    "build_hash": bpy.app.build_hash.decode(),
    "long_name": obj.name,
    "material_name": mat.name,
    "armature_name": arm.name,
    "action_name": act.name,
}))
'''


def run():
    tmp_dir = tempfile.mkdtemp(prefix="w280_dna_", dir=str(ROOT / "tests"))
    try:
        blend_path = Path(tmp_dir) / "w280_live.blend"
        script_path = Path(tmp_dir) / "build_blend.py"
        script_path.write_text(BUILD_BLEND_SCRIPT, encoding="utf-8")
        env = os.environ.copy()
        env["PYTHONUTF8"] = "1"
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        env["TMP"] = str(ROOT / "tests")
        env["TEMP"] = str(ROOT / "tests")
        bl = subprocess.run(
            [str(BLENDER), "--background", "--factory-startup", "--python-exit-code", "1",
             "--python", str(script_path), "--", str(blend_path)],
            cwd=ROOT, env=env, capture_output=True, text=True, check=False,
        )
        line = next((l for l in bl.stdout.splitlines() if l.startswith("BLENDER_JSON:")), None)
        if bl.returncode != 0 or line is None or "Error: script failed" in bl.stderr:
            print(bl.stdout, bl.stderr, file=sys.stderr)
            sys.exit(1)
        ref = json.loads(line[len("BLENDER_JSON:"):])

        env["CARGO_NET_OFFLINE"] = "true"
        reg = ROOT / "target" / "cargo-home" / "registry"
        if reg.exists():
            env["CARGO_HOME"] = str(ROOT / "target" / "cargo-home")
        r = subprocess.run(
            ["cargo", "run", "--offline", "--target-dir", str(TARGET_DIR),
             "-p", "aether_dna", "--example", "w280_dna", "--quiet", "--", str(blend_path)],
            cwd=ROOT, env=env, capture_output=True, text=True, check=False,
        )
        if r.returncode != 0:
            print(r.stdout, r.stderr, file=sys.stderr)
            sys.exit(r.returncode)
        ae = json.loads(r.stdout.strip().splitlines()[-1])

        checks = []

        def check(cid, kind, ok, max_err=0.0, detail=None):
            checks.append({
                "id": cid,
                "kind": kind,
                "status": "PASS" if ok else "FAIL",
                "max_abs_error": float(max_err),
                "detail": detail or {},
            })

        hdr = ae["header"]
        check("dna.header.live_522_zstd", "live_blender_dna1",
              hdr["version"] == 502 and hdr["format_version"] == 1 and hdr["pointer_size"] == 8
              and hdr["little_endian"] is True and hdr["compressed"] == "zstd" and hdr["sdna_structs"] > 900,
              0.0, hdr)
        check("dna.id_name.blender5_258_no_truncation", "live_blender_dna1",
              hdr["id_name_size"] == 258 and ref["long_name"] in ae["object_names"],
              0.0, {"id_name_size": hdr["id_name_size"], "expected_len": len(ref["long_name"]), "objects": ae["object_names"]})

        required_fields = {
            "FileGlobal": ["filename", "curscene", "subversion"],
            "Scene": ["id", "camera", "world", "r"],
            "Object": ["id", "type", "data", "loc", "rot", "size", "modifiers"],
            "Mesh": ["id", "totvert", "totedge", "totpoly", "totloop", "attribute_storage"],
            "Material": ["id", "r", "g", "b", "metallic", "roughness"],
            "bArmature": ["id", "bonebase", "edbo"],
            "bAction": ["id", "layer_array"],
            "ModifierData": ["next", "prev", "type", "mode", "name"],
        }
        for sname, req in required_fields.items():
            entry = ae["structs"].get(sname)
            ok = entry is not None and entry["size"] > 0 and all(f in entry["fields"] for f in req)
            check(f"dna.struct.{sname}", "live_blender_dna1", ok, 0.0, entry or {"missing": True})

        check("dna.blocks.named_records", "live_blender_dna1",
              ref["material_name"] in ae["material_names"]
              and ref["armature_name"] in ae["armature_names"]
              and ref["action_name"] in ae["action_names"],
              0.0, {
                  "materials": ae["material_names"],
                  "armatures": ae["armature_names"],
                  "actions": ae["action_names"],
              })

        # Synthetic 32-bit BE & schema evolution checks
        l32 = ae["legacy_32be"]
        loc_err = max(abs(a - b) for a, b in zip(l32["parsed_loc"], [1.5, -2.5, 3.5]))
        check("dna.compat.legacy_32bit_be_parse", "synthetic_fixture",
              l32["pointer_size"] == 4 and l32["little_endian"] is False and l32["version"] == 279
              and l32["parsed_name"] == "Legacy1" and l32["parsed_data_ptr"] == 0x00A0B0C0 and loc_err == 0.0,
              loc_err, l32)

        ev = ae["evolved_64le"]
        ev_err = max(
            max(abs(a - b) for a, b in zip(ev["loc"], [1.5, -2.5, 3.5])),
            abs(ev["custom_w"] - 2.25),
        )
        rep = ev["report"]
        check("dna.compat.reconstruct_32be_to_64le_evolved", "synthetic_fixture",
              ev["name"] == "OBLegacy1" and ev["data_ptr"] == 0x00A0B0C0 and ev["type"] == 1
              and ev["added_v5"] == 0 and ev_err == 0.0
              and rep["zeroed_added_fields"] == 1 and rep["dropped_removed_fields"] == 1
              and rep["converted_pointers"] == 1 and rep["widened_fields"] == 3,
              ev_err, ev)

        for k, v in ae["guards"].items():
            check(f"dna.guard.{k}", "synthetic_fixture", v is True, 0.0)

        passed = sum(1 for c in checks if c["status"] == "PASS")
        failed = len(checks) - passed
        report = {
            "wave": "W280",
            "suite": "dna_sdna_compat_and_live_522",
            "blender_version": ref["blender_version"],
            "build_hash": ref["build_hash"],
            "passed": passed,
            "failed": failed,
            "total": len(checks),
            "max_abs_error": max((c["max_abs_error"] for c in checks if math.isfinite(c["max_abs_error"])), default=0.0),
            "checks": checks,
        }
        REPORT.write_text(json.dumps(report, indent=2), encoding="utf-8")
        print(f"W280 DNA parity: {passed}/{len(checks)} PASS, failed={failed}, max_abs_error={report['max_abs_error']:.3e}")
        for c in checks:
            if c["status"] != "PASS":
                print(f"  FAIL {c['id']}: {c['detail']}")
        sys.exit(0 if failed == 0 else 1)
    finally:
        shutil.rmtree(tmp_dir, ignore_errors=True)


if __name__ == "__main__":
    run()
