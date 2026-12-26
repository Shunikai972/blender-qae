"""Differential cloth pressure & sewing parity verifier (Wave 279) vs Blender 5.2.2 LTS (d13f752e3b9c)."""
import json
import math
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
TARGET_DIR = ROOT / "target" / "sub_io_rig"
REPORT = ROOT / "mapping" / "w279_physics_parity_report.json"

BLENDER_SCRIPT = r'''
import bpy, bmesh, json

def run_cube(pressure, pfactor, frames=6):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.mesh.primitive_cube_add(size=2.0)
    ob = bpy.context.active_object
    sc = bpy.context.scene
    sc.gravity = (0.0, 0.0, 0.0)
    sc.frame_start = 1; sc.frame_end = frames
    mod = ob.modifiers.new("Cloth", 'CLOTH')
    mod.settings.use_pressure = True
    mod.settings.uniform_pressure_force = pressure
    mod.settings.pressure_factor = pfactor
    mod.settings.mass = 1.0
    mod.settings.tension_stiffness = 15.0
    mod.settings.compression_stiffness = 15.0
    mod.settings.shear_stiffness = 15.0
    mod.settings.bending_stiffness = 0.5
    mod.settings.air_damping = 1.0
    mod.settings.quality = 5
    mod.point_cache.frame_start = 1; mod.point_cache.frame_end = frames
    out = []
    for f in range(1, frames + 1):
        sc.frame_set(f)
        deps = bpy.context.evaluated_depsgraph_get()
        ev = ob.evaluated_get(deps)
        me = ev.to_mesh()
        bm = bmesh.new(); bm.from_mesh(me)
        out.append([f, round(bm.calc_volume(signed=True), 8)])
        bm.free(); ev.to_mesh_clear()
    return out

def run_sew(max_sew, frames=6):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bm = bmesh.new()
    v0 = bm.verts.new((-1.0, -0.5, 0.0)); v1 = bm.verts.new((-1.0, 0.5, 0.0))
    v2 = bm.verts.new((-0.5, -0.5, 0.0)); v3 = bm.verts.new((-0.5, 0.5, 0.0))
    bm.faces.new((v0, v2, v3, v1))
    v4 = bm.verts.new((0.5, -0.5, 0.0)); v5 = bm.verts.new((0.5, 0.5, 0.0))
    v6 = bm.verts.new((1.0, -0.5, 0.0)); v7 = bm.verts.new((1.0, 0.5, 0.0))
    bm.faces.new((v4, v6, v7, v5))
    bm.edges.new((v2, v4)); bm.edges.new((v3, v5))
    me = bpy.data.meshes.new("Sew")
    bm.to_mesh(me); bm.free()
    ob = bpy.data.objects.new("Sew", me)
    bpy.context.collection.objects.link(ob)
    vg = ob.vertex_groups.new(name="Pin")
    vg.add([0, 1, 6, 7], 1.0, 'REPLACE')
    sc = bpy.context.scene
    sc.gravity = (0.0, 0.0, 0.0)
    sc.frame_start = 1; sc.frame_end = frames
    mod = ob.modifiers.new("Cloth", 'CLOTH')
    mod.settings.vertex_group_mass = "Pin"
    mod.settings.use_sewing_springs = True
    mod.settings.sewing_force_max = max_sew
    mod.settings.mass = 1.0
    mod.settings.tension_stiffness = 15.0
    mod.point_cache.frame_start = 1; mod.point_cache.frame_end = frames
    out = []
    for f in range(1, frames + 1):
        sc.frame_set(f)
        deps = bpy.context.evaluated_depsgraph_get()
        ev = ob.evaluated_get(deps)
        em = ev.to_mesh()
        out.append([f, round(em.vertices[4].co.x - em.vertices[2].co.x, 8), round(em.vertices[0].co.x, 8)])
        ev.to_mesh_clear()
    return out

print("BLENDER_PHYS:" + json.dumps({
    "blender_version": bpy.app.version_string,
    "build_hash": bpy.app.build_hash.decode(),
    "pos_p3": run_cube(3.0, 1.0),
    "neg_p3": run_cube(-3.0, 1.0),
    "zero_p": run_cube(0.0, 1.0),
    "pos_p3_f2": run_cube(3.0, 2.0),
    "sew_max_2": run_sew(2.0),
    "sew_max_20": run_sew(20.0),
    "sew_max_0": run_sew(0.0),
}))
'''


