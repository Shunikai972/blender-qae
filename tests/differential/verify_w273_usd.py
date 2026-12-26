"""W273 differential parity verifier against real Blender 5.2.2 LTS `pxr` (OpenUSD):
  - `usd.comp.variant`: nested variantSets, payload (loaded & unloaded), inheritPaths,
    specializes, active=false pruning (LIVRPS ordering)
  - `usd.skel.remap`: geomBindTransform, permuted mesh skel:joints, elementSize=2 skinning
  - `usd.skel.inbetween`: sparse BlendShape pointIndices + inbetweens:<name> weight curves
"""
import json
import math
import os
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
EXPECTED_HASH = "d13f752e3b9c"
TARGET_DIR = ROOT / "target/sub_io_rig"

BLENDER_SCRIPT = r"""
from pxr import Usd, UsdGeom, UsdSkel, Sdf, Vt, Gf
import bpy, json, pathlib
assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"
D = pathlib.Path(__file__).parent

# --- 1. LIVRPS composition fixture ---
pay_p = D / "pay.usdc"
pst = Usd.Stage.CreateNew(str(pay_p))
pa = pst.DefinePrim("/Asset", "Xform")
pa.CreateAttribute("pay_only", Sdf.ValueTypeNames.Int).Set(55)
pa.CreateAttribute("from_spec_or_pay", Sdf.ValueTypeNames.Int).Set(66)
pst.SetDefaultPrim(pa)
pst.GetRootLayer().Save()

root_p = D / "livrps.usdc"
st = Usd.Stage.CreateNew(str(root_p))
v = st.DefinePrim("/V", "Xform")
vs1 = v.GetVariantSets().AddVariantSet("color")
vs1.AddVariant("blue"); vs1.AddVariant("red")
vs1.SetVariantSelection("blue")
with vs1.GetVariantEditContext():
    v.CreateAttribute("choice", Sdf.ValueTypeNames.Int).Set(1)
    vs2 = v.GetVariantSets().AddVariantSet("shade")
    vs2.AddVariant("dark"); vs2.AddVariant("light")
    vs2.SetVariantSelection("dark")
    with vs2.GetVariantEditContext():
        v.CreateAttribute("nested_val", Sdf.ValueTypeNames.Double).Set(0.25)
vs1.SetVariantSelection("red")
with vs1.GetVariantEditContext():
    v.CreateAttribute("choice", Sdf.ValueTypeNames.Int).Set(2)
vs1.SetVariantSelection("blue")

cls = st.CreateClassPrim("/_cls")
cls.CreateAttribute("from_cls", Sdf.ValueTypeNames.Int).Set(11)
cls.CreateAttribute("local_wins", Sdf.ValueTypeNames.Int).Set(22)
spec = st.CreateClassPrim("/_spec")
spec.CreateAttribute("from_spec", Sdf.ValueTypeNames.Int).Set(33)
spec.CreateAttribute("from_cls", Sdf.ValueTypeNames.Int).Set(44)
spec.CreateAttribute("from_spec_or_pay", Sdf.ValueTypeNames.Int).Set(77)

t = st.DefinePrim("/Target", "Xform")
t.GetInherits().AddInherit("/_cls")
t.GetSpecializes().AddSpecialize("/_spec")
t.GetPayloads().AddPayload(Sdf.Payload("pay.usdc", "/Asset"))
t.CreateAttribute("local_wins", Sdf.ValueTypeNames.Int).Set(99)

dead = st.DefinePrim("/Dead", "Xform")
dead.CreateAttribute("hidden", Sdf.ValueTypeNames.Int).Set(7)
dead.SetActive(False)
st.GetRootLayer().Save()

def dump_defaults(stage):
    out = {}
    for pr in stage.Traverse():
        if pr.GetPath().pathString.startswith("/_"):
            continue
        for a in pr.GetAttributes():
            if a.HasAuthoredValue():
                val = a.Get()
                if isinstance(val, (bool, int, float, str)):
                    out[a.GetPath().pathString] = val
    return out

st_loaded = Usd.Stage.Open(str(root_p), Usd.Stage.LoadAll)
st_unloaded = Usd.Stage.Open(str(root_p), Usd.Stage.LoadNone)
(D / "livrps_ref.json").write_text(json.dumps({
    "loaded": dump_defaults(st_loaded),
    "unloaded": dump_defaults(st_unloaded),
}), encoding="utf-8")

# --- 2. UsdSkel remap + geomBindTransform + sparse BlendShape inbetweens ---
sk_p = D / "skel.usdc"
ss = Usd.Stage.CreateNew(str(sk_p))
root = UsdSkel.Root.Define(ss, "/Root")
skel = UsdSkel.Skeleton.Define(ss, "/Root/Skel")
skel_joints = ["A", "B", "C"]
skel.CreateJointsAttr(Vt.TokenArray(skel_joints))
m_a = Gf.Matrix4d(1.0)
m_b = Gf.Matrix4d(1.0); m_b.SetTranslateOnly(Gf.Vec3d(0.0, 2.0, 0.0))
m_c = Gf.Matrix4d(1.0); m_c.SetTranslateOnly(Gf.Vec3d(0.0, 5.0, 0.0))
skel.CreateBindTransformsAttr(Vt.Matrix4dArray([m_a, m_b, m_c]))
skel.CreateRestTransformsAttr(Vt.Matrix4dArray([m_a, m_b, m_c]))

mesh = UsdGeom.Mesh.Define(ss, "/Root/M")
rest_verts = [(0.0, 0.0, 0.0), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (1.0, 1.0, 0.0)]
mesh.CreatePointsAttr(Vt.Vec3fArray([Gf.Vec3f(*v) for v in rest_verts]))
mesh.CreateFaceVertexCountsAttr(Vt.IntArray([4]))
mesh.CreateFaceVertexIndicesAttr(Vt.IntArray([0, 1, 2, 3]))
bapi = UsdSkel.BindingAPI.Apply(mesh.GetPrim())
bapi.CreateSkeletonRel().AddTarget(skel.GetPath())
# Permuted subset of skeleton joints!
bapi.CreateJointsAttr(Vt.TokenArray(["C", "B"]))
gb = Gf.Matrix4d(1.0); gb.SetTranslateOnly(Gf.Vec3d(0.5, 0.0, 0.0))
bapi.CreateGeomBindTransformAttr(gb)
ji = bapi.CreateJointIndicesPrimvar(False, 2)
ji.Set(Vt.IntArray([0, 1,  0, 1,  1, 0,  0, 1]))
jw = bapi.CreateJointWeightsPrimvar(False, 2)
jw.Set(Vt.FloatArray([0.25, 0.75,  1.0, 0.0,  0.5, 0.5,  0.6, 0.4]))

bs = UsdSkel.BlendShape.Define(ss, "/Root/BS")
bs.CreatePointIndicesAttr(Vt.IntArray([1, 3]))
bs.CreateOffsetsAttr(Vt.Vec3fArray([Gf.Vec3f(0.0, 1.0, 4.0), Gf.Vec3f(2.0, 0.0, 0.0)]))
ib = bs.CreateInbetween("half")
ib.SetWeight(0.5)
ib.SetOffsets(Vt.Vec3fArray([Gf.Vec3f(0.0, 2.0, 0.0), Gf.Vec3f(0.5, 0.0, 0.0)]))
bapi.CreateBlendShapesAttr(Vt.TokenArray(["BS"]))
bapi.CreateBlendShapeTargetsRel().AddTarget(bs.GetPath())
ss.GetRootLayer().Save()

# Reference skinning via PXR row-vector math (exact OpenUSD UsdSkelSkinPoints formula)
anim_joints = ["B", "C"]
w_b = Gf.Matrix4d(Gf.Rotation(Gf.Vec3d(0, 0, 1), 90.0), Gf.Vec3d(1.0, 2.0, 0.0))
w_c = Gf.Matrix4d(1.0); w_c.SetTranslateOnly(Gf.Vec3d(0.0, 5.0, 3.0))
anim_world = [w_b, w_c]
skel_map = {n: i for i, n in enumerate(skel_joints)}
anim_map = {n: i for i, n in enumerate(anim_joints)}
bind_arr = [m_a, m_b, m_c]
skin_mats = []
for jn in ["C", "B"]:
    si = skel_map[jn]
    ai = anim_map[jn]
    skin_mats.append(gb * bind_arr[si].GetInverse() * anim_world[ai])
jidx = [0, 1,  0, 1,  1, 0,  0, 1]
jwts = [0.25, 0.75,  1.0, 0.0,  0.5, 0.5,  0.6, 0.4]
ref_skinned = []
for vi, p in enumerate(rest_verts):
    acc = Gf.Vec3d(0.0)
    gp = Gf.Vec3d(*p)
    for s in range(2):
        w = jwts[vi * 2 + s]
        acc += skin_mats[jidx[vi * 2 + s]].Transform(gp) * w
    ref_skinned.append([float(acc[0]), float(acc[1]), float(acc[2])])

def mat_rows(m):
    return [[float(m[r][c]) for c in range(4)] for r in range(4)]

# Reference in-between blendshape weights via piecewise OpenUSD formula
blend_weights = [0.0, 0.25, 0.5, 0.75, 1.0]
def eval_bs(w):
    pts = [list(p) for p in rest_verts]
    idxs = [1, 3]
    full = [(0.0, 1.0, 4.0), (2.0, 0.0, 0.0)]
    half = [(0.0, 2.0, 0.0), (0.5, 0.0, 0.0)]
    if w <= 0.5:
        t = w / 0.5
        for k, vi in enumerate(idxs):
            for c in range(3): pts[vi][c] += t * half[k][c]
    else:
        t = (w - 0.5) / 0.5
        for k, vi in enumerate(idxs):
            for c in range(3): pts[vi][c] += (1.0 - t) * half[k][c] + t * full[k][c]
    return pts

(D / "skel_in.json").write_text(json.dumps({
    "rest_verts": [list(p) for p in rest_verts],
    "anim_joints": anim_joints,
    "anim_world": [mat_rows(m) for m in anim_world],
    "blend_weights": blend_weights,
}), encoding="utf-8")
(D / "skel_ref.json").write_text(json.dumps({
    "skin_mats": [mat_rows(m) for m in skin_mats],
    "skinned_verts": ref_skinned,
    "blend_shape_samples": [{"weight": w, "verts": eval_bs(w)} for w in blend_weights],
}), encoding="utf-8")
"""


