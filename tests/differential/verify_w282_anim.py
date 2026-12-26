#!/usr/bin/env python3
"""Wave 282 differential parity verification for `aether_animation` vs Blender 5.2.2 LTS."""
import datetime
import json
import math
import os
import subprocess
import sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
TARGET_DIR = os.path.join(ROOT, "target", "sub_io_dna")
RUST_BIN = os.path.join(TARGET_DIR, "debug", "examples", "w282_anim.exe")
REPORT_PATH = os.path.join(ROOT, "mapping", "w282_anim_parity_report.json")
TESTS_DIR = os.path.join(ROOT, "tests")

BLENDER_SCRIPT = r"""
import bpy, json, math, sys
out_path = sys.argv[sys.argv.index("--") + 1]

def make_action(name, id_name):
    act = bpy.data.actions.new(name)
    layer = act.layers.new("Layer")
    strip = layer.strips.new(type='KEYFRAME')
    slot = act.slots.new(id_type='OBJECT', name=id_name)
    bag = strip.channelbags.new(slot)
    return act, layer, strip, slot, bag

def insert_keys(bag, path, idx, keys, extrap='CONSTANT'):
    fc = bag.fcurves.new(path, index=idx)
    fc.extrapolation = extrap
    for k in keys:
        fc.keyframe_points.insert(k["f"], k["v"])
    # Index keyframe_points after all insertions so reallocations cannot stale-handle references.
    for ki, k in enumerate(keys):
        kp = fc.keyframe_points[ki]
        kp.interpolation = k["i"]
        if k["i"] == 'BEZIER':
            kp.handle_left_type = 'FREE'
            kp.handle_right_type = 'FREE'
            kp.handle_left = tuple(k["hl"])
            kp.handle_right = tuple(k["hr"])
    return fc

def eval_nla_ob(name, base_loc, base_scale, base_quat, tracks_spec, times, prop="location"):
    ob = bpy.data.objects.new(name, None)
    ob.location = base_loc
    ob.scale = base_scale
    ob.rotation_mode = 'QUATERNION'
    ob.rotation_quaternion = base_quat
    bpy.context.scene.collection.objects.link(ob)
    ad = ob.animation_data_create()
    ad.use_nla = True
    for ti, tspec in enumerate(tracks_spec):
        tr = ad.nla_tracks.new()
        tr.name = f"T{ti}"
        tr.mute = tspec.get("mute", False)
        for ci, cs in enumerate(tspec["clips"]):
            act, _, _, slot, bag = make_action(f"{name}_A_{ti}_{ci}", name)
            for idx, vals in cs["curves"].items():
                insert_keys(bag, cs["path"], int(idx), [
                    {"f": cs.get("act_start", 2.0), "v": vals[0], "i": 'LINEAR'},
                    {"f": cs.get("act_end", 6.0), "v": vals[1], "i": 'LINEAR'},
                ])
            st = tr.strips.new(f"S{ci}", int(cs["start"]), act)
            st.action_slot = slot
            st.action_frame_start = cs.get("act_start", 2.0)
            st.action_frame_end = cs.get("act_end", 6.0)
            st.frame_start = cs["start"]
            st.frame_end = cs["end"]
            st.scale = cs.get("scale", 1.5)
            st.repeat = cs.get("repeat", 2.0)
            st.use_reverse = cs.get("reverse", False)
            st.extrapolation = cs.get("hold", 'HOLD_FORWARD')
            st.blend_type = cs.get("blend", 'REPLACE')
            bi = cs.get("blend_in", 0.0)
            bo = cs.get("blend_out", 0.0)
            if bi > 0.0 or bo > 0.0:
                st.blend_in = bi
                st.blend_out = bo
                st.use_animated_influence = False
            else:
                st.use_animated_influence = True
                infl = cs.get("influence", 1.0)
                st.influence = infl
                inf_fc = st.fcurves.find("influence")
                if inf_fc and len(inf_fc.keyframe_points) > 0:
                    inf_fc.keyframe_points[0].co = (0.0, infl)
                    inf_fc.keyframe_points[0].interpolation = 'CONSTANT'
    sc = bpy.context.scene
    vals = []
    for t in times:
        sub, frame = math.modf(t)
        if sub < 0.0:
            frame -= 1.0
            sub += 1.0
        sc.frame_set(int(frame), subframe=sub)
        ev = ob.evaluated_get(bpy.context.evaluated_depsgraph_get())
        vals.append(list(getattr(ev, prop)))
    return vals

res = {}
act, _, _, slot, bag = make_action("W282Curves", "C")

# 1. CONSTANT
fc = insert_keys(bag, "location", 0, [
    {"f": 1.0, "v": 2.0, "i": 'CONSTANT'},
    {"f": 4.0, "v": 8.0, "i": 'CONSTANT'},
    {"f": 9.0, "v": -3.0, "i": 'CONSTANT'},
])
res["fcurve_constant"] = [fc.evaluate(t) for t in [0.0, 1.0, 2.5, 3.99995, 4.0, 4.00005, 6.5, 9.0, 12.0]]

# 2. LINEAR (CONSTANT and LINEAR extrap)
fc_lc = insert_keys(bag, "location", 1, [
    {"f": 1.0, "v": 2.0, "i": 'LINEAR'},
    {"f": 4.0, "v": 8.0, "i": 'LINEAR'},
    {"f": 9.0, "v": -2.0, "i": 'LINEAR'},
], 'CONSTANT')
fc_ll = insert_keys(bag, "location", 2, [
    {"f": 1.0, "v": 2.0, "i": 'LINEAR'},
    {"f": 4.0, "v": 8.0, "i": 'LINEAR'},
    {"f": 9.0, "v": -2.0, "i": 'LINEAR'},
], 'LINEAR')
lin_t = [-2.0, 1.0, 2.25, 4.0, 6.5, 9.0, 12.0]
res["fcurve_linear_const"] = [fc_lc.evaluate(t) for t in lin_t]
res["fcurve_linear_extrap"] = [fc_ll.evaluate(t) for t in lin_t]

# 3. BEZIER overshoot
fc_bo = insert_keys(bag, "scale", 0, [
    {"f": 1.0, "v": 0.0, "i": 'BEZIER', "hl": [-1.0, -2.0], "hr": [3.0, 18.0]},
    {"f": 9.0, "v": 4.0, "i": 'BEZIER', "hl": [7.5, -14.0], "hr": [12.0, 7.0]},
], 'LINEAR')
res["fcurve_bezier_overshoot"] = [fc_bo.evaluate(t) for t in [-3.0, 0.0, 1.0, 2.0, 3.25, 5.0, 6.75, 8.0, 9.0, 11.0, 15.0]]

# 4. BEZIER both handles > span
fc_bb = insert_keys(bag, "scale", 1, [
    {"f": 1.0, "v": 2.0, "i": 'BEZIER', "hl": [-1.0, -3.0], "hr": [18.0, 13.0]},
    {"f": 9.0, "v": 6.0, "i": 'BEZIER', "hl": [-8.0, -13.0], "hr": [12.0, 4.0]},
], 'LINEAR')
res["fcurve_bezier_both"] = [fc_bb.evaluate(t) for t in [-3.0, 0.0, 1.0, 2.0, 3.25, 5.0, 7.75, 9.0, 10.0, 15.0]]

# 5. BEZIER asymmetric (left handle > span only)
fc_ba = insert_keys(bag, "scale", 2, [
    {"f": 2.0, "v": 1.0, "i": 'BEZIER', "hl": [0.0, 0.0], "hr": [22.0, 25.0]},
    {"f": 10.0, "v": 5.0, "i": 'BEZIER', "hl": [8.0, 3.0], "hr": [12.0, 6.0]},
], 'CONSTANT')
res["fcurve_bezier_asym"] = [fc_ba.evaluate(t) for t in [2.0, 3.0, 5.0, 7.0, 9.0, 10.0]]

# 6. BEZIER flat
fc_bf = insert_keys(bag, "rotation_euler", 0, [
    {"f": 1.0, "v": 3.5, "i": 'BEZIER', "hl": [0.0, 3.5], "hr": [4.0, 3.5]},
    {"f": 9.0, "v": 3.5, "i": 'BEZIER', "hl": [6.0, 3.5], "hr": [10.0, 3.5]},
], 'CONSTANT')
res["fcurve_bezier_flat"] = [fc_bf.evaluate(t) for t in [1.0, 3.0, 5.0, 7.0, 9.0]]

# 7. BEZIER reversed handles
fc_br = insert_keys(bag, "rotation_euler", 1, [
    {"f": 1.0, "v": 0.0, "i": 'BEZIER', "hl": [0.0, -1.0], "hr": [-1.0, 2.0]},
    {"f": 9.0, "v": 10.0, "i": 'BEZIER', "hl": [11.0, 8.0], "hr": [10.0, 11.0]},
], 'CONSTANT')
res["fcurve_bezier_rev"] = [fc_br.evaluate(t) for t in [1.0, 2.0, 5.0, 8.0, 9.0]]

# 8. Single-keyframe BEZIER linear & constant extrap
fc_sl = insert_keys(bag, "rotation_euler", 2, [
    {"f": 5.0, "v": 2.0, "i": 'BEZIER', "hl": [4.0, 0.0], "hr": [6.0, 4.0]},
], 'LINEAR')
fc_sc = insert_keys(bag, "delta_location", 0, [
    {"f": 5.0, "v": 2.0, "i": 'BEZIER', "hl": [4.0, 0.0], "hr": [6.0, 4.0]},
], 'CONSTANT')
res["fcurve_single_bezier_lin"] = [fc_sl.evaluate(t) for t in [3.0, 5.0, 7.0]]
res["fcurve_single_bezier_const"] = [fc_sc.evaluate(t) for t in [3.0, 5.0, 7.0]]

# 9. CYCLES REPEAT
fc_cy = insert_keys(bag, "delta_location", 1, [
    {"f": 2.0, "v": 1.0, "i": 'LINEAR'},
    {"f": 6.0, "v": 5.0, "i": 'LINEAR'},
], 'CONSTANT')
m = fc_cy.modifiers.new('CYCLES')
m.mode_before = 'REPEAT'; m.mode_after = 'REPEAT'
res["fcurve_cycles_repeat"] = [fc_cy.evaluate(t) for t in [-2.0, 0.0, 1.999, 2.0, 3.0, 5.999, 6.0, 7.0, 10.0]]

# 10. CONSTANT endpoints with LINEAR extrap
fc_ce = insert_keys(bag, "delta_location", 2, [
    {"f": 2.0, "v": 4.0, "i": 'CONSTANT'},
    {"f": 6.0, "v": 10.0, "i": 'LINEAR'},
    {"f": 10.0, "v": -1.0, "i": 'CONSTANT'},
], 'LINEAR')
res["fcurve_const_endpoint_lin_extrap"] = [fc_ce.evaluate(t) for t in [0.0, 2.0, 4.0, 6.0, 8.0, 10.0, 14.0]]

# 11. lib.rs NlaStrip REPLACE
res["nla_lib_vec3"] = eval_nla_ob(
    "LibNla", [0.0, 0.0, 30.0], [1.0, 1.0, 1.0], [1.0, 0.0, 0.0, 0.0],
    [{"clips": [{"path": "location", "curves": {"0": [1.0, 5.0], "1": [2.0, -2.0]}, "start": 0.0, "end": 12.0, "scale": 1.5, "repeat": 2.0, "hold": 'NOTHING', "influence": 0.4}]}],
    [-1.0, 0.0, 1.5, 4.0, 6.0, 7.5, 12.0, 13.0],
)

# 12. NLA time mapping forward/reverse/fractional/hold/muted
nla_t = [-1.0, 0.0, 1.25, 4.0, 6.0, 7.25, 12.0, 13.0]
res["nla_forward"] = [v[0] for v in eval_nla_ob(
    "NlaFwd", [0.0, 0.0, 0.0], [1.0, 1.0, 1.0], [1.0, 0.0, 0.0, 0.0],
    [{"clips": [{"path": "location", "curves": {"0": [1.0, 5.0]}, "start": 0.0, "end": 12.0}]}], nla_t)]
res["nla_reverse"] = [v[0] for v in eval_nla_ob(
    "NlaRev", [0.0, 0.0, 0.0], [1.0, 1.0, 1.0], [1.0, 0.0, 0.0, 0.0],
    [{"clips": [{"path": "location", "curves": {"0": [1.0, 5.0]}, "start": 0.0, "end": 12.0, "reverse": True}]}], nla_t)]
res["nla_frac_repeat"] = [v[0] for v in eval_nla_ob(
    "NlaFrac", [0.0, 0.0, 0.0], [1.0, 1.0, 1.0], [1.0, 0.0, 0.0, 0.0],
    [{"clips": [{"path": "location", "curves": {"0": [1.0, 5.0]}, "start": 0.0, "end": 10.0, "scale": 1.0, "repeat": 2.5}]}],
    [0.0, 4.0, 6.0, 8.0, 10.0])]
res["nla_hold_both"] = [v[0] for v in eval_nla_ob(
    "NlaHB", [0.0, 0.0, 0.0], [1.0, 1.0, 1.0], [1.0, 0.0, 0.0, 0.0],
    [{"clips": [{"path": "location", "curves": {"0": [1.0, 5.0]}, "start": 0.0, "end": 12.0, "hold": 'HOLD'}]}],
    [-2.0, 0.0, 6.0, 12.0, 15.0])]
res["nla_muted"] = eval_nla_ob(
    "NlaMute", [3.0, 4.0, 5.0], [1.0, 1.0, 1.0], [1.0, 0.0, 0.0, 0.0],
    [{"mute": True, "clips": [{"path": "location", "curves": {"0": [1.0, 5.0]}, "start": 0.0, "end": 12.0}]}],
    [4.0])[0]

# 13. blend_in / blend_out
res["nla_blend_in_out"] = [v[0] for v in eval_nla_ob(
    "NlaBio", [0.0, 0.0, 0.0], [1.0, 1.0, 1.0], [1.0, 0.0, 0.0, 0.0],
    [{"clips": [{"path": "location", "curves": {"0": [10.0, 10.0]}, "start": 0.0, "end": 12.0, "blend_in": 3.0, "blend_out": 4.0}]}],
    [-1.0, 0.0, 1.5, 3.0, 6.0, 8.0, 10.0, 12.0, 14.0])]

# 14. All 5 blend modes on location
blend_t = [1.25, 4.0, 6.0, 7.25, 12.0]
res["nla_blend"] = {}
for mode in ["REPLACE", "ADD", "SUBTRACT", "MULTIPLY", "COMBINE"]:
    res["nla_blend"][mode] = eval_nla_ob(
        f"NlaB_{mode}", [0.0, 0.0, 0.0], [1.0, 1.0, 1.0], [1.0, 0.0, 0.0, 0.0],
        [
            {"clips": [{"path": "location", "curves": {"0": [1.0, 5.0]}, "start": 0.0, "end": 12.0}]},
            {"clips": [{"path": "location", "curves": {"0": [-0.2, 0.8], "1": [2.0, -3.0]}, "start": 0.0, "end": 12.0, "blend": mode, "influence": 0.37}]},
        ], blend_t)

# 15. Multiplicative COMBINE on scale
res["nla_scale_combine"] = eval_nla_ob(
    "NlaScale", [0.0, 0.0, 0.0], [1.0, 1.0, 1.0], [1.0, 0.0, 0.0, 0.0],
    [
        {"clips": [{"path": "scale", "curves": {"0": [1.5, 2.0], "1": [0.5, 1.0], "2": [1.0, 3.0]}, "start": 0.0, "end": 12.0}]},
        {"clips": [{"path": "scale", "curves": {"0": [2.0, 4.0], "2": [0.25, 0.5]}, "start": 0.0, "end": 12.0, "blend": 'COMBINE', "influence": 0.37}]},
    ], blend_t, prop="scale")

# 16. Quaternion COMBINE (+q and -q)
h = math.sqrt(0.5)
for key, sgn in [("nla_quat_pos", 1.0), ("nla_quat_neg", -1.0)]:
    res[key] = eval_nla_ob(
        f"NlaQ_{key}", [0.0, 0.0, 0.0], [1.0, 1.0, 1.0], [1.0, 0.0, 0.0, 0.0],
        [
            {"clips": [{"path": "rotation_quaternion", "curves": {"0": [h, h], "1": [h, h], "2": [0.0, 0.0], "3": [0.0, 0.0]}, "start": 0.0, "end": 12.0}]},
            {"clips": [{"path": "rotation_quaternion", "curves": {"0": [sgn*h, sgn*h], "1": [0.0, 0.0], "2": [0.0, 0.0], "3": [sgn*h, sgn*h]}, "start": 0.0, "end": 12.0, "blend": 'COMBINE', "influence": 0.37}]},
        ], blend_t, prop="rotation_quaternion")

# 17. Blender 5.2 Slotted Actions (duplicate name suffix + per-slot channelbags)
sa = bpy.data.actions.new("W282Slots")
sl = sa.layers.new("Layer")
ss = sl.strips.new(type='KEYFRAME')
s1 = sa.slots.new(id_type='OBJECT', name="Actor")
s2 = sa.slots.new(id_type='OBJECT', name="Actor")
s3 = sa.slots.new(id_type='ARMATURE', name="Rig")
b1 = ss.channelbags.new(s1); insert_keys(b1, "location", 0, [{"f": 1.0, "v": 1.0, "i": 'LINEAR'}, {"f": 5.0, "v": 9.0, "i": 'LINEAR'}])
b2 = ss.channelbags.new(s2); insert_keys(b2, "location", 1, [{"f": 1.0, "v": -2.0, "i": 'LINEAR'}, {"f": 5.0, "v": 6.0, "i": 'LINEAR'}])
def eval_slot_loc(bag, times):
    res_l = []
    for t in times:
        v = [0.0, 0.0, 0.0]
        for fc in bag.fcurves:
            v[fc.array_index] = fc.evaluate(t)
        res_l.append(v)
    return res_l
res["slots"] = {
    "s1_id": s1.identifier,
    "s2_id": s2.identifier,
    "s3_id": s3.identifier,
    "s1_eval": eval_slot_loc(b1, [1.0, 3.0, 5.0]),
    "s2_eval": eval_slot_loc(b2, [1.0, 3.0, 5.0]),
}
res["blender_version"] = bpy.app.version_string
open(out_path, "w", encoding="utf-8").write(json.dumps(res))
"""