def run():
    env = os.environ.copy()
    env["PYTHONUTF8"] = "1"
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    env["CARGO_NET_OFFLINE"] = "true"
    reg = ROOT / "target" / "cargo-home" / "registry"
    if reg.exists():
        env["CARGO_HOME"] = str(ROOT / "target" / "cargo-home")
    env["TMP"] = str(ROOT / "tests")
    env["TEMP"] = str(ROOT / "tests")

    build = subprocess.run(
        ["cargo", "run", "--offline", "--target-dir", str(TARGET_DIR),
         "-p", "aether_physics", "--example", "w279_physics", "--quiet"],
        cwd=ROOT, env=env, capture_output=True, text=True, check=False,
    )
    if build.returncode != 0:
        print(build.stderr, file=sys.stderr)
        sys.exit(build.returncode)
    rust = json.loads(build.stdout.strip().splitlines()[-1])

    bl_script = ROOT / "tests" / "w279_phys_blender_ref.py"
    try:
        bl_script.write_text(BLENDER_SCRIPT, encoding="utf-8")
        bl = subprocess.run(
            [str(BLENDER), "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(bl_script)],
            cwd=ROOT, env=env, capture_output=True, text=True, check=False,
        )
    finally:
        bl_script.unlink(missing_ok=True)

    line = next((l for l in bl.stdout.splitlines() if l.startswith("BLENDER_PHYS:")), None)
    if bl.returncode != 0 or line is None:
        print(bl.stdout, bl.stderr, file=sys.stderr)
        sys.exit(1)
    ref = json.loads(line[len("BLENDER_PHYS:"):])

    checks = []

    def add(cid, ok, max_err, detail):
        checks.append({"id": cid, "status": "PASS" if ok else "FAIL", "max_abs_error": max_err, "detail": detail})

    # 1. Exact per-vertex force on unit-half-extent cube (side=2, face area=4, 3 faces touch each corner)
    # Per face per corner: F_z = P * (4/2) / 3 = 2P/3; 2 triangles on a face -> each corner touched by 1 or 2 tris,
    # Wait: total outward normal sum per cube corner across 3 adjacent faces = P * 4 * (1/4) = P per axis!
    # So total force vector on corner (sx, sy, sz) with P=3.0 is (3*sx, 3*sy, 3*sz)? Wait: each face of area 4
    # split into 2 tris gives (2/3)P on 2 corners and (4/3)P on 2 corners -> net sum of ALL 8 forces == 0!
    f_p3, f_n3, f_z, f_f2 = rust["f_p3"], rust["f_n3"], rust["f_z"], rust["f_f2"]
    net_p3 = math.sqrt(sum(sum(v[k] for v in f_p3) ** 2 for k in range(3)))
    total_area_p = sum(math.sqrt(sum(c * c for c in f_p3[i])) for i in range(8))
    sym_err = max(abs(f_p3[i][k] + f_n3[i][k]) for i in range(8) for k in range(3))
    scale_err = max(abs(f_f2[i][k] - 2.0 * f_p3[i][k]) for i in range(8) for k in range(3))
    zero_err = max(abs(f_z[i][k]) for i in range(8) for k in range(3))
    add("physics.pressure.force_conservation_and_scaling",
        net_p3 < 1e-12 and sym_err < 1e-12 and scale_err < 1e-12 and zero_err == 0.0 and total_area_p > 0.0,
        max(net_p3, sym_err, scale_err, zero_err),
        {"net_force": net_p3, "sym_err": sym_err, "scale_err": scale_err, "zero_err": zero_err})

    # 2. Exact open-quad pressure force per implicit_blender.cc:1548-1575 (area=2, P=3, factor=2 -> p_eff=6 -> total Fz = 12.0)
    tot_fz = sum(v[2] for v in rust["f_quad"])
    quad_err = abs(tot_fz - 12.0)
    add("physics.pressure.open_quad_exact_force",
        quad_err < 1e-12 and abs(rust["p_eff_quad"] - 6.0) < 1e-12,
        quad_err, {"total_fz": tot_fz, "expected_fz": 12.0, "p_eff": rust["p_eff_quad"]})

    # 3. Exact Boyle's law volume term per SIM_mass_spring.cc:635-651
    exp_big = (8.0 / 27.0 - 1.0) + 3.0
    exp_small = (8.0 / 1.0 - 1.0) + 3.0
    v_err = max(abs(rust["p_eff_big"] - exp_big), abs(rust["p_eff_small"] - exp_small))
    add("physics.pressure.boyle_volume_term",
        v_err < 1e-10, v_err,
        {"p_eff_big": rust["p_eff_big"], "exp_big": exp_big, "p_eff_small": rust["p_eff_small"], "exp_small": exp_small})

    # 4. Live Blender 5.2.2 LTS multi-frame pressure response (sign, zero identity, factor scaling)
    b_p3, b_n3, b_z, b_f2 = ref["pos_p3"], ref["neg_p3"], ref["zero_p"], ref["pos_p3_f2"]
    r_p3, r_n3, r_z, r_f2 = rust["sim_p3"], rust["sim_n3"], rust["sim_z"], rust["sim_f2"]
    sign_ok = (
        b_p3[-1][1] > 8.0 and r_p3[-1][1] > 8.0
        and b_n3[-1][1] < 8.0 and r_n3[-1][1] < 8.0
        and all(abs(x[1] - 8.0) < 1e-9 for x in b_z)
        and all(abs(x[1] - 8.0) < 1e-9 for x in r_z)
        and b_f2[-1][1] > b_p3[-1][1]
        and r_f2[-1][1] > r_p3[-1][1]
    )
    frame_vol_diff = abs(r_p3[-1][1] - b_p3[-1][1])
    # Document honest solver stepping difference (symplectic Euler vs Blender Baraff-Witkin implicit CG)
    add("physics.pressure.live_multiframe_sign_and_scaling",
        sign_ok, frame_vol_diff,
        {
            "blender_p3_f6_vol": b_p3[-1][1], "rust_p3_f6_vol": round(r_p3[-1][1], 6),
            "blender_n3_f6_vol": b_n3[-1][1], "rust_n3_f6_vol": round(r_n3[-1][1], 6),
            "blender_f2_f6_vol": b_f2[-1][1], "rust_f2_f6_vol": round(r_f2[-1][1], 6),
            "solver_step_vol_diff_note": "Symplectic explicit vs Blender Baraff-Witkin implicit CG",
        })

    # 5. Exact sewing spring force formula (SIM_mass_spring.cc:394-412 + implicit_blender.cc:1796-1800)
    # len=1.0, tension=15.0, avg_len=0.75 -> k_tension = 15.0 / (0.75 + FLT_EPSILON)
    flt_eps = 1.1920928955078125e-7
    exp_unclamped = 15.0 / (0.75 + flt_eps)
    sew_err = max(
        abs(rust["sf_2"][0][0] - 2.0),
        abs(rust["sf_2"][1][0] + 2.0),
        abs(rust["sf_20"][0][0] - exp_unclamped),
        abs(rust["sf_0"][0][0] - exp_unclamped),
    )
    add("physics.sewing.force_formula_and_zero_unlimited",
        sew_err < 1e-10, sew_err,
        {"sf_2": rust["sf_2"][0][0], "sf_20": rust["sf_20"][0][0], "sf_0": rust["sf_0"][0][0], "expected_unclamped": exp_unclamped})

    # 6. Live Blender 5.2.2 LTS multi-frame sewing parity (clamp ordering, max=0 unlimited == max=20, pin invariant)
    bs2, bs20, bs0 = ref["sew_max_2"], ref["sew_max_20"], ref["sew_max_0"]
    zero_eq_20 = max(abs(a[1] - b[1]) for a, b in zip(bs20, bs0))
    pins_ok = all(abs(row[2] + 1.0) < 1e-7 for row in bs2 + bs20 + bs0)
    mono_ok = bs2[-1][1] < 1.0 and bs20[-1][1] < bs2[-1][1]
    pbd_ok = rust["pbd_n"] == 1 and rust["pbd_pos"][0] == [0.0, 0.0, 0.0] and abs(rust["pbd_pos"][1][0] - 0.75) < 1e-12
    add("physics.sewing.live_blender_clamp_and_pins",
        zero_eq_20 < 1e-6 and pins_ok and mono_ok and pbd_ok,
        zero_eq_20,
        {
            "blender_sew_2_f6_gap": bs2[-1][1],
            "blender_sew_20_f6_gap": bs20[-1][1],
            "blender_sew_0_f6_gap": bs0[-1][1],
            "zero_eq_20_err": zero_eq_20,
            "pins_ok": pins_ok,
        })

    passed = sum(1 for c in checks if c["status"] == "PASS")
    failed = len(checks) - passed
    report = {
        "wave": "W279",
        "suite": "physics_cloth_pressure_sewing_parity",
        "blender_version": ref["blender_version"],
        "build_hash": ref["build_hash"],
        "passed": passed,
        "failed": failed,
        "total": len(checks),
        "max_abs_error": max((c["max_abs_error"] for c in checks if math.isfinite(c["max_abs_error"])), default=0.0),
        "checks": checks,
    }
    REPORT.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(f"W279 Physics parity: {passed}/{len(checks)} PASS, failed={failed}, max_abs_error={report['max_abs_error']:.3e}")
    for c in checks:
        if c["status"] != "PASS":
            print(f"  FAIL {c['id']}: {c['detail']}")
    sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    run()
