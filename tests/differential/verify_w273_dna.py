"""W273 differential parity verifier for `dna.sdna`: standalone template-free Blender 5.2.2 LTS
`.blend` (multi-object, parent/child hierarchy, modifiers, named collection, raw + Zstd)
opened by real Blender 5.2.2 LTS + live DNA1 struct layout comparison.
"""
import json
import os
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
EXPECTED_HASH = "d13f752e3b9c"
TARGET_DIR = ROOT / "target/sub_io_rig"

GEN_REF_SCRIPT = r"""
import bpy, pathlib
assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"
D = pathlib.Path(__file__).parent
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.wm.save_as_mainfile(filepath=str(D / "live_ref.blend"), compress=False)
"""

VERIFY_SCRIPT = r"""
import bpy, json, pathlib
assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"
D = pathlib.Path(__file__).parent

def inspect(path):
    bpy.ops.wm.open_mainfile(filepath=str(path))
    p = bpy.data.objects["ParentObj"]
    c = bpy.data.objects["ChildObj"]
    return {
        "fps": int(bpy.context.scene.render.fps),
        "collections": sorted(col.name for col in bpy.data.collections),
        "props_col_objs": sorted(o.name for o in bpy.data.collections["PropsCol"].objects),
        "parent_loc": [float(x) for x in p.location],
        "child_parent": c.parent.name if c.parent else None,
        "child_world_loc": [float(x) for x in c.matrix_world.translation],
        "parent_mods": [(m.name, m.type, float(m.width), int(m.segments)) for m in p.modifiers],
        "child_mods": [(m.name, m.type, int(m.levels), int(m.render_levels)) for m in c.modifiers],
        "parent_verts": len(p.data.vertices),
        "child_verts": len(c.data.vertices),
        "parent_mats": [m.name for m in p.data.materials if m],
    }

(D / "verify.json").write_text(json.dumps({
    "raw": inspect(D / "ae_raw.blend"),
    "zstd": inspect(D / "ae_zstd.blend"),
}), encoding="utf-8")
"""


def main():
    env = dict(os.environ, CARGO_NET_OFFLINE="true", TMP=str(ROOT / "tests"), TEMP=str(ROOT / "tests"))
    if (ROOT / "target/cargo-home/registry").exists():
        env["CARGO_HOME"] = str(ROOT / "target/cargo-home")
    with tempfile.TemporaryDirectory(dir=ROOT / "tests", prefix="w273_dna_") as td:
        d = Path(td)
        p1 = d / "gen_ref.py"
        p1.write_text(GEN_REF_SCRIPT, encoding="utf-8")
        subprocess.run(
            [str(BLENDER), "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(p1)],
            env=dict(os.environ, TEMP=str(d), TMP=str(d)), cwd=ROOT, check=True,
        )
        proc = subprocess.run(
            ["cargo", "run", "--offline", "--quiet", "--target-dir", str(TARGET_DIR),
             "-p", "aether_dna", "--example", "w273_dna", "--",
             str(d / "ae_raw.blend"), str(d / "ae_zstd.blend"), str(d / "live_ref.blend")],
            capture_output=True, text=True, encoding="utf-8", cwd=ROOT, env=env, check=True,
        )
        rust = json.loads(proc.stdout)
        p2 = d / "verify.py"
        p2.write_text(VERIFY_SCRIPT, encoding="utf-8")
        subprocess.run(
            [str(BLENDER), "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(p2)],
            env=dict(os.environ, TEMP=str(d), TMP=str(d)), cwd=ROOT, check=True,
        )
        ver = json.loads((d / "verify.json").read_text(encoding="utf-8"))

    cases = {}
    for variant in ["raw", "zstd"]:
        v = ver[variant]
        cases[f"dna.{variant}.fps"] = {"pass": v["fps"] == 30, "got": v["fps"]}
        cases[f"dna.{variant}.collection"] = {"pass": v["props_col_objs"] == ["ChildObj", "ParentObj"], "got": v["props_col_objs"]}
        cases[f"dna.{variant}.hierarchy"] = {
            "pass": v["child_parent"] == "ParentObj" and v["child_world_loc"] == [1.0, 2.0, 5.5],
            "got": {"parent": v["child_parent"], "world_loc": v["child_world_loc"]},
        }
        cases[f"dna.{variant}.parent_bevel_mod"] = {
            "pass": len(v["parent_mods"]) == 1 and v["parent_mods"][0][1] == "BEVEL"
                    and abs(v["parent_mods"][0][2] - 0.15) < 1e-6 and v["parent_mods"][0][3] == 2,
            "got": v["parent_mods"],
        }
        cases[f"dna.{variant}.child_subsurf_mod"] = {
            "pass": len(v["child_mods"]) == 1 and v["child_mods"][0][1] == "SUBSURF"
                    and v["child_mods"][0][2] == 1 and v["child_mods"][0][3] == 2,
            "got": v["child_mods"],
        }
        cases[f"dna.{variant}.mats"] = {"pass": v["parent_mats"] == ["RedMat"], "got": v["parent_mats"]}
        cases[f"dna.{variant}.verts"] = {"pass": v["parent_verts"] == 8 and v["child_verts"] == 8}
    cases["dna.zstd_header"] = {"pass": rust["zstd_compressed"] == "zstd", "got": rust["zstd_compressed"]}
    cases["dna.live_sdna_layout_exact"] = {
        "pass": len(rust["key_struct_layout_diffs"]) == 0,
        "diffs": rust["key_struct_layout_diffs"],
        "live_structs": rust["live_sdna_structs"],
        "embedded_structs": rust["embedded_sdna_structs"],
    }

    passed = sum(int(x["pass"]) for x in cases.values())
    failed = len(cases) - passed
    report = {
        "tranche": "W273",
        "feature": "dna.sdna",
        "blender": "5.2.2 LTS",
        "hash": EXPECTED_HASH,
        "passed": passed,
        "failed": failed,
        "cases": cases,
    }
    (ROOT / "mapping/w273_dna_parity_report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    fails = [k for k, v in cases.items() if not v["pass"]]
    print(f"w273_dna: {passed}/{len(cases)} PASS, {failed} FAIL {fails}")
    for k in fails:
        print(f"  FAIL {k}: {cases[k]}")
    raise SystemExit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
