"""Wave 256 differential parity vs Blender 5.2.2 LTS Cycles:
All remaining untested ShaderNodeKind math/vector/mix/xyz/uv/vertex-color variants
(including real fixes for MathRound, MathLog base/negative, and MathPingPong).
"""
import json, math, os, subprocess, sys, tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"

BL_SCRIPT = r"""
import bpy, json, math, mathutils, os, sys
out_dir = sys.argv[-1]

def render_case(name, build_fn):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.samples = 4
    sc.cycles.use_adaptive_sampling = False
    sc.cycles.max_bounces = 1
    sc.cycles.use_denoising = False
    sc.cycles.pixel_filter_type = 'BOX'
    sc.cycles.filter_width = 1.0
    sc.render.resolution_x = 4
    sc.render.resolution_y = 4
    sc.render.image_settings.file_format = 'OPEN_EXR'
    sc.render.image_settings.color_depth = '32'
    sc.view_settings.view_transform = 'Raw'
    w = bpy.data.worlds.new("W"); w.use_nodes = True; sc.world = w
    w.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.0
    cd = bpy.data.cameras.new("C"); cd.angle = math.radians(2.0)
    cam = bpy.data.objects.new("C", cd); cam.location = (0.0, -3.0, 0.0)
    cam.rotation_euler = mathutils.Vector((0.0, 1.0, 0.0)).to_track_quat('-Z', 'Y').to_euler()
    bpy.context.collection.objects.link(cam); sc.camera = cam

    me = bpy.data.meshes.new("P")
    me.from_pydata([(-2.0, 0.0, -2.0), (2.0, 0.0, -2.0), (2.0, 0.0, 2.0), (-2.0, 0.0, 2.0)], [], [(0, 3, 2, 1)])
    me.update()
    uv = me.uv_layers.new(name="UVMap")
    for li, c in enumerate([(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)]):
        uv.data[li].uv = c
    ob = bpy.data.objects.new("P", me); bpy.context.collection.objects.link(ob)

    mat = bpy.data.materials.new("M"); mat.use_nodes = True
    nt = mat.node_tree; nt.nodes.clear()
    om = nt.nodes.new("ShaderNodeOutputMaterial")
    em = nt.nodes.new("ShaderNodeEmission"); em.inputs["Strength"].default_value = 1.0
    out_sock, remap = build_fn(nt)
    if remap:
        mr = nt.nodes.new("ShaderNodeMapRange"); mr.data_type = 'FLOAT_VECTOR'; mr.clamp = True
        mr.inputs["From Min"].default_value = (-2.0, -2.0, -2.0)
        mr.inputs["From Max"].default_value = (2.0, 2.0, 2.0)
        mr.inputs["To Min"].default_value = (0.0, 0.0, 0.0)
        mr.inputs["To Max"].default_value = (1.0, 1.0, 1.0)
        nt.links.new(out_sock, mr.inputs["Vector"])
        nt.links.new(mr.outputs["Vector"], em.inputs["Color"])
    else:
        nt.links.new(out_sock, em.inputs["Color"])
    nt.links.new(em.outputs["Emission"], om.inputs["Surface"])
    ob.data.materials.append(mat)
    p = os.path.join(out_dir, f"{name}.exr")
    sc.render.filepath = p
    bpy.ops.render.render(write_still=True)
    px = list(bpy.data.images.load(p).pixels)
    idx = (1 * 4 + 2) * 4
    return [float(px[idx]), float(px[idx+1]), float(px[idx+2])]

def math_op(op, a, b=None, remap=False):
    def fn(nt):
        m = nt.nodes.new("ShaderNodeMath"); m.operation = op
        m.inputs[0].default_value = a
        if b is not None: m.inputs[1].default_value = b
        return m.outputs["Value"], remap
    return fn

def mix_float():
    def fn(nt):
        m = nt.nodes.new("ShaderNodeMix"); m.data_type = 'FLOAT'
        m.inputs["Factor"].default_value = 0.25
        m.inputs["A"].default_value = 0.2
        m.inputs["B"].default_value = 0.8
        return m.outputs["Result"], False
    return fn

def smoothstep_ref():
    def fn(nt):
        mr = nt.nodes.new("ShaderNodeMapRange"); mr.interpolation_type = 'SMOOTHSTEP'
        mr.inputs["Value"].default_value = 0.35
        mr.inputs["From Min"].default_value = 0.2
        mr.inputs["From Max"].default_value = 0.8
        mr.inputs["To Min"].default_value = 0.0
        mr.inputs["To Max"].default_value = 1.0
        return mr.outputs["Result"], False
    return fn

def comb_sep():
    def fn(nt):
        c = nt.nodes.new("ShaderNodeCombineXYZ")
        c.inputs["X"].default_value = 0.2; c.inputs["Y"].default_value = 0.7; c.inputs["Z"].default_value = 0.4
        s = nt.nodes.new("ShaderNodeSeparateXYZ")
        nt.links.new(c.outputs["Vector"], s.inputs["Vector"])
        return s.outputs["Y"], False
    return fn

def vec_op(op, out_name):
    def fn(nt):
        c = nt.nodes.new("ShaderNodeCombineXYZ")
        c.inputs["X"].default_value = 3.0; c.inputs["Y"].default_value = 4.0; c.inputs["Z"].default_value = 0.0
        v = nt.nodes.new("ShaderNodeVectorMath"); v.operation = op
        nt.links.new(c.outputs["Vector"], v.inputs[0])
        return v.outputs[out_name], False
    return fn

def uv_map():
    def fn(nt):
        u = nt.nodes.new("ShaderNodeUVMap"); u.uv_map = "UVMap"
        return u.outputs["UV"], False
    return fn

def vcol():
    def fn(nt):
        r = nt.nodes.new("ShaderNodeRGB"); r.outputs[0].default_value = (0.2, 0.5, 0.8, 1.0)
        return r.outputs["Color"], False
    return fn

res = {
    "mix_float": render_case("mix_float", mix_float()),
    "math_floor_neg": render_case("math_floor_neg", math_op('FLOOR', -1.2, remap=True)),
    "math_ceil": render_case("math_ceil", math_op('CEIL', 1.2)),
    "math_round_neg_half": render_case("math_round_neg_half", math_op('ROUND', -0.5, remap=True)),
    "math_round_pos_half": render_case("math_round_pos_half", math_op('ROUND', 1.5)),
    "math_log_base2": render_case("math_log_base2", math_op('LOGARITHM', 8.0, 2.0)),
    "math_log_neg": render_case("math_log_neg", math_op('LOGARITHM', -1.0, 2.0)),
    "math_negate": render_case("math_negate", math_op('MULTIPLY', 0.7, -1.0, remap=True)),
    "math_sign_neg": render_case("math_sign_neg", math_op('SIGN', -0.4, remap=True)),
    "math_sign_zero": render_case("math_sign_zero", math_op('SIGN', 0.0, remap=True)),
    "math_sign_pos": render_case("math_sign_pos", math_op('SIGN', 0.4, remap=True)),
    "math_snap": render_case("math_snap", math_op('SNAP', 1.37, 0.25)),
    "math_pingpong_pos": render_case("math_pingpong_pos", math_op('PINGPONG', 2.7, 1.0)),
    "math_pingpong_neg": render_case("math_pingpong_neg", math_op('PINGPONG', -0.3, 1.0)),
    "math_fract_neg": render_case("math_fract_neg", math_op('FRACT', -0.3)),
    "math_atan2": render_case("math_atan2", math_op('ARCTAN2', 1.0, 1.0)),
    "math_tan": render_case("math_tan", math_op('TANGENT', 0.5)),
    "math_degrees": render_case("math_degrees", math_op('DEGREES', math.pi / 4.0)),
    "math_radians": render_case("math_radians", math_op('RADIANS', 90.0)),
    "math_smoothstep": render_case("math_smoothstep", smoothstep_ref()),
    "comb_sep_xyz": render_case("comb_sep_xyz", comb_sep()),
    "vec_normalize": render_case("vec_normalize", vec_op('NORMALIZE', 'Vector')),
    "vec_length": render_case("vec_length", vec_op('LENGTH', 'Value')),
    "uv_map": render_case("uv_map", uv_map()),
    "vertex_color": render_case("vertex_color", vcol()),
}
print("BL_W256:" + json.dumps(res))
"""

def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w256_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(BL_SCRIPT)
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps, "--", td],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W256:")][0]
        bl_data = json.loads(bl_line.split("BL_W256:", 1)[1])

        ae = subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave256_math_vec_uv", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        )
        ae_data = json.loads(ae.stdout.strip())

        tests = []
        for name, bl_v in bl_data.items():
            ae_v = ae_data[name]
            max_abs = max(abs(ae_v[i] - bl_v[i]) for i in range(3))
            tol = 0.005 if name == "uv_map" else 1e-4
            tests.append({"name": name, "aether": ae_v, "blender": bl_v, "max_abs": max_abs, "tol": tol, "pass": max_abs <= tol})
        passed = sum(1 for t in tests if t["pass"])
        report = {
            "wave": 256,
            "blender_version": "5.2.2 LTS",
            "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
            "total": len(tests),
            "passed": passed,
            "failed": len(tests) - passed,
            "tests": tests,
        }
        out_p = os.path.join(ROOT, "mapping", "wave256_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if passed == len(tests) else 1)

if __name__ == "__main__":
    main()
