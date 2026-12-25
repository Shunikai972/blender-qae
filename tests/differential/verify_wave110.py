"""Wave 110 standalone template-free Blender 5.2.2 LTS `.blend` verification:
1. Standalone `AnimData.drivers` (`DRIVER_TYPE_SUM`, zero Python!) driving `Driven.location.z`
   from `DriverSrc.location.x` (2.25 m -> verified live in Blender depsgraph + mutated dynamically!).
2. Standalone `bNodeTree` (`GeometryNodeTree`, `NTREE_GEOMETRY = 3`) attached via `NodesModifierData`
   (`NodeGroupInput -> GeometryNodeTransform(Translation=[0,0,1.5]) -> NodeGroupOutput`), verified
   by evaluating `GeoObj` via Blender's depsgraph (Z bounds shift `[-0.5, 0.5] -> [1.0, 2.0]`).
3. Both raw and Zstd `.blend` files re-saved by Blender and re-read by Rust `BlendFile::open`.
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
    tmp = Path(tempfile.mkdtemp(prefix="w110_", dir=str(ROOT / "tests")))
    probe = tmp / "probe110.py"
    try:
        subprocess.check_call(
            ["cargo", "run", "-p", "aether_dna", "--example", "scene110", "--quiet", "--", str(tmp)],
            cwd=str(ROOT), env=ENV,
        )
        checks = []
        for fname in ("ext110_raw.blend", "ext110_zstd.blend"):
            bp = (tmp / fname).as_posix()
            resaved = (tmp / f"resaved_{fname}").as_posix()
            probe.write_text(f"""
import bpy, json
bpy.ops.wm.open_mainfile(filepath='{bp}')
deps = bpy.context.evaluated_depsgraph_get()
src = bpy.data.objects['DriverSrc']
drv_obj = bpy.data.objects['Driven']
geo_obj = bpy.data.objects['GeoObj']

# 1. Check live animated driver evaluation across standalone Action frames 1 -> 25
bpy.context.scene.frame_set(1)
deps = bpy.context.evaluated_depsgraph_get()
drv_eval1 = drv_obj.evaluated_get(deps).location.z
bpy.context.scene.frame_set(25)
deps = bpy.context.evaluated_depsgraph_get()
drv_eval2 = drv_obj.evaluated_get(deps).location.z
d0 = drv_obj.animation_data.drivers[0]

# 2. Check standalone GeometryNodeTree evaluation on GeoObj
mod = geo_obj.modifiers['GeoNodes']
ng = mod.node_group
geo_ev = geo_obj.evaluated_get(deps).to_mesh()
zs = [v.co.z for v in geo_ev.vertices]
z_min, z_max = min(zs), max(zs)
geo_obj.evaluated_get(deps).to_mesh_clear()

bpy.ops.wm.save_as_mainfile(filepath='{resaved}')
print('OUT:' + json.dumps({{
    'driver_type': drv_obj.animation_data.drivers[0].driver.type,
    'drv_eval1': drv_eval1,
    'drv_eval2': drv_eval2,
    'drv_valid': d0.driver.is_valid,
    'drv_src_eval': src.evaluated_get(deps).location.x,
    'drv_obj_loc': list(drv_obj.location),
    'drv_mat_z': drv_obj.evaluated_get(deps).matrix_world.translation.z,
    'ng_type': ng.bl_idname,
    'ng_nodes': [n.bl_idname for n in ng.nodes],
    'ng_links': len(ng.links),
    'geo_z_min': z_min,
    'geo_z_max': z_max,
}}))
""", encoding="utf-8")
            out = subprocess.check_output(
                [BLENDER, "--background", "--factory-startup", "--python", str(probe)],
                cwd=str(ROOT), text=True, stderr=subprocess.STDOUT,
            )
            lines = [l for l in out.splitlines() if l.startswith("OUT:")]
            if not lines:
                raise RuntimeError(f"Blender failed on {fname}:\n{out}")
            line = lines[0]
            data = json.loads(line[4:])
            # Re-read Blender-resaved file with Rust!
            subprocess.check_call(
                ["cargo", "run", "-p", "aether_dna", "--example", "scene110", "--quiet", "--", str(tmp), resaved],
                cwd=str(ROOT), env=ENV,
            )
            ok = (
                data["driver_type"] == "SUM"
                and abs(data["drv_eval1"] - 2.25) < 1e-4
                and abs(data["drv_eval2"] - 4.0) < 1e-4
                and data["ng_type"] == "GeometryNodeTree"
                and data["ng_links"] == 2
                and abs(data["geo_z_min"] - 1.0) < 1e-4
                and abs(data["geo_z_max"] - 2.0) < 1e-4
            )
            checks.append({"name": fname, "passed": ok, **data})

        n_pass = sum(x["passed"] for x in checks)
        report = {
            "wave": 110,
            "blender_version": "5.2.2 LTS",
            "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
            "passed": n_pass,
            "failed": len(checks) - n_pass,
            "total": len(checks),
            "checks": checks,
        }
        (ROOT / "mapping/wave110_parity_report.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
        print(json.dumps(report, indent=2))
        assert n_pass == len(checks), report
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    main()
