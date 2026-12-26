"""Wave 259 differential parity vs Blender 5.2.2 LTS:
Real Alembic Ogawa collection instancing (`isInstance=1` / `.instanceSource`).
"""
import json, os, subprocess, sys, tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"

def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w259_", dir=tmp_dir) as td:
        abc_path = os.path.join(td, "inst.abc")
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(f"""
import bpy
bpy.ops.wm.read_factory_settings(use_empty=True)
col = bpy.data.collections.new('Proto')
bpy.context.scene.collection.children.link(col)
bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0, 0, 0))
o = bpy.context.active_object
o.name = 'ProtoCube'
for c in list(o.users_collection):
    c.objects.unlink(o)
col.objects.link(o)
e1 = bpy.data.objects.new('Inst1', None)
e1.instance_type = 'COLLECTION'
e1.instance_collection = col
e1.location = (0, 0, 0)
e2 = bpy.data.objects.new('Inst2', None)
e2.instance_type = 'COLLECTION'
e2.instance_collection = col
e2.location = (4, 0, 0)
bpy.context.scene.collection.objects.link(e1)
bpy.context.scene.collection.objects.link(e2)
bpy.ops.wm.alembic_export(filepath={abc_path!r}, start=1, end=1, use_instancing=True, as_background_job=False)
""")
        subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps], check=True, capture_output=True)
        ae = subprocess.run(
            ["cargo", "run", "-p", "aether_io", "--example", "wave259_abc_instances", "--quiet", "--", abc_path],
            cwd=ROOT, check=True, capture_output=True, text=True,
        )
        data = json.loads(ae.stdout.strip())
        resolved = data["resolved"]
        tests = [
            {"name": "abc_instance_count_eq_2", "pass": data["instance_count"] == 2, "aether": data["instance_count"], "blender": 2},
            {"name": "abc_resolved_count_eq_2", "pass": len(resolved) == 2, "aether": len(resolved), "blender": 2},
            {"name": "abc_resolved_targets_protocube", "pass": len(resolved) == 2 and all(t == "/ProtoCube/Cube" for _, t in resolved), "aether": resolved, "blender": "/ProtoCube/Cube"},
        ]
        passed = sum(1 for t in tests if t["pass"])
        report = {
            "wave": 259,
            "blender_version": "5.2.2 LTS",
            "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
            "total": len(tests),
            "passed": passed,
            "failed": len(tests) - passed,
            "tests": tests,
        }
        out_p = os.path.join(ROOT, "mapping", "wave259_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if passed == len(tests) else 1)

if __name__ == "__main__":
    main()
