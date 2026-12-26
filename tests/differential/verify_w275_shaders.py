"""Wave 275 differential parity vs Blender 5.2.2 LTS Cycles:
NormalVec, FloatCurve (inside + extrap), RgbCurve, VectorCurve,
Tangent (UVMap + Radial Z), HairInfo, PointInfo, BsdfRayPortal,
VolumeCoefficients (homogeneous absorption + emission + backplane),
and EeveeSpecular smoke (EEVEE-only, no Cycles SVM).
"""
import json, math, os, subprocess, sys, tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"

BL_SCRIPT = r"""
import bpy, json, math, mathutils, os, sys
out_dir = sys.argv[-1]
assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"

def base_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.samples = 4
    sc.cycles.use_adaptive_sampling = False
    sc.cycles.max_bounces = 4
    sc.cycles.volume_bounces = 0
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
    cam = bpy.data.objects.new("C", cd)
    cam.location = (0.0, -3.0, 0.0)
    cam.rotation_euler = mathutils.Vector((0.0, 1.0, 0.0)).to_track_quat('-Z', 'Y').to_euler()
    bpy.context.collection.objects.link(cam); sc.camera = cam
    return sc

def add_plane(name, cx, cy, cz, h, mat):
    me = bpy.data.meshes.new(name)
    me.from_pydata([(cx-h, cy, cz-h), (cx+h, cy, cz-h), (cx+h, cy, cz+h), (cx-h, cy, cz+h)], [], [(0, 3, 2, 1)])
    me.update()
    uv = me.uv_layers.new(name="UVMap")
    for li, c in enumerate([(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)]):
        uv.data[li].uv = c
    ob = bpy.data.objects.new(name, me)
    ob.data.materials.append(mat)
    bpy.context.collection.objects.link(ob)
    return ob

def render_out(sc, name):
    p = os.path.join(out_dir, f"{name}.exr")
    sc.render.filepath = p
    bpy.ops.render.render(write_still=True)
    px = list(bpy.data.images.load(p).pixels)
    idx = (1 * 4 + 2) * 4
    return [float(px[idx]), float(px[idx+1]), float(px[idx+2])]

def render_case(name, build_fn, remap=None):
    sc = base_scene()
    mat = bpy.data.materials.new("M"); mat.use_nodes = True
    nt = mat.node_tree; nt.nodes.clear()
    om = nt.nodes.new("ShaderNodeOutputMaterial")
    em = nt.nodes.new("ShaderNodeEmission"); em.inputs["Strength"].default_value = 1.0
    out_sock = build_fn(nt)
    if remap is not None:
        lo, hi = remap
        mr = nt.nodes.new("ShaderNodeMapRange"); mr.data_type = 'FLOAT_VECTOR'; mr.clamp = True
        mr.inputs["From Min"].default_value = (lo, lo, lo)
        mr.inputs["From Max"].default_value = (hi, hi, hi)
        mr.inputs["To Min"].default_value = (0.0, 0.0, 0.0)
        mr.inputs["To Max"].default_value = (1.0, 1.0, 1.0)
        nt.links.new(out_sock, mr.inputs["Vector"])
        nt.links.new(mr.outputs["Vector"], em.inputs["Color"])
    else:
        nt.links.new(out_sock, em.inputs["Color"])
    nt.links.new(em.outputs["Emission"], om.inputs["Surface"])
    add_plane("P", 0.0, 0.0, 0.0, 2.0, mat)
    return render_out(sc, name)

def b_normal_vec(nt):
    n = nt.nodes.new("ShaderNodeNormal")
    d = mathutils.Vector((0.3, -0.4, 0.8)).normalized()
    n.outputs["Normal"].default_value = (d.x, d.y, d.z)
    return n.outputs["Normal"]

def b_normal_dot(nt):
    n = nt.nodes.new("ShaderNodeNormal")
    d = mathutils.Vector((0.3, -0.4, 0.8)).normalized()
    n.outputs["Normal"].default_value = (d.x, d.y, d.z)
    n.inputs["Normal"].default_value = (-0.2, 0.7, 0.5)
    return n.outputs["Dot"]

def b_float_curve(val, fac, vec_end=False):
    def fn(nt):
        n = nt.nodes.new("ShaderNodeFloatCurve")
        n.inputs["Factor"].default_value = fac
        if vec_end:
            # Non-constant input (1e-6 * Object.Z + val) prevents Cycles constant-folding BKE_curvemap_evaluateF
            # while suppressing subpixel jitter to ~1e-8 so this checks the SVM float_ramp_lookup LUT path cleanly.
            tc = nt.nodes.new("ShaderNodeTexCoord")
            sep = nt.nodes.new("ShaderNodeSeparateXYZ")
            mul = nt.nodes.new("ShaderNodeMath")
            mul.operation = 'MULTIPLY'
            mul.inputs[1].default_value = 1e-6
            add = nt.nodes.new("ShaderNodeMath")
            add.operation = 'ADD'
            add.inputs[1].default_value = val
            nt.links.new(tc.outputs["Object"], sep.inputs["Vector"])
            nt.links.new(sep.outputs["Z"], mul.inputs[0])
            nt.links.new(mul.outputs["Value"], add.inputs[0])
            nt.links.new(add.outputs["Value"], n.inputs["Value"])
        else:
            n.inputs["Value"].default_value = val
        m = n.mapping
        m.use_clip = False
        m.extend = 'EXTRAPOLATED'
        c = m.curves[0]
        c.points[0].location = (0.0, 0.05)
        c.points[1].location = (1.0, 0.92)
        if vec_end:
            c.points[1].handle_type = 'VECTOR'
        c.points.new(0.35, 0.65)
        c.points.new(0.75, 0.25)
        m.update()
        return n.outputs["Value"]
    return fn

def b_rgb_curve(nt):
    n = nt.nodes.new("ShaderNodeRGBCurve")
    n.inputs["Fac"].default_value = 0.85
    n.inputs["Color"].default_value = (0.25, 0.55, 0.82, 1.0)
    m = n.mapping
    m.extend = 'EXTRAPOLATED'
    cc = m.curves[3]
    cc.points[0].location = (0.0, 0.05)
    cc.points[1].location = (1.0, 0.98)
    cc.points.new(0.4, 0.25)
    cc.points.new(0.75, 0.88)
    cr = m.curves[0]
    p = cr.points.new(0.5, 0.72); p.handle_type = 'VECTOR'
    cg = m.curves[1]
    cg.points[1].location = (1.0, 0.9)
    cg.points.new(0.35, 0.55)
    m.update()
    return n.outputs["Color"]

def b_vec_curve(nt):
    n = nt.nodes.new("ShaderNodeVectorCurve")
    n.inputs["Fac"].default_value = 0.9
    n.inputs["Vector"].default_value = (-0.3, 0.4, 0.7)
    m = n.mapping
    m.extend = 'EXTRAPOLATED'
    cx = m.curves[0]
    cx.points[0].location = (-1.0, -0.8)
    cx.points[1].location = (1.0, 0.9)
    cx.points.new(0.0, 0.3)
    cy = m.curves[1]
    cy.points[1].location = (1.0, 0.85)
    p = cy.points.new(0.2, -0.4); p.handle_type = 'VECTOR'
    m.update()
    return n.outputs["Vector"]

def b_tangent_uv(nt):
    n = nt.nodes.new("ShaderNodeTangent")
    n.direction_type = 'UV_MAP'
    n.uv_map = 'UVMap'
    return n.outputs["Tangent"]

def b_hair_info(nt):
    n = nt.nodes.new("ShaderNodeHairInfo")
    return n.outputs["Thickness"]

def b_point_info(nt):
    n = nt.nodes.new("ShaderNodePointInfo")
    return n.outputs["Radius"]

def render_ray_portal():
    sc = base_scene()
    mp = bpy.data.materials.new("Portal"); mp.use_nodes = True
    nt = mp.node_tree; nt.nodes.clear()
    om = nt.nodes.new("ShaderNodeOutputMaterial")
    rp = nt.nodes.new("ShaderNodeBsdfRayPortal")
    rp.inputs["Color"].default_value = (0.5, 0.8, 1.0, 1.0)
    pos_n = nt.nodes.new("ShaderNodeCombineXYZ")
    pos_n.inputs[0].default_value = 10.0; pos_n.inputs[1].default_value = -2.0; pos_n.inputs[2].default_value = 0.0
    dir_n = nt.nodes.new("ShaderNodeCombineXYZ")
    dir_n.inputs[0].default_value = 0.0; dir_n.inputs[1].default_value = 1.0; dir_n.inputs[2].default_value = 0.0
    nt.links.new(pos_n.outputs[0], rp.inputs["Position"])
    nt.links.new(dir_n.outputs[0], rp.inputs["Direction"])
    nt.links.new(rp.outputs["BSDF"], om.inputs["Surface"])
    add_plane("Portal", 0.0, 0.0, 0.0, 2.0, mp)

    mt = bpy.data.materials.new("Target"); mt.use_nodes = True
    nt2 = mt.node_tree; nt2.nodes.clear()
    om2 = nt2.nodes.new("ShaderNodeOutputMaterial")
    em2 = nt2.nodes.new("ShaderNodeEmission")
    em2.inputs["Color"].default_value = (2.0, 1.0, 0.5, 1.0)
    em2.inputs["Strength"].default_value = 1.0
    nt2.links.new(em2.outputs["Emission"], om2.inputs["Surface"])
    add_plane("Target", 10.0, 0.0, 0.0, 2.0, mt)
    return render_out(sc, "ray_portal")

def render_volume_coeff():
    sc = base_scene()
    mv = bpy.data.materials.new("Vol"); mv.use_nodes = True
    nt = mv.node_tree; nt.nodes.clear()
    om = nt.nodes.new("ShaderNodeOutputMaterial")
    vc = nt.nodes.new("ShaderNodeVolumeCoefficients")
    vc.inputs["Scatter Coefficients"].default_value = (0.0, 0.0, 0.0)
    vc.inputs["Absorption Coefficients"].default_value = (0.4, 0.8, 1.2)
    vc.inputs["Emission Coefficients"].default_value = (0.5, 0.2, 0.1)
    nt.links.new(vc.outputs["Volume"], om.inputs["Volume"])
    me = bpy.data.meshes.new("Box")
    cx, cy, cz, h = 0.0, 1.0, 0.0, 1.0
    me.from_pydata([
        (cx-h, cy-h, cz-h), (cx+h, cy-h, cz-h), (cx+h, cy+h, cz-h), (cx-h, cy+h, cz-h),
        (cx-h, cy-h, cz+h), (cx+h, cy-h, cz+h), (cx+h, cy+h, cz+h), (cx-h, cy+h, cz+h),
    ], [], [(0,3,2,1), (4,5,6,7), (0,1,5,4), (2,3,7,6), (0,4,7,3), (1,2,6,5)])
    me.update()
    ob = bpy.data.objects.new("Box", me); ob.data.materials.append(mv)
    bpy.context.collection.objects.link(ob)

    mb = bpy.data.materials.new("Back"); mb.use_nodes = True
    nt2 = mb.node_tree; nt2.nodes.clear()
    om2 = nt2.nodes.new("ShaderNodeOutputMaterial")
    em2 = nt2.nodes.new("ShaderNodeEmission")
    em2.inputs["Color"].default_value = (1.0, 1.0, 1.0, 1.0)
    em2.inputs["Strength"].default_value = 1.0
    nt2.links.new(em2.outputs["Emission"], om2.inputs["Surface"])
    add_plane("Back", 0.0, 2.5, 0.0, 3.0, mb)
    return render_out(sc, "volume_coefficients")

# Analytic reference for Tangent Radial Z at Generated=(0.3, 0.8, 0.5) on plane N=(0,-1,0):
# t = (-(0.8-0.5), 0.3-0.5, 0) = (-0.3, -0.2, 0); cross(N, normalize(cross(t, N))) -> (-1, 0, 0) remapped (-1,1)->(0,1) = (0, 0.5, 0.5)
res = {
    "normal_vec": render_case("normal_vec", b_normal_vec, (-1.0, 1.0)),
    "normal_dot": render_case("normal_dot", b_normal_dot, (-1.0, 1.0)),
    "float_curve_mod": render_case("float_curve_mod", b_float_curve(0.42, 0.8)),
    "float_curve_extrap": render_case("float_curve_extrap", b_float_curve(1.25, 1.0, vec_end=True), (0.0, 2.0)),
    "rgb_curve_mod": render_case("rgb_curve_mod", b_rgb_curve),
    "vector_curve_mod": render_case("vector_curve_mod", b_vec_curve, (-1.0, 1.0)),
    "tangent_uv": render_case("tangent_uv", b_tangent_uv, (-1.0, 1.0)),
    "hair_info": render_case("hair_info", b_hair_info),
    "point_info": render_case("point_info", b_point_info),
    "ray_portal": render_ray_portal(),
    "volume_coefficients": render_volume_coeff(),
}
print("BL_W275:" + json.dumps(res))
"""