def max_err(a, b):
    if isinstance(a, bool) or isinstance(b, bool):
        return 0.0 if a == b else math.inf
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return abs(float(a) - float(b))
    if isinstance(a, list) and isinstance(b, list) and len(a) == len(b):
        return max((max_err(x, y) for x, y in zip(a, b)), default=0.0)
    return 0.0 if a == b else math.inf


def main():
    env = dict(os.environ, CARGO_NET_OFFLINE="true", TMP=str(ROOT / "tests"), TEMP=str(ROOT / "tests"))
    if (ROOT / "target/cargo-home/registry").exists():
        env["CARGO_HOME"] = str(ROOT / "target/cargo-home")
    with tempfile.TemporaryDirectory(dir=ROOT / "tests", prefix="w273_usd_") as td:
        d = Path(td)
        sc = d / "probe.py"
        sc.write_text(BLENDER_SCRIPT, encoding="utf-8")
        subprocess.run(
            [str(BLENDER), "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(sc)],
            env=dict(os.environ, TEMP=str(d), TMP=str(d)), cwd=ROOT, check=True,
        )
        lref = json.loads((d / "livrps_ref.json").read_text(encoding="utf-8"))
        sref = json.loads((d / "skel_ref.json").read_text(encoding="utf-8"))

        def run_ex(*a):
            p = subprocess.run(
                ["cargo", "run", "--offline", "--quiet", "--target-dir", str(TARGET_DIR),
                 "-p", "aether_io", "--example", "w273_usd", "--", *a],
                capture_output=True, text=True, encoding="utf-8", cwd=ROOT, env=env, check=True,
            )
            return json.loads(p.stdout)

        r_loaded = run_ex("livrps", str(d / "livrps.usdc"), "1")
        r_unloaded = run_ex("livrps", str(d / "livrps.usdc"), "0")
        r_skel = run_ex("skel", str(d / "skel.usdc"), str(d / "skel_in.json"))

    cases = {}
    loaded_concrete = {k: v for k, v in r_loaded["defaults"].items() if not k.startswith("/_")}
    unloaded_concrete = {k: v for k, v in r_unloaded["defaults"].items() if not k.startswith("/_")}
    unloaded_expected_without_pay = {
        "/V.choice": 1,
        "/V.nested_val": 0.25,
        "/Target.from_cls": 11,
        "/Target.from_spec": 33,
        "/Target.from_spec_or_pay": 77,
        "/Target.local_wins": 99,
    }
    cases["usd.comp.variant.loaded_exact"] = {
        "pass": loaded_concrete == lref["loaded"],
        "actual": loaded_concrete,
        "expected": lref["loaded"],
    }
    cases["usd.comp.variant.unloaded_traverse_matches_v"] = {
        "pass": {k: v for k, v in unloaded_concrete.items() if k.startswith("/V.")} == lref["unloaded"],
        "actual": unloaded_concrete,
        "expected_traverse": lref["unloaded"],
    }
    cases["usd.comp.variant.unloaded_no_payload_leak"] = {
        "pass": unloaded_concrete == unloaded_expected_without_pay and "/Target.pay_only" not in unloaded_concrete,
        "actual": unloaded_concrete,
        "expected": unloaded_expected_without_pay,
    }
    sm_err = max_err(r_skel["skin_mats"], sref["skin_mats"])
    sv_err = max_err(r_skel["skinned_verts"], sref["skinned_verts"])
    bs_err = max_err(r_skel["blend_shape_samples"], sref["blend_shape_samples"])
    cases["usd.skel.remap.joints"] = {"pass": r_skel["skel_joints"] == ["C", "B"], "got": r_skel["skel_joints"]}
    cases["usd.skel.remap.element_size"] = {"pass": r_skel["element_size"] == 2, "got": r_skel["element_size"]}
    cases["usd.skel.remap.skin_mats"] = {"pass": sm_err <= 1e-6, "max_abs_error": sm_err, "tolerance": 1e-6}
    cases["usd.skel.remap.skinned_verts"] = {"pass": sv_err <= 1e-6, "max_abs_error": sv_err, "tolerance": 1e-6}
    cases["usd.skel.inbetween.samples"] = {"pass": bs_err <= 1e-6, "max_abs_error": bs_err, "tolerance": 1e-6}

    passed = sum(int(v["pass"]) for v in cases.values())
    failed = len(cases) - passed
    report = {
        "tranche": "W273",
        "features": ["usd.comp.variant", "usd.skel.remap", "usd.skel.inbetween"],
        "blender": "5.2.2 LTS",
        "hash": EXPECTED_HASH,
        "passed": passed,
        "failed": failed,
        "cases": cases,
    }
    (ROOT / "mapping/w273_usd_parity_report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    fails = [k for k, v in cases.items() if not v["pass"]]
    print(f"w273_usd: {passed}/{len(cases)} PASS, {failed} FAIL {fails}")
    for k in fails:
        print(f"  FAIL {k}: {cases[k]}")
    raise SystemExit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