def max_abs_diff(a, b):
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return abs(float(a) - float(b))
    return max(max_abs_diff(x, y) for x, y in zip(a, b))

def main():
    env = os.environ.copy()
    env.update({"TMP": TESTS_DIR, "TEMP": TESTS_DIR, "PYTHONUTF8": "1", "PYTHONDONTWRITEBYTECODE": "1"})
    rust_proc = subprocess.run([RUST_BIN], capture_output=True, text=True, check=True, env=env)
    rust = json.loads(rust_proc.stdout.strip())

    tmp_py = os.path.join(TESTS_DIR, "_tmp_w282_anim_blender.py")
    tmp_json = os.path.join(TESTS_DIR, "_tmp_w282_anim_blender.json")
    try:
        with open(tmp_py, "w", encoding="utf-8") as fp:
            fp.write(BLENDER_SCRIPT)
        subprocess.run(
            [BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", tmp_py, "--", tmp_json],
            check=True, capture_output=True, text=True, env=env,
        )
        with open(tmp_json, "r", encoding="utf-8") as fp:
            bl = json.load(fp)
    finally:
        for p in (tmp_py, tmp_json):
            if os.path.exists(p):
                os.remove(p)

    tol = 3e-5
    cases = []

    def add_diff(cid, rval, bval, t=tol):
        err = max_abs_diff(rval, bval)
        ok = err <= t
        cases.append({"id": cid, "type": "differential", "max_abs_error": err, "tolerance": t, "passed": ok})

    add_diff("fcurve.constant_with_near_keys", rust["const_v"], bl["fcurve_constant"], 0.0)
    add_diff("fcurve.linear_extrap_constant", rust["lin_const_v"], bl["fcurve_linear_const"])
    add_diff("fcurve.linear_extrap_linear", rust["lin_ext_v"], bl["fcurve_linear_extrap"])
    add_diff("fcurve.bezier_overshoot_asymmetric", rust["bez_over_v"], bl["fcurve_bezier_overshoot"])
    add_diff("fcurve.bezier_correct_bezpart_both", rust["bez_both_v"], bl["fcurve_bezier_both"])
    add_diff("fcurve.bezier_correct_bezpart_asym", rust["bez_asym_v"], bl["fcurve_bezier_asym"])
    add_diff("fcurve.bezier_flat_optimization", rust["bez_flat_v"], bl["fcurve_bezier_flat"], 0.0)
    add_diff("fcurve.bezier_reversed_handles", rust["bez_rev_v"], bl["fcurve_bezier_rev"])
    add_diff("fcurve.single_bezier_linear_extrap", rust["single_lin_v"], bl["fcurve_single_bezier_lin"], 1e-12)
    add_diff("fcurve.single_bezier_constant_extrap", rust["single_const_v"], bl["fcurve_single_bezier_const"], 0.0)
    add_diff("fcurve.cycles_repeat", rust["cyc_v"], bl["fcurve_cycles_repeat"])
    add_diff("fcurve.constant_endpoint_linear_extrap", rust["cext_v"], bl["fcurve_const_endpoint_lin_extrap"])
    add_diff("nla.lib_evaluate_vec3_replace", rust["lib_nla_v"], bl["nla_lib_vec3"])
    add_diff("nla.forward_scale_repeat", rust["forward"], bl["nla_forward"])
    add_diff("nla.reverse_scale_repeat", rust["reverse"], bl["nla_reverse"])
    add_diff("nla.fractional_repeat", rust["frac_rep"], bl["nla_frac_repeat"])
    add_diff("nla.hold_both", rust["hold_both"], bl["nla_hold_both"])
    add_diff("nla.muted_track", rust["muted_v"], bl["nla_muted"], 0.0)
    add_diff("nla.blend_in_out", rust["bio_v"], bl["nla_blend_in_out"])
    for mode in ["REPLACE", "ADD", "SUBTRACT", "MULTIPLY", "COMBINE"]:
        add_diff(f"nla.blend_{mode}", rust["blend"][mode], bl["nla_blend"][mode])
    add_diff("nla.combine_scale_multiplicative", rust["scale"], bl["nla_scale_combine"])
    add_diff("nla.combine_quaternion_pos_hemisphere", rust["q_pos"], bl["nla_quat_pos"])
    add_diff("nla.combine_quaternion_neg_hemisphere", rust["q_neg"], bl["nla_quat_neg"])

    # Slotted action parity
    rs, bs = rust["slots"], bl["slots"]
    slot_ids_ok = (rs["s1_id"] == bs["s1_id"] and rs["s2_id"] == bs["s2_id"] and rs["s3_id"] == bs["s3_id"])
    cases.append({"id": "slots.identifiers_and_collision_suffix", "type": "differential", "max_abs_error": 0.0 if slot_ids_ok else 1.0, "tolerance": 0.0, "passed": slot_ids_ok})
    add_diff("slots.channelbag_s1_eval", rs["s1_eval"], bs["s1_eval"])
    add_diff("slots.channelbag_s2_eval", rs["s2_eval"], bs["s2_eval"])
    slot_guards_ok = (rs["dup_layer_err"] and rs["dup_strip_err"] and rs["kind_mismatch_err"] and rs["copied_first"] and not rs["copied_second"] and not rs["copied_skip"] and abs(rs["dst_val"] - 5.0) < 1e-12)
    cases.append({"id": "slots.guards_and_copy_curve", "type": "guard", "max_abs_error": abs(rs["dst_val"] - 5.0), "tolerance": 1e-12, "passed": slot_guards_ok})

    # Analytic: overlapping blend_in/out precedence matching anim_sys.cc::nlastrip_get_influence
    expected_ov = [0.0, 2.5, 5.0, 7.5, 10.0, 2.5, 0.0]
    add_diff("nla.overlap_blend_in_precedence_anim_sys", rust["bio_ov_v"], expected_ov, 1e-12)
    cases[-1]["type"] = "analytic"

    # Analytic: trajectory diagnostics
    tr = rust["traj"]
    exp_d = math.hypot(1.0, -0.75) + math.hypot(10.0, 0.75)
    exp_max_v = math.hypot(10.0, 0.75) * 24.0
    v1x, v1z = 24.0, -0.75 * 24.0
    v2x, v2z = 240.0, 0.75 * 24.0
    exp_max_a = math.hypot(v2x - v1x, v2z - v1z) * 24.0
    terr = max(abs(tr["total_dist"] - exp_d), abs(tr["max_speed"] - exp_max_v), abs(tr["max_accel"] - exp_max_a))
    cases.append({"id": "trajectory.velocity_accel_anomalies", "type": "analytic", "max_abs_error": terr, "tolerance": 1e-9, "passed": terr <= 1e-9 and tr["has_ground"] and tr["has_tp"]})

    passed = sum(1 for c in cases if c["passed"])
    failed = len(cases) - passed
    report = {
        "generated_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "blender_version": bl["blender_version"],
        "blender_hash": "d13f752e3b9c",
        "passed": passed,
        "failed": failed,
        "max_abs_error": max(c["max_abs_error"] for c in cases),
        "cases": cases,
        "bugs_fixed": [
            "aether_animation::FCurve::evaluate_with_extrapolation: single-keyframe BEZIER now extrapolates linearly along handle slope (fcurve.cc::fcurve_eval_keyframes_extrapolate)",
            "aether_animation::FCurve::evaluate_with_extrapolation: Extrapolation::Cycle maps exact period boundaries past last.frame to last.value (fmodifier.cc::fcm_cycles_time)",
            "aether_animation::eval_bezier_segment: added flat-handle exact shortcut (fcurve.cc:2120-2127, fixing 8.882e-16 drift -> 0.0)",
            "aether_animation::eval_bezier_segment: replaced Newton-Raphson/bisection with Blender's analytic solve_cubic_unit + berekeny (fcurve.cc::solve_cubic/findzero) for exact root-selection parity",
            "aether_animation::codex_w2_nla::Clip::influence_at: blend_in takes precedence over blend_out when overlapping (anim_sys.cc::nlastrip_get_influence)",
        ],
        "remaining_gaps": [
            "Easing interpolation modes (BACK, BOUNCE, CIRC, CUBIC, ELASTIC, EXPO, QUAD, QUART, QUINT, SINE) not implemented",
            "F-Curve CYCLES REPEAT_OFFSET/MIRROR and cycle count limits not implemented",
            "Multi-layer Actions, NLA transition/meta strips, animated strip_time, and driver evaluation not implemented",
        ],
    }
    with open(REPORT_PATH, "w", encoding="utf-8") as fp:
        json.dump(report, fp, indent=2)
    print(f"W282 ANIM: {passed}/{len(cases)} PASS, max_abs_error={report['max_abs_error']:.3e}")
    for c in cases:
        if not c["passed"]:
            print(f"  FAIL {c['id']}: err={c['max_abs_error']:.3e} tol={c['tolerance']:.3e}")
    sys.exit(0 if failed == 0 else 1)

if __name__ == "__main__":
    main()
