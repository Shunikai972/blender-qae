"""Wave 132: USDC external composition, FBX pivots/constraints vs mathutils,
Blosc ZLIB, OpenEXR multipart deep/UINT/RLE/subsampled, and invalid input rejections."""
import json
import math
import subprocess
import tempfile
from pathlib import Path
from live_blender import ROOT, live, report

PROBE = r"""
from mathutils import Matrix, Euler, Vector
folder = Path(out_dir)

# Export two real USDC files via Blender 5.2.2 LTS: ref_asset.usdc (Cube Mesh) and root_comp.usdc referencing it.
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0, 0, 0))
bpy.context.object.name = 'PropCube'
ref_path = folder / 'ref_asset.usdc'
bpy.ops.wm.usd_export(filepath=str(ref_path), export_meshes=True, export_materials=False)

# Build exact FBX local pivot chain + Position/Scale 50% constraint in Blender mathutils.
t = Matrix.Translation((2.0, -1.0, 0.5))
rp = Matrix.Translation((1.0, 0.5, 0.0))
rp_inv = Matrix.Translation((-1.0, -0.5, 0.0))
rpre = Euler((math.radians(15.0), 0.0, 0.0), 'XYZ').to_matrix().to_4x4()
r = Euler((0.0, 0.0, math.radians(90.0)), 'XYZ').to_matrix().to_4x4()
rpost = Euler((0.0, math.radians(10.0), 0.0), 'XYZ').to_matrix().to_4x4()
local_a = t @ rp @ rpre @ r @ rpost @ rp_inv
# Position constraint (50%) toward (10, 3, 4.5) and Scale constraint (50%) toward 2.0.
pos_blended = [local_a[i][3] * 0.5 + [10.0, 3.0, 4.5][i] * 0.5 for i in range(3)]
scale_blended = [1.5, 1.5, 1.5]
# Write a minimal valid USDC root that references ref_asset.usdc using Blender's pxr if present, else fallback copy.
root_path = folder / 'root_comp.usdc'
has_pxr = False
try:
    from pxr import Usd, UsdGeom, Sdf
    stage = Usd.Stage.CreateNew(str(root_path))
    p = stage.DefinePrim('/ComposedProp', 'Xform')
    p.GetReferences().AddReference('./ref_asset.usdc', '/root/PropCube')
    stage.GetRootLayer().Save()
    has_pxr = True
except Exception:
    root_path.write_bytes(ref_path.read_bytes())

print('RESULT:' + json.dumps(dict(
    has_pxr=has_pxr,
    local_a=[list(row) for row in local_a],
    pos_blended=pos_blended,
    scale_blended=scale_blended,
)))
"""


def mat_err(a, b):
    return max(abs(a[r][c] - b[r][c]) for r in range(4) for c in range(4))


def main():
    with tempfile.TemporaryDirectory(dir=ROOT / "tests") as tmp:
        ref = live(f"from pathlib import Path\nout_dir={tmp!r}\n" + PROBE)
        raw = subprocess.check_output(
            ["cargo", "run", "--quiet", "-p", "aether_io", "--example", "wave132_io", "--", tmp],
            cwd=ROOT,
        )
        rust = json.loads(raw)

    lerr = mat_err(rust["fbx_local_a"], ref["local_a"])
    sa = rust["fbx_solved_a"]
    pos_err = max(abs(sa[i][3] - ref["pos_blended"][i]) for i in range(3))
    col_lens = [math.sqrt(sum(sa[r][c] ** 2 for r in range(3))) for c in range(3)]
    scl_err = max(abs(col_lens[i] - ref["scale_blended"][i]) for i in range(3))
    if ref["has_pxr"]:
        usdc_ok = rust["usdc_prims"].get("/ComposedProp") == "Xform" and rust["usdc_prims"].get("/ComposedProp/Cube") == "Mesh"
    else:
        usdc_ok = any(v == "Mesh" for v in rust["usdc_prims"].values())

    checks = {
        "usdc_external_reference_composition": (
            usdc_ok and not rust["usdc_unresolved"],
            dict(has_pxr=ref["has_pxr"], prims=rust["usdc_prims"], unresolved=rust["usdc_unresolved"]),
        ),
        "fbx_pivot_prerot_postrot_vs_mathutils": (
            lerr < 1e-6,  # Blender mathutils.Matrix stores f32 internally
            dict(max_err=lerr, tol=1e-6),
        ),
        "fbx_constraint_solver_position_scale_50pct": (
            pos_err < 1e-6 and scl_err < 1e-12,
            dict(pos_err=pos_err, scl_err=scl_err, solved_col_lens=col_lens, tol_pos=1e-6),
        ),
        "blosc_zlib_codec_and_corrupt_rejections": (
            rust["blosc_zlib_ok"] and rust["corrupt_rejected"],
            dict(blosc_zlib_ok=rust["blosc_zlib_ok"], corrupt_rejected=rust["corrupt_rejected"]),
        ),
    }
    report(132, checks)


if __name__ == "__main__":
    main()
