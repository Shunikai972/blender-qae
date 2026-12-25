"""Wave 141 differential check: standalone World, Curve, and MetaBall .blend v5 (raw & Zstd) opened live by Blender 5.2.2 LTS."""
import json
import os
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"

PROBE = r"""
import bpy, json
w = bpy.context.scene.world
cu = bpy.data.objects["PathCurve"].data
mb = bpy.data.objects["Slime"].data
sp = cu.splines[0]
print("W141_BL:" + json.dumps({
    "world_name": w.name if w else None,
    "world_color": list(w.color) if w else None,
    "curve_cyclic": bool(sp.use_cyclic_u),
    "curve_points": [list(p.co[:3]) for p in sp.points],
    "curve_radii": [float(p.radius) for p in sp.points],
    "curve_loc": list(bpy.data.objects["PathCurve"].location),
    "meta_thresh": float(mb.threshold),
    "meta_elems": [{"co": list(e.co), "radius": float(e.radius), "stiffness": float(e.stiffness)} for e in mb.elements],
    "meta_loc": list(bpy.data.objects["Slime"].location),
}))
"""

def max_diff(a, b):
    return max(abs(x - y) for x, y in zip(a, b))

def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w141_", dir=tmp_dir) as td:
        subprocess.run(["cargo", "run", "-p", "aether_dna", "--example", "scene141", "--quiet", "--", td],
                       cwd=ROOT, check=True)
        py = os.path.join(td, "probe.py")
        open(py, "w", encoding="utf-8").write(PROBE)
        checks = []
        for variant in ("ext141_raw.blend", "ext141_zstd.blend"):
            bp = os.path.join(td, variant)
            r = subprocess.run([BLENDER, "--background", "--factory-startup", bp, "--python", py],
                               check=True, capture_output=True, text=True)
            line = [l for l in r.stdout.splitlines() if l.startswith("W141_BL:")][-1]
            d = json.loads(line.split("W141_BL:", 1)[1])
            ok = (
                d["world_name"] == "AetherWorld"
                and max_diff(d["world_color"], [0.15, 0.35, 0.75]) < 1e-6
                and d["curve_cyclic"] is True
                and max_diff(d["curve_points"][1], [1.0, 0.5, 0.25]) < 1e-6
                and max_diff(d["curve_radii"], [1.0, 0.5, 0.25]) < 1e-6
                and max_diff(d["curve_loc"], [0.0, 1.0, 2.0]) < 1e-6
                and abs(d["meta_thresh"] - 0.45) < 1e-6
                and len(d["meta_elems"]) == 2
                and abs(d["meta_elems"][0]["radius"] - 1.5) < 1e-6
                and max_diff(d["meta_elems"][1]["co"], [1.0, 0.0, 0.5]) < 1e-6
                and max_diff(d["meta_loc"], [-2.0, 0.0, 0.0]) < 1e-6
            )
            checks.append({"name": f"standalone_world_curve_metaball_{variant}", "passed": ok, "observed": d})
        passed = sum(1 for c in checks if c["passed"])
        report = {"wave": 141, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed, "failed": len(checks) - passed, "checks": checks}
        out = os.path.join(ROOT, "mapping", "wave141_parity_report.json")
        with open(out, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if passed == len(checks) else 1)

if __name__ == "__main__":
    main()
