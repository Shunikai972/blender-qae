"""Wave 116 standalone template-free Blender 5.2.2 LTS `GreasePencil` v3 `.blend` verification.
"""
import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from live_blender import ROOT

BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
ENV = os.environ.copy()
ENV["CARGO_HOME"] = str(ROOT / "target/cargo-home")
ENV["TMP"] = ENV["TEMP"] = str(ROOT / "tests")
ENV["PYTHONDONTWRITEBYTECODE"] = "1"
ENV["PYTHONUTF8"] = "1"


def main():
    tmp = Path(tempfile.mkdtemp(prefix="w116_", dir=str(ROOT / "tests")))
    probe = tmp / "p116.py"
    try:
        subprocess.check_call(
            ["cargo", "run", "-p", "aether_dna", "--example", "scene116", "--quiet", "--", str(tmp)],
            cwd=str(ROOT), env=ENV,
        )
        checks = []
        exp_pts = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.5, 0.5], [0.0, 1.5, 0.5]]
        exp_rad = [0.05, 0.1, 0.08, 0.03]
        for fname in ("gp116_raw.blend", "gp116_zstd.blend"):
            bp = (tmp / fname).as_posix()
            probe.write_text(f"""
import bpy, json
bpy.ops.wm.open_mainfile(filepath='{bp}')
ob = bpy.data.objects['SketchObj']
gp = ob.data
ly = gp.layers[0]
fr = ly.frames[0]
st = fr.drawing.strokes[0]
pts = [list(p.position) for p in st.points]
rad = [float(p.radius) for p in st.points]
print('OUT:' + json.dumps({{
    'type': ob.type, 'layer': ly.name, 'frame': fr.frame_number,
    'points': pts, 'radii': rad,
}}))
""", encoding="utf-8")
            out = subprocess.check_output(
                [BLENDER, "--background", "--factory-startup", "--python", str(probe)],
                cwd=str(ROOT), text=True, stderr=subprocess.STDOUT,
            )
            lines = [l for l in out.splitlines() if l.startswith("OUT:")]
            if not lines:
                raise RuntimeError(f"Blender failed on {fname}:\n{out}")
            data = json.loads(lines[0][4:])
            perr = max(abs(a - b) for pa, pb in zip(data["points"], exp_pts) for a, b in zip(pa, pb))
            rerr = max(abs(a - b) for a, b in zip(data["radii"], exp_rad))
            ok = (
                data["type"] == "GREASEPENCIL"
                and data["layer"] == "InkLines"
                and data["frame"] == 1
                and perr < 1e-6
                and rerr < 1e-6
            )
            checks.append({"name": fname, "passed": ok, "max_pos_err": perr, "max_rad_err": rerr, **data})

        n_pass = sum(x["passed"] for x in checks)
        report = {
            "wave": 116,
            "blender_version": "5.2.2 LTS",
            "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
            "passed": n_pass,
            "failed": len(checks) - n_pass,
            "total": len(checks),
            "checks": checks,
        }
        (ROOT / "mapping/wave116_parity_report.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
        print(json.dumps(report, indent=2))
        assert n_pass == len(checks), report
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    main()
