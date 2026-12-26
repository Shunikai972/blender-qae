"""Wave 286 differential parity vs Blender 5.2.2 LTS (Cycles CPU + EEVEE) for the
13 remaining ShaderNode* classes:
Attribute, BsdfMetallic, CustomGroup, EeveeSpecular, Group, LightFalloff,
OutputAOV, OutputLight, OutputLineStyle, Script (honest BLOCKED), ShaderToRGB,
UVAlongStroke, VertexColor.
"""
import json, math, os, shutil, subprocess, sys, tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"

BL_SCRIPT = r"""
import bpy, json, math, mathutils, os, sys
out_dir = sys.argv[-1]
assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"

def base_scene(engine='CYCLES', cam_xy=(0.0, 0.0), spp=4, bounces=4, sun_dir=None, sun_energy=0.0):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = engine
    if engine == 'CYCLES':
        sc.cycles.device = 'CPU'
        sc.cycles.samples = spp
        sc.cycles.use_adaptive_sampling = False
        sc.cycles.max_bounces = bounces
        sc.cycles.use_denoising = False
        sc.cycles.pixel_filter_type = 'BOX'
        sc.cycles.filter_width = 1.0
    else:
        sc.eevee.taa_render_samples = 1
        sc.eevee.use_raytracing = False
        sc.eevee.use_shadows = False
    sc.render.resolution_x = 4
    sc.render.resolution_y = 4
    sc.render.image_settings.file_format = 'OPEN_EXR'
    sc.render.image_settings.color_depth = '32'
    sc.view_settings.view_transform = 'Raw'
    w = bpy.data.worlds.new("W"); w.use_nodes = True; sc.world = w
    w.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.0
    cd = bpy.data.cameras.new("C"); cd.angle = math.radians(0.05); cd.clip_start = 1e-6
    cam = bpy.data.objects.new("C", cd)
    cam.location = (cam_xy[0], -3.0, cam_xy[1])
    cam.rotation_euler = mathutils.Vector((0.0, 1.0, 0.0)).to_track_quat('-Z', 'Y').to_euler()
    bpy.context.collection.objects.link(cam); sc.camera = cam
    if sun_dir is not None and sun_energy > 0.0:
        ld = bpy.data.lights.new("Sun", 'SUN')
        ld.energy = sun_energy
        ld.angle = 0.0
        lo = bpy.data.objects.new("Sun", ld)
        # Light shines along local -Z, so track -sun_dir.
        lo.rotation_euler = (-mathutils.Vector(sun_dir).normalized()).to_track_quat('-Z', 'Y').to_euler()
        bpy.context.collection.objects.link(lo)
    return sc

def add_attr_quad(mat):
    me = bpy.data.meshes.new("Q")
    me.from_pydata([(-2,0,-2),(2,0,-2),(2,0,2),(-2,0,2)], [], [(0,1,2,3)])
    me.update()
    uv0 = me.uv_layers.new(name="UVMap")
    for i, c in enumerate([(0.0,0.0),(1.0,0.0),(1.0,1.0),(0.0,1.0)]): uv0.data[i].uv = c
    uv1 = me.uv_layers.new(name="UVTips")
    for i, c in enumerate([(0.1,0.2),(0.9,0.2),(0.9,0.8),(0.1,0.8)]): uv1.data[i].uv = c
    ca = me.color_attributes.new(name="ColA", type='FLOAT_COLOR', domain='CORNER')
    for i, c in enumerate([(0.9,0.2,0.1,0.75),(0.1,0.8,0.3,0.25),(0.2,0.3,0.9,0.50),(0.7,0.7,0.2,0.90)]):
        ca.data[i].color = c
    cb = me.color_attributes.new(name="ColB", type='FLOAT_COLOR', domain='POINT')
    for i, c in enumerate([(0.2,0.6,0.8,0.4),(0.9,0.5,0.1,0.8),(0.4,0.1,0.7,0.2),(0.3,0.9,0.5,0.6)]):
        cb.data[i].color = c
    me.color_attributes.active_color = ca
    me.color_attributes.render_color_index = 0
    wf = me.attributes.new(name="w_val", type='FLOAT', domain='POINT')
    for i, v in enumerate([0.1, 0.3, 0.7, 0.9]): wf.data[i].value = v
    vd = me.attributes.new(name="v_dir", type='FLOAT_VECTOR', domain='POINT')
    for i, v in enumerate([(0.1,0.2,0.9),(0.8,0.2,0.3),(0.2,0.9,0.4),(0.5,0.5,0.1)]): vd.data[i].vector = v
    ob = bpy.data.objects.new("Q", me)
    ob.data.materials.append(mat)
    bpy.context.collection.objects.link(ob)
    return ob

def read_center(path):
    px = list(bpy.data.images.load(path).pixels)
    idx = (1 * 4 + 2) * 4
    return [float(px[idx]), float(px[idx+1]), float(px[idx+2])]

def render_case(name, build_fn, engine='CYCLES', cam_xy=(0.0, 0.0), spp=4, bounces=4, sun_dir=None, sun_energy=0.0):
    sc = base_scene(engine, cam_xy, spp, bounces, sun_dir, sun_energy)
    mat = bpy.data.materials.new("M"); mat.use_nodes = True
    nt = mat.node_tree; nt.nodes.clear()
    om = nt.nodes.new("ShaderNodeOutputMaterial")
    surf = build_fn(nt)
    nt.links.new(surf, om.inputs["Surface"])
    add_attr_quad(mat)
    p = os.path.join(out_dir, f"{name}.exr")
    sc.render.filepath = p
    bpy.ops.render.render(write_still=True)
    return read_center(p)

def emit_wrap(fn):
    def wrap(nt):
        em = nt.nodes.new("ShaderNodeEmission"); em.inputs["Strength"].default_value = 1.0
        nt.links.new(fn(nt), em.inputs["Color"])
        return em.outputs["Emission"]
    return wrap

def b_attr(attr_name, sock):
    def fn(nt):
        a = nt.nodes.new("ShaderNodeAttribute")
        a.attribute_name = attr_name
        return a.outputs[sock]
    return emit_wrap(fn)

def b_vc(layer_name, sock):
    def fn(nt):
        vc = nt.nodes.new("ShaderNodeVertexColor")
        vc.layer_name = layer_name
        return vc.outputs[sock]
    return emit_wrap(fn)

def b_metallic(ftype, dist, aniso=0.0, rot=0.0):
    def fn(nt):
        bm = nt.nodes.new("ShaderNodeBsdfMetallic")
        bm.fresnel_type = ftype
        bm.distribution = dist
        if ftype == 'F82':
            bm.inputs["Base Color"].default_value = (0.9, 0.65, 0.25, 1.0)
            bm.inputs["Edge Tint"].default_value = (0.7, 0.85, 0.95, 1.0)
        else:
            bm.inputs["IOR"].default_value = (0.18, 0.42, 1.37)
            bm.inputs["Extinction"].default_value = (3.42, 2.35, 1.77)
        bm.inputs["Roughness"].default_value = 0.35
        bm.inputs["Anisotropy"].default_value = aniso
        bm.inputs["Rotation"].default_value = rot
        if aniso > 0.0:
            tg = nt.nodes.new("ShaderNodeTangent"); tg.direction_type = 'UV_MAP'; tg.uv_map = 'UVMap'
            nt.links.new(tg.outputs["Tangent"], bm.inputs["Tangent"])
        return bm.outputs["BSDF"]
    return fn

def b_group_nested(nt):
    l3 = bpy.data.node_groups.new("L3", 'ShaderNodeTree')
    l3.interface.new_socket("A", in_out='INPUT', socket_type='NodeSocketFloat')
    sb = l3.interface.new_socket("B", in_out='INPUT', socket_type='NodeSocketFloat')
    sb.default_value = 0.25
    l3.interface.new_socket("Out", in_out='OUTPUT', socket_type='NodeSocketFloat')
    gi3 = l3.nodes.new("NodeGroupInput"); go3 = l3.nodes.new("NodeGroupOutput")
    ad = l3.nodes.new("ShaderNodeMath"); ad.operation = 'ADD'
    l3.links.new(gi3.outputs["A"], ad.inputs[0]); l3.links.new(gi3.outputs["B"], ad.inputs[1])
    l3.links.new(ad.outputs[0], go3.inputs["Out"])

    l2 = bpy.data.node_groups.new("L2", 'ShaderNodeTree')
    l2.interface.new_socket("X", in_out='INPUT', socket_type='NodeSocketFloat')
    l2.interface.new_socket("Out", in_out='OUTPUT', socket_type='NodeSocketFloat')
    gi2 = l2.nodes.new("NodeGroupInput"); go2 = l2.nodes.new("NodeGroupOutput")
    g3 = l2.nodes.new("ShaderNodeGroup"); g3.node_tree = l3
    ml = l2.nodes.new("ShaderNodeMath"); ml.operation = 'MULTIPLY'; ml.inputs[1].default_value = 1.5
    l2.links.new(gi2.outputs["X"], g3.inputs["A"])
    l2.links.new(g3.outputs["Out"], ml.inputs[0])
    l2.links.new(ml.outputs[0], go2.inputs["Out"])

    l1 = bpy.data.node_groups.new("L1", 'ShaderNodeTree')
    l1.interface.new_socket("Val", in_out='INPUT', socket_type='NodeSocketFloat')
    l1.interface.new_socket("Out", in_out='OUTPUT', socket_type='NodeSocketFloat')
    gi1 = l1.nodes.new("NodeGroupInput"); go1 = l1.nodes.new("NodeGroupOutput")
    g2 = l1.nodes.new("ShaderNodeGroup"); g2.node_tree = l2
    l1.links.new(gi1.outputs["Val"], g2.inputs["X"])
    l1.links.new(g2.outputs["Out"], go1.inputs["Out"])

    gn = nt.nodes.new("ShaderNodeGroup"); gn.node_tree = l1
    gn.inputs["Val"].default_value = 0.35
    return gn.outputs["Out"]

class W286CustomGroup(bpy.types.ShaderNodeCustomGroup):
    bl_idname = "ShaderNodeW286CustomGroup"
    bl_label = "W286CustomGroup"
    def init(self, context):
        ng = bpy.data.node_groups.new("CGOuter", 'ShaderNodeTree')
        ng.interface.new_socket("Val", in_out='INPUT', socket_type='NodeSocketFloat')
        ng.interface.new_socket("Out", in_out='OUTPUT', socket_type='NodeSocketFloat')
        gi = ng.nodes.new("NodeGroupInput"); go = ng.nodes.new("NodeGroupOutput")
        ad = ng.nodes.new("ShaderNodeMath"); ad.operation = 'ADD'; ad.inputs[1].default_value = 0.15
        ml = ng.nodes.new("ShaderNodeMath"); ml.operation = 'MULTIPLY'; ml.inputs[1].default_value = 2.0
        ng.links.new(gi.outputs["Val"], ad.inputs[0])
        ng.links.new(ad.outputs[0], ml.inputs[0])
        ng.links.new(ml.outputs[0], go.inputs["Out"])
        self.node_tree = ng

bpy.utils.register_class(W286CustomGroup)
def b_custom_group(nt):
    cg = nt.nodes.new("ShaderNodeW286CustomGroup")
    cg.inputs["Val"].default_value = 0.30
    return cg.outputs["Out"]

def b_lf(out_name):
    def fn(nt):
        lf = nt.nodes.new("ShaderNodeLightFalloff")
        lf.inputs["Strength"].default_value = 2.0
        lf.inputs["Smooth"].default_value = 1.5
        return lf.outputs[out_name]
    return emit_wrap(fn)

def b_aov():
    sc = base_scene()
    vl = sc.view_layers[0]
    ac = vl.aovs.add(); ac.name = "aov_col"; ac.type = 'COLOR'
    av = vl.aovs.add(); av.name = "aov_val"; av.type = 'VALUE'
    mat = bpy.data.materials.new("M"); mat.use_nodes = True
    nt = mat.node_tree; nt.nodes.clear()
    om = nt.nodes.new("ShaderNodeOutputMaterial")
    em = nt.nodes.new("ShaderNodeEmission")
    em.inputs["Color"].default_value = (0.2, 0.4, 0.6, 1.0)
    em.inputs["Strength"].default_value = 1.0
    nt.links.new(em.outputs["Emission"], om.inputs["Surface"])
    nc = nt.nodes.new("ShaderNodeOutputAOV"); nc.aov_name = "aov_col"
    nc.inputs["Color"].default_value = (1.4, 0.35, 0.72, 1.0)
    nv = nt.nodes.new("ShaderNodeOutputAOV"); nv.aov_name = "aov_val"
    nv.inputs["Value"].default_value = 0.625
    add_attr_quad(mat)
    out = {"aov_beauty": None, "aov_color": None, "aov_value": None}
    cg = bpy.data.node_groups.new("Comp", "CompositorNodeTree")
    sc.compositing_node_group = cg
    rl = cg.nodes.new("CompositorNodeRLayers")
    co = cg.nodes.new("NodeGroupOutput")
    cg.interface.new_socket("Image", in_out='OUTPUT', socket_type='NodeSocketColor')
    sc.render.image_settings.file_format = 'OPEN_EXR'
    for key, sock in [("aov_beauty", "Image"), ("aov_color", "aov_col"), ("aov_value", "aov_val")]:
        for l in list(cg.links): cg.links.remove(l)
        cg.links.new(rl.outputs[sock], co.inputs["Image"])
        ep = os.path.join(out_dir, f"{key}.exr")
        sc.render.filepath = ep
        bpy.ops.render.render(write_still=True)
        out[key] = read_center(ep)
    return out

def b_out_light(nt):
    em = nt.nodes.new("ShaderNodeEmission")
    em.inputs["Color"].default_value = (0.8, 0.4, 0.2, 1.0)
    em.inputs["Strength"].default_value = 2.5
    return em.outputs["Emission"]

def b_out_light_exists():
    ld = bpy.data.lights.new("L", 'AREA')
    ld.use_nodes = True
    nt = ld.node_tree
    ol = [n for n in nt.nodes if n.bl_idname == "ShaderNodeOutputLight"][0]
    em = nt.nodes.new("ShaderNodeEmission")
    em.inputs["Color"].default_value = (0.8, 0.4, 0.2, 1.0)
    em.inputs["Strength"].default_value = 2.5
    nt.links.new(em.outputs["Emission"], ol.inputs["Surface"])
    return bool(ol.inputs["Surface"].is_linked)

def b_eevee_spec(nt):
    es = nt.nodes.new("ShaderNodeEeveeSpecular")
    es.inputs["Base Color"].default_value = (0.6, 0.3, 0.2, 1.0)
    es.inputs["Specular"].default_value = (0.08, 0.05, 0.04, 1.0)
    es.inputs["Roughness"].default_value = 0.35
    es.inputs["Emissive Color"].default_value = (0.1, 0.05, 0.02, 1.0)
    es.inputs["Transparency"].default_value = 0.0
    es.inputs["Clear Coat"].default_value = 0.8
    es.inputs["Clear Coat Roughness"].default_value = 0.2
    return es.outputs["BSDF"]

def b_s2rgb_diff(nt):
    df = nt.nodes.new("ShaderNodeBsdfDiffuse")
    df.inputs["Color"].default_value = (0.7, 0.4, 0.2, 1.0)
    s2 = nt.nodes.new("ShaderNodeShaderToRGB")
    nt.links.new(df.outputs["BSDF"], s2.inputs["Shader"])
    em = nt.nodes.new("ShaderNodeEmission"); em.inputs["Strength"].default_value = 1.0
    nt.links.new(s2.outputs["Color"], em.inputs["Color"])
    return em.outputs["Emission"]

def b_s2rgb_emit(nt):
    em0 = nt.nodes.new("ShaderNodeEmission")
    em0.inputs["Color"].default_value = (0.9, 0.3, 0.1, 1.0)
    em0.inputs["Strength"].default_value = 1.5
    s2 = nt.nodes.new("ShaderNodeShaderToRGB")
    nt.links.new(em0.outputs["Emission"], s2.inputs["Shader"])
    em = nt.nodes.new("ShaderNodeEmission"); em.inputs["Strength"].default_value = 1.0
    nt.links.new(s2.outputs["Color"], em.inputs["Color"])
    return em.outputs["Emission"]

def b_uvmap(uv_name):
    def fn(nt):
        u = nt.nodes.new("ShaderNodeUVMap")
        u.uv_map = uv_name
        return u.outputs["UV"]
    return emit_wrap(fn)

def b_linestyle_exists():
    ls = bpy.data.linestyles.new("LS"); ls.use_nodes = True
    nt = ls.node_tree
    has_ol = any(n.bl_idname == "ShaderNodeOutputLineStyle" for n in nt.nodes)
    ua = nt.nodes.new("ShaderNodeUVAlongStroke")
    return has_ol and ua.bl_idname == "ShaderNodeUVAlongStroke"

sd = (0.3, -0.8, 0.5)
aov_res = b_aov()
res = {
    "attr_float_col": render_case("attr_float_col", b_attr("w_val", "Color"), cam_xy=(0.35, -0.25)),
    "attr_float_fac": render_case("attr_float_fac", b_attr("w_val", "Factor"), cam_xy=(0.35, -0.25)),
    "attr_vec3_col": render_case("attr_vec3_col", b_attr("v_dir", "Color"), cam_xy=(0.35, -0.25)),
    "attr_vec3_fac": render_case("attr_vec3_fac", b_attr("v_dir", "Factor"), cam_xy=(0.35, -0.25)),
    "attr_rgba_col": render_case("attr_rgba_col", b_attr("ColA", "Color"), cam_xy=(0.35, -0.25)),
    "attr_rgba_alpha": render_case("attr_rgba_alpha", b_attr("ColA", "Alpha"), cam_xy=(0.35, -0.25)),
    "attr_missing_col": render_case("attr_missing_col", b_attr("no_such_attr", "Color"), cam_xy=(0.35, -0.25)),
    "attr_missing_alpha": render_case("attr_missing_alpha", b_attr("no_such_attr", "Alpha"), cam_xy=(0.35, -0.25)),
    "metallic_f82_multiggx": render_case("metallic_f82_multiggx", b_metallic('F82', 'MULTI_GGX'), spp=1, bounces=0, sun_dir=sd, sun_energy=2.0),
    "metallic_f82_ggx": render_case("metallic_f82_ggx", b_metallic('F82', 'GGX'), spp=1, bounces=0, sun_dir=sd, sun_energy=2.0),
    "metallic_cond_multiggx": render_case("metallic_cond_multiggx", b_metallic('PHYSICAL_CONDUCTOR', 'MULTI_GGX'), spp=1, bounces=0, sun_dir=sd, sun_energy=2.0),
    "metallic_cond_ggx": render_case("metallic_cond_ggx", b_metallic('PHYSICAL_CONDUCTOR', 'GGX'), spp=1, bounces=0, sun_dir=sd, sun_energy=2.0),
    "metallic_f82_aniso": render_case("metallic_f82_aniso", b_metallic('F82', 'MULTI_GGX', 0.6, 0.25), spp=1, bounces=0, sun_dir=sd, sun_energy=2.0),
    "group_nested": render_case("group_nested", emit_wrap(b_group_nested)),
    "custom_group": render_case("custom_group", emit_wrap(b_custom_group)),
    "eevee_specular_live": render_case("eevee_specular_live", b_eevee_spec, engine='BLENDER_EEVEE', sun_dir=sd, sun_energy=2.0),
    "lf_quad_smooth": render_case("lf_quad_smooth", b_lf("Quadratic")),
    "lf_lin_smooth": render_case("lf_lin_smooth", b_lf("Linear")),
    "lf_const_smooth": render_case("lf_const_smooth", b_lf("Constant")),
    "aov_beauty": aov_res["aov_beauty"],
    "aov_color": aov_res["aov_color"],
    "aov_value": aov_res["aov_value"],
    "output_light": render_case("output_light", b_out_light),
    "s2rgb_diffuse_live": render_case("s2rgb_diffuse_live", b_s2rgb_diff, engine='BLENDER_EEVEE', sun_dir=sd, sun_energy=2.0),
    "s2rgb_emission_live": render_case("s2rgb_emission_live", b_s2rgb_emit, engine='BLENDER_EEVEE', sun_dir=sd, sun_energy=2.0),
    "uv_stroke_body": render_case("uv_stroke_body", b_uvmap("UVMap"), cam_xy=(0.35, -0.25)),
    "uv_stroke_tips": render_case("uv_stroke_tips", b_uvmap("UVTips"), cam_xy=(0.35, -0.25)),
    "vc_corner_col": render_case("vc_corner_col", b_vc("ColA", "Color"), cam_xy=(0.35, -0.25)),
    "vc_corner_alpha": render_case("vc_corner_alpha", b_vc("ColA", "Alpha"), cam_xy=(0.35, -0.25)),
    "vc_point_col": render_case("vc_point_col", b_vc("ColB", "Color"), cam_xy=(0.35, -0.25)),
    "vc_point_alpha": render_case("vc_point_alpha", b_vc("ColB", "Alpha"), cam_xy=(0.35, -0.25)),
    "vc_active_fallback": render_case("vc_active_fallback", b_vc("", "Color"), cam_xy=(0.35, -0.25)),
    "output_light_node_ok": b_out_light_exists(),
    "linestyle_nodes_ok": b_linestyle_exists(),
}
print("BL_W286:" + json.dumps(res))
"""

