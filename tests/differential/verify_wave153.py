"""Wave 153 live differential verification:
1) wm.collection_export_all (.obj) re-imported into Blender 5.2.2 LTS (exact vertex/face count & world bounds)
2) wm.grease_pencil_export_svg (.svg) polyline count & interpolated frame-3 coordinates
3) sequencer.export_subtitles (.srt) valid SRT timestamps and cue text.
"""
import json
import os
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"


def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w153_", dir=tmp_dir) as td:
        rel_dir = os.path.relpath(td, ROOT).replace("\\", "/")
        rs = subprocess.run(
            ["cargo", "run", "-p", "aether_mcp", "--example", "wave153_exports", "--quiet", "--", rel_dir],
            cwd=ROOT, check=True, capture_output=True, text=True,
        )
        obj_p = os.path.join(td, "TestBox.obj")
        svg_p = os.path.join(td, "gp.svg")
        srt_p = os.path.join(td, "subs.srt")

        ps = os.path.join(td, "check.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(rf"""
import bpy, json
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.wm.obj_import(filepath=r"{obj_p}", forward_axis='Y', up_axis='Z')
m = [o for o in bpy.data.objects if o.type == 'MESH'][0]
vs = [m.matrix_world @ v.co for v in m.data.vertices]
mn = [min(v[i] for v in vs) for i in range(3)]
mx = [max(v[i] for v in vs) for i in range(3)]
print("BLENDER_OBJ:", json.dumps({{"verts": len(m.data.vertices), "faces": len(m.data.polygons), "min": mn, "max": mx}}))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BLENDER_OBJ:")][0]
        bl_data = json.loads(bl_line.split("BLENDER_OBJ:", 1)[1].strip())
        # Box [2,3,4] centered at [1,-2,0.5] => min [0,-3.5,-1.5], max [2,-0.5,2.5]
        err = max(
            max(abs(bl_data["min"][i] - [0.0, -3.5, -1.5][i]) for i in range(3)),
            max(abs(bl_data["max"][i] - [2.0, -0.5, 2.5][i]) for i in range(3)),
        )
        c_obj = bl_data["verts"] == 8 and bl_data["faces"] == 6 and err < 1e-5

        svg_txt = open(svg_p, encoding="utf-8").read()
        c_svg = svg_txt.count("<polyline") == 5 and "0.0000,-2.0000 1.0000,-4.0000" in svg_txt

        srt_txt = open(srt_p, encoding="utf-8").read()
        c_srt = "00:00:00,042 --> 00:00:01,042" in srt_txt and "Hello" in srt_txt

        checks = [
            {"name": "wm_collection_export_all_obj_blender522", "passed": c_obj, "max_err": err, "observed": bl_data},
            {"name": "wm_grease_pencil_export_svg_interpolated_seq", "passed": c_svg, "polylines": svg_txt.count("<polyline")},
            {"name": "sequencer_export_subtitles_srt", "passed": c_srt, "observed": srt_txt.strip()},
        ]
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {
            "wave": 153,
            "blender": "5.2.2 LTS d13f752e3b9c",
            "passed": passed,
            "failed": failed,
            "checks": checks,
        }
        out_p = os.path.join(ROOT, "mapping", "wave153_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
