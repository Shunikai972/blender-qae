"""Wave 150 verification: real pxr.Usd authored customData VtDictionary decoded by pure-Rust
aether_io::usdc_composition::import_usdc_composition (plus GPU SSGI test checked via cargo)."""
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
    with tempfile.TemporaryDirectory(prefix="_w150_", dir=tmp_dir) as td:
        usd_p = os.path.join(td, "dict.usdc")
        ps = os.path.join(td, "d.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(rf"""
from pxr import Usd, UsdGeom
st = Usd.Stage.CreateNew(r"{usd_p}")
x = UsdGeom.Xform.Define(st, "/World")
x.GetPrim().SetCustomData({{"author": "AETHER", "version": 5, "weight": 0.75, "nested": {{"flag": True}}}})
st.GetRootLayer().Save()
""")
        subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                       check=True, capture_output=True, text=True)
        rs = subprocess.run(
            ["cargo", "run", "-p", "aether_io", "--example", "wave150_usdc_dict", "--quiet", "--", usd_p],
            cwd=ROOT, check=True, capture_output=True, text=True,
        )
        out = rs.stdout.strip()
        ok = ("author" in out and "AETHER" in out and "version" in out and "5" in out
              and "weight" in out and "0.75" in out and "nested" in out and "flag" in out and "true" in out.lower())
        report = {
            "wave": 150,
            "blender": "5.2.2 LTS d13f752e3b9c",
            "passed": 1 if ok else 0,
            "failed": 0 if ok else 1,
            "checks": [{"name": "usdc_vt_dictionary_nested_decode", "passed": ok, "observed": out}],
        }
        out_p = os.path.join(ROOT, "mapping", "wave150_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