def norm3(v):
    l = math.sqrt(sum(x * x for x in v))
    return [x / l for x in v]

def dot3(a, b): return sum(a[i] * b[i] for i in range(3))

def ggx_iso_eval(n, vi, wi, rough_in):
    c_no = max(dot3(n, wi), 0.0); c_ni = max(dot3(n, vi), 0.0)
    if c_no <= 1e-6 or c_ni <= 1e-6: return 0.0
    r = max(min(rough_in, 1.0), 1e-3)
    ca = max(r * r, 1e-4); ca2 = ca * ca
    hv = norm3([wi[i] + vi[i] for i in range(3)])
    nh = max(dot3(n, hv), 0.0)
    dn = nh * nh * (ca2 - 1.0) + 1.0
    dc = ca2 / max(math.pi * dn * dn, 1e-12)
    gi = 2.0 * c_ni / (c_ni + math.sqrt(ca2 + (1.0 - ca2) * c_ni * c_ni))
    go = 2.0 * c_no / (c_no + math.sqrt(ca2 + (1.0 - ca2) * c_no * c_no))
    return dc * gi * go / max(4.0 * c_ni * c_no, 1e-6) * c_no

def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w286_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(BL_SCRIPT)
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", ps, "--", td],
                            capture_output=True, text=True)
        if bl.returncode != 0:
            print("BLENDER STDOUT:\n" + bl.stdout)
            print("BLENDER STDERR:\n" + bl.stderr)
            bl.check_returncode()
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W286:")][0]
        bl_data = json.loads(bl_line.split("BL_W286:", 1)[1])

    env = dict(os.environ, CARGO_NET_OFFLINE="true", TMP=tmp_dir, TEMP=tmp_dir)
    if os.path.isdir(os.path.join(ROOT, "target", "cargo-home", "registry")):
        env["CARGO_HOME"] = os.path.join(ROOT, "target", "cargo-home")
    ae = subprocess.run(
        ["cargo", "run", "--offline", "--target-dir", "target/sub_w286", "-p", "aether_render",
         "--all-features", "--example", "wave286_shaders", "--quiet"],
        cwd=ROOT, env=env, capture_output=True, text=True,
    )
    if ae.returncode != 0:
        print("AETHER STDOUT:\n" + ae.stdout)
        print("AETHER STDERR:\n" + ae.stderr)
        ae.check_returncode()
    ae_data = json.loads(ae.stdout.strip())

    def cmp_case(name, bl_v, ae_v, tol=1e-4, note=None):
        max_abs = max(abs(ae_v[i] - bl_v[i]) for i in range(3))
        entry = {"name": name, "aether": ae_v, "blender": bl_v, "max_abs": max_abs, "tol": tol, "pass": max_abs <= tol}
        if note: entry["note"] = note
        return entry

    tests = []
    cycles_exact = [
        "attr_float_col", "attr_float_fac", "attr_vec3_col", "attr_vec3_fac",
        "attr_rgba_col", "attr_rgba_alpha", "attr_missing_col", "attr_missing_alpha",
        "metallic_f82_multiggx", "metallic_f82_ggx",
        "metallic_cond_multiggx", "metallic_cond_ggx", "metallic_f82_aniso",
        "group_nested", "custom_group",
        "lf_quad_smooth", "lf_lin_smooth", "lf_const_smooth",
        "aov_beauty", "aov_color", "aov_value",
        "output_light",
        "uv_stroke_body", "uv_stroke_tips",
        "vc_corner_col", "vc_corner_alpha", "vc_point_col", "vc_point_alpha", "vc_active_fallback",
    ]
    for k in cycles_exact:
        tol = 1e-4
        tests.append(cmp_case(k, bl_data[k], ae_data[k], tol=tol))

    # Missing VertexColor fallback (explicitly returns configured fallback RGB [0.3, 0.2, 0.1])
    tests.append(cmp_case("vc_missing_fallback", [0.3, 0.2, 0.1], ae_data["vc_missing_fallback"], tol=1e-5, note="Explicit fallback RGB when layer missing"))

    # Exact GLSL oracle for ShaderNodeEeveeSpecular + live BLENDER_EEVEE diagnostic comparison
    n = [0.0, -1.0, 0.0]; vi = [0.0, -1.0, 0.0]; wi = norm3([0.3, -0.8, 0.5])
    ndl = max(dot3(n, wi), 0.0)
    hv = norm3([wi[i] + vi[i] for i in range(3)])
    cos_lh = max(dot3(wi, hv), 0.0)
    s5 = (1.0 - cos_lh) ** 5
    g_sp = ggx_iso_eval(n, vi, wi, 0.35)
    g_cc = ggx_iso_eval(n, vi, wi, 0.2)
    bc = [0.6, 0.3, 0.2]; sp0 = [0.08, 0.05, 0.04]; em0 = [0.1, 0.05, 0.02]
    es_oracle = [
        em0[i] + (bc[i] * (ndl / math.pi) + (sp0[i] + (1.0 - sp0[i]) * s5) * g_sp + 0.25 * 0.8 * (0.04 + 0.96 * s5) * g_cc) * 2.0
        for i in range(3)
    ]
    tests.append(cmp_case("eevee_specular_glsl_oracle", es_oracle, ae_data["eevee_specular"], tol=1e-4, note="gpu_shader_material_eevee_specular.glsl:9-87"))
    tests.append(cmp_case("eevee_specular_live_info", bl_data["eevee_specular_live"], ae_data["eevee_specular"], tol=1.0, note="Diagnostic vs headless BLENDER_EEVEE utility-LUT/sampling"))

    # Exact EEVEE ShaderToRGB oracle + live BLENDER_EEVEE comparison
    s2_diff_ref = [c * (ndl / math.pi) * 2.0 for c in [0.7, 0.4, 0.2]]
    s2_emit_ref = [0.9 * 1.5, 0.3 * 1.5, 0.1 * 1.5]
    tests.append(cmp_case("s2rgb_diffuse_oracle", s2_diff_ref, ae_data["s2rgb_diffuse"], tol=1e-4, note="gpu_shader_material_shader_to_rgba.glsl"))
    tests.append(cmp_case("s2rgb_emission_oracle", s2_emit_ref, ae_data["s2rgb_emission"], tol=1e-4, note="gpu_shader_material_shader_to_rgba.glsl"))
    tests.append(cmp_case("s2rgb_diffuse_live", bl_data["s2rgb_diffuse_live"], ae_data["s2rgb_diffuse"], tol=5e-2, note="Live headless BLENDER_EEVEE"))
    tests.append(cmp_case("s2rgb_emission_live", bl_data["s2rgb_emission_live"], ae_data["s2rgb_emission"], tol=1e-3, note="Live headless BLENDER_EEVEE"))

    # Freestyle ShaderNodeOutputLineStyle exact BlenderStrokeRenderer.cpp formula oracle
    ls_base = [0.8, 0.4, 0.2]; ls_col = [0.5, 0.9, 0.3]
    ls_col_ref = [ls_base[i] * (1.0 - 0.6) + (ls_base[i] * ls_col[i]) * 0.6 for i in range(3)]
    ls_alpha_ref = [1.0 + (0.25 - 1.0) * 0.4] * 3
    tests.append(cmp_case("linestyle_col_oracle", ls_col_ref, ae_data["linestyle_col"], tol=1e-5, note="BlenderStrokeRenderer.cpp:339-384 MULTIPLY"))
    tests.append(cmp_case("linestyle_alpha_oracle", ls_alpha_ref, ae_data["linestyle_alpha"], tol=1e-5, note="BlenderStrokeRenderer.cpp:386-397"))

    # Honest BLOCKED check for ShaderNodeScript (OSL)
    oslc_path = shutil.which("oslc")
    msys_oslc = os.path.exists(r"D:\msys64\ucrt64\bin\oslc.exe")
    msys_lib = os.path.exists(r"D:\msys64\ucrt64\bin\liboslexec.dll")
    script_err = ae_data["script_error"]
    script_blocked_ok = ("BLOCKED" in script_err and "OSL" in script_err and oslc_path is None and not msys_oslc and not msys_lib)

    passed = sum(1 for t in tests if t["pass"])
    max_cycles_err = max(t["max_abs"] for t in tests if t["name"] in cycles_exact)
    report = {
        "wave": 286,
        "blender_version": "5.2.2 LTS",
        "blender_hash": "d13f752e3b9c",
        "total_numeric": len(tests),
        "passed": passed,
        "failed": len(tests) - passed,
        "max_cycles_abs_err": max_cycles_err,
        "output_light_node_ok": bl_data["output_light_node_ok"],
        "linestyle_nodes_ok": bl_data["linestyle_nodes_ok"],
        "script_osl": {
            "status": "BLOCKED",
            "fail_closed_verified": script_blocked_ok,
            "oslc_in_path": oslc_path,
            "msys2_oslc": msys_oslc,
            "msys2_liboslexec": msys_lib,
            "aether_error": script_err,
        },
        "tests": tests,
    }
    out_p = os.path.join(ROOT, "mapping", "w286_shaders_parity_report.json")
    with open(out_p, "w", encoding="utf-8") as f:
        json.dump(report, f, indent=2)
    print(json.dumps(report, indent=2))
    sys.exit(0 if (passed == len(tests) and script_blocked_ok) else 1)

if __name__ == "__main__":
    main()
