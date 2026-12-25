"""Wave 101 standalone template-free .blend round-trip vs Blender 5.2.2 LTS:
Verifies Material ShaderNodeTree (Principled BSDF -> Output), Object Constraint
(LIMIT_LOCATION clamped live), bPose/bPoseChannel (Root loc & Arm rot), and
NlaTrack/NlaStrip (referencing layered Action) in raw & Zstd .blend files.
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
out_json, resave = sys.argv[sys.argv.index('--') + 1:]
sc = bpy.context.scene
sc.frame_set(1)
deps = bpy.context.evaluated_depsgraph_get()
hero = bpy.data.objects['Hero']
hero_ev = hero.evaluated_get(deps)
mat = bpy.data.materials['PbrGold']
nodes = sorted(n.bl_idname for n in mat.node_tree.nodes) if mat.node_tree else []
links = [(l.from_node.bl_idname, l.to_node.bl_idname) for l in mat.node_tree.links] if mat.node_tree else []
bsdf = mat.node_tree.nodes.get('Principled BSDF') if mat.node_tree else None
rig = bpy.data.objects['Rig101']
pb_root = rig.pose.bones['Root'] if rig.pose and 'Root' in rig.pose.bones else None
pb_arm = rig.pose.bones['Arm'] if rig.pose and 'Arm' in rig.pose.bones else None
csts = [(c.name, c.type, c.use_min_z, round(c.min_z, 4), c.use_max_x, round(c.max_x, 4)) for c in hero.constraints]
nla = []
if hero.animation_data:
    for tr in hero.animation_data.nla_tracks:
        nla.append({'track': tr.name, 'strips': [(s.name, s.action.name if s.action else None, round(s.influence, 4)) for s in tr.strips]})
bpy.ops.wm.save_as_mainfile(filepath=resave)
open(out_json, 'w', encoding='utf-8').write(json.dumps({
    'mat_nodes': nodes,
    'mat_links': links,
    'bsdf_metallic': round(bsdf.inputs['Metallic'].default_value, 4) if bsdf else None,
    'bsdf_roughness': round(bsdf.inputs['Roughness'].default_value, 4) if bsdf else None,
    'hero_eval_z': round(hero_ev.matrix_world.translation.z, 4),
    'constraints': csts,
    'pose_root_loc_y': round(pb_root.location.y, 4) if pb_root else None,
    'pose_arm_rot_x': round(pb_arm.rotation_euler.x, 4) if pb_arm else None,
    'nla': nla,
}))
"""


def main():
    tmp = Path(tempfile.mkdtemp(prefix="w101_", dir=str(ROOT / "tests")))
    probe_py = tmp / "probe.py"
    try:
        probe_py.write_text(PROBE, encoding="utf-8")
        subprocess.run(["cargo", "run", "-p", "aether_dna", "--example", "scene101", "--quiet", "--", str(tmp)], cwd=str(ROOT), env=ENV, check=True)
        checks = []
        for idx, fname in enumerate(("ext101_raw.blend", "ext101_zstd.blend")):
            in_b = tmp / fname
            out_j = tmp / f"out_{idx}.json"
            resave = tmp / f"rr_{idx}.blend"
            subprocess.run([BLENDER, "--background", "--factory-startup", str(in_b), "--python", str(probe_py), "--", str(out_j), str(resave)], check=True, capture_output=True, text=True)
            d = json.loads(out_j.read_text(encoding="utf-8"))
            ok_nt = (
                d["mat_nodes"] == ["ShaderNodeBsdfPrincipled", "ShaderNodeOutputMaterial"]
                and d["mat_links"] == [["ShaderNodeBsdfPrincipled", "ShaderNodeOutputMaterial"]]
                and d["bsdf_metallic"] == 0.85 and d["bsdf_roughness"] == 0.3
            )
            ok_cst = (len(d["constraints"]) == 1 and d["constraints"][0][1] == "LIMIT_LOCATION" and abs(d["hero_eval_z"] - 0.5) < 1e-4)
            ok_pose = (d["pose_root_loc_y"] == 0.5 and d["pose_arm_rot_x"] == 0.25)
            ok_nla = (len(d["nla"]) == 1 and d["nla"][0]["track"] == "BaseTrack" and d["nla"][0]["strips"][0][1] == "SlideX")
            r_rr = subprocess.run(["cargo", "run", "-p", "aether_dna", "--example", "scene101", "--quiet", "--", str(tmp), str(resave)], cwd=str(ROOT), env=ENV, capture_output=True, text=True)
            ok_rr = r_rr.returncode == 0
            checks.append({
                "name": f"standalone_ext101_{fname}",
                "passed": ok_nt and ok_cst and ok_pose and ok_nla and ok_rr,
                "flags": {"nodetree": ok_nt, "constraint": ok_cst, "pose": ok_pose, "nla": ok_nla, "rust_reread": ok_rr},
                "observed": d,
            })
        n_pass = sum(c["passed"] for c in checks)
        report = {
            "wave": 101,
            "blender_version": "5.2.2 LTS",
            "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
            "passed": n_pass,
            "failed": len(checks) - n_pass,
            "total": len(checks),
            "checks": checks,
        }
        (ROOT / "mapping/wave101_parity_report.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
        print(json.dumps({"passed": n_pass, "total": len(checks), "flags": [c["flags"] for c in checks]}, indent=2))
        assert n_pass == len(checks), report
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    main()