def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w275_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(BL_SCRIPT)
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", ps, "--", td],
                            capture_output=True, text=True)
        if bl.returncode != 0:
            print("BLENDER STDOUT:\n" + bl.stdout)
            print("BLENDER STDERR:\n" + bl.stderr)
            bl.check_returncode()
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W275:")][0]
        bl_data = json.loads(bl_line.split("BL_W275:", 1)[1])

    env = dict(os.environ, CARGO_NET_OFFLINE="true", TMP=tmp_dir, TEMP=tmp_dir)
    if os.path.isdir(os.path.join(ROOT, "target", "cargo-home", "registry")):
        env["CARGO_HOME"] = os.path.join(ROOT, "target", "cargo-home")
    ae = subprocess.run(
        ["cargo", "run", "--offline", "--target-dir", "target/sub_comp", "-p", "aether_render",
         "--all-features", "--example", "wave275_shaders", "--quiet"],
        cwd=ROOT, env=env, check=True, capture_output=True, text=True,
    )
    ae_data = json.loads(ae.stdout.strip())

    tests = []
    for name, bl_v in bl_data.items():
        ae_v = ae_data[name]
        max_abs = max(abs(ae_v[i] - bl_v[i]) for i in range(3))
        tol = 1e-4
        tests.append({"name": name, "aether": ae_v, "blender": bl_v, "max_abs": max_abs, "tol": tol, "pass": max_abs <= tol})

    # Analytic check for Tangent Radial Z (Generated=(0.3,0.8,0.5), N=(0,-1,0) -> tangent=(-1,0,0) -> remapped=(0,0.5,0.5))
    tr_ae = ae_data["tangent_radial_z"]
    tr_ref = [0.0, 0.5, 0.5]
    tr_err = max(abs(tr_ae[i] - tr_ref[i]) for i in range(3))
    tests.append({"name": "tangent_radial_z_analytic", "aether": tr_ae, "blender": tr_ref, "max_abs": tr_err, "tol": 1e-4, "pass": tr_err <= 1e-4})

    # Smoke check for EeveeSpecular (EEVEE-only, no Cycles SVM)
    es = ae_data["eevee_specular"]
    es_ok = all(math.isfinite(x) and x >= 0.0 for x in es) and sum(es) > 0.01
    tests.append({"name": "eevee_specular_smoke", "aether": es, "note": "EEVEE-only (no Cycles SVM)", "pass": es_ok})

    passed = sum(1 for t in tests if t["pass"])
    report = {
        "wave": 275,
        "blender_version": "5.2.2 LTS",
        "blender_hash": "d13f752e3b9c",
        "total": len(tests),
        "passed": passed,
        "failed": len(tests) - passed,
        "tests": tests,
    }
    out_p = os.path.join(ROOT, "mapping", "w275_shaders_parity_report.json")
    with open(out_p, "w", encoding="utf-8") as f:
        json.dump(report, f, indent=2)
    print(json.dumps(report, indent=2))
    sys.exit(0 if passed == len(tests) else 1)

if __name__ == "__main__":
    main()
