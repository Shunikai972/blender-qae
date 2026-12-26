"""Wave 281 differential parity vs Blender 5.2.2 LTS Cycles:
LayerWeight (Facing 0.25/0.50/0.80 + Fresnel 0.50), Squeeze, TexChecker (+/-),
TexMagic (depth=2 & depth=5), MixRGB, ValToRGB, CombineXYZ/SeparateXYZ,
VolumeInfo & ParticleInfo defaults, and BsdfMetallic direct-sun smoke.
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
    cd = bpy.data.cameras.new("C"); cd.angle = math.radians(0.05)
    cam = bpy.data.objects.new("C", cd)
    cam.location = (0.0, -3.0, 0.0)
    cam.rotation_euler = mathutils.Vector((0.0, 1.0, 0.0)).to_track_quat('-Z', 'Y').to_euler()
    bpy.context.collection.objects.link(cam); sc.camera = cam
    return sc

def add_tilted_plane(name, nx, ny, nz, mat):
    n = mathutils.Vector((nx, ny, nz)).normalized()
    up = mathutils.Vector((0.0, 0.0, 1.0))
    u = up.cross(n).normalized()
    v = n.cross(u).normalized()
    h = 2.0
    def pt(su, sv): return tuple(u * (su * h) + v * (sv * h))
    me = bpy.data.meshes.new(name)
    me.from_pydata([pt(-1,-1), pt(1,-1), pt(1,1), pt(-1,1)], [], [(0,1,2,3)])
    me.update()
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

def render_case(name, nvec, build_fn):
    sc = base_scene()
    mat = bpy.data.materials.new("M"); mat.use_nodes = True
    nt = mat.node_tree; nt.nodes.clear()
    om = nt.nodes.new("ShaderNodeOutputMaterial")
    em = nt.nodes.new("ShaderNodeEmission"); em.inputs["Strength"].default_value = 1.0
    out_sock = build_fn(nt)
    nt.links.new(out_sock, em.inputs["Color"])
    nt.links.new(em.outputs["Emission"], om.inputs["Surface"])
    add_tilted_plane("P", nvec[0], nvec[1], nvec[2], mat)
    return render_out(sc, name)

def b_lw(blend, out_name):
    def fn(nt):
        n = nt.nodes.new("ShaderNodeLayerWeight")
        n.inputs["Blend"].default_value = blend
        return n.outputs[out_name]
    return fn

def b_squeeze(nt):
    n = nt.nodes.new("ShaderNodeSqueeze")
    n.inputs["Value"].default_value = 0.42
    n.inputs["Width"].default_value = 5.0
    n.inputs["Center"].default_value = 0.35
    return n.outputs["Value"]

def b_checker(c, scale):
    def fn(nt):
        v = nt.nodes.new("ShaderNodeCombineXYZ")
        v.inputs[0].default_value = c[0]; v.inputs[1].default_value = c[1]; v.inputs[2].default_value = c[2]
        n = nt.nodes.new("ShaderNodeTexChecker")
        n.inputs["Scale"].default_value = scale
        nt.links.new(v.outputs[0], n.inputs["Vector"])
        return n.outputs["Factor"]
    return fn

def b_magic(c, scale, depth, dist):
    def fn(nt):
        v = nt.nodes.new("ShaderNodeCombineXYZ")
        v.inputs[0].default_value = c[0]; v.inputs[1].default_value = c[1]; v.inputs[2].default_value = c[2]
        n = nt.nodes.new("ShaderNodeTexMagic")
        n.turbulence_depth = depth
        n.inputs["Scale"].default_value = scale
        n.inputs["Distortion"].default_value = dist
        nt.links.new(v.outputs[0], n.inputs["Vector"])
        return n.outputs["Color"]
    return fn

def b_mix_rgb(nt):
    n = nt.nodes.new("ShaderNodeMixRGB")
    n.blend_type = 'MIX'
    n.inputs["Factor"].default_value = 0.35
    n.inputs["Color1"].default_value = (0.8, 0.2, 0.1, 1.0)
    n.inputs["Color2"].default_value = (0.1, 0.5, 0.9, 1.0)
    return n.outputs["Color"]

def b_val_to_rgb(nt):
    n = nt.nodes.new("ShaderNodeValToRGB")
    n.inputs["Factor"].default_value = 0.32
    cr = n.color_ramp
    cr.interpolation = 'LINEAR'
    cr.elements[0].position = 0.0; cr.elements[0].color = (0.1, 0.2, 0.8, 1.0)
    cr.elements[1].position = 1.0; cr.elements[1].color = (0.2, 0.9, 0.4, 1.0)
    e = cr.elements.new(0.5); e.color = (0.9, 0.7, 0.1, 1.0)
    return n.outputs["Color"]

def b_combine_sep(nt):
    c = nt.nodes.new("ShaderNodeCombineXYZ")
    c.inputs[0].default_value = 0.25; c.inputs[1].default_value = 0.65; c.inputs[2].default_value = 0.85
    s = nt.nodes.new("ShaderNodeSeparateXYZ")
    nt.links.new(c.outputs[0], s.inputs["Vector"])
    return s.outputs["Y"]

def b_vol_info(nt):
    return nt.nodes.new("ShaderNodeVolumeInfo").outputs["Density"]

def b_part_info(nt):
    return nt.nodes.new("ShaderNodeParticleInfo").outputs["Size"]

res = {
    "lw_facing_025": render_case("lw_facing_025", (0.35, -0.8, 0.45), b_lw(0.25, "Facing")),
    "lw_facing_050": render_case("lw_facing_050", (0.35, -0.8, 0.45), b_lw(0.50, "Facing")),
    "lw_facing_080": render_case("lw_facing_080", (0.35, -0.8, 0.45), b_lw(0.80, "Facing")),
    "lw_fresnel_050": render_case("lw_fresnel_050", (0.35, -0.8, 0.45), b_lw(0.50, "Fresnel")),
    "checker_pos": render_case("checker_pos", (0.0, -1.0, 0.0), b_checker((0.15, 0.25, 0.0), 3.0)),
    "checker_neg": render_case("checker_neg", (0.0, -1.0, 0.0), b_checker((-0.15, 0.4, 0.1), 3.0)),
    "checker_one": render_case("checker_one", (0.0, -1.0, 0.0), b_checker((0.15, 0.25, 0.4), 3.0)),
    "magic_d2": render_case("magic_d2", (0.0, -1.0, 0.0), b_magic((0.12, 0.34, 0.56), 2.0, 2, 1.5)),
    "magic_d5": render_case("magic_d5", (0.0, -1.0, 0.0), b_magic((0.21, -0.17, 0.09), 1.5, 5, 1.2)),
    "mix_rgb": render_case("mix_rgb", (0.0, -1.0, 0.0), b_mix_rgb),
    "val_to_rgb": render_case("val_to_rgb", (0.0, -1.0, 0.0), b_val_to_rgb),
    "combine_sep_xyz": render_case("combine_sep_xyz", (0.0, -1.0, 0.0), b_combine_sep),
    "volume_info": render_case("volume_info", (0.0, -1.0, 0.0), b_vol_info),
    "particle_info": render_case("particle_info", (0.0, -1.0, 0.0), b_part_info),
}
print("BL_W281:" + json.dumps(res))
"""

def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w281_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(BL_SCRIPT)
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", ps, "--", td],
                            capture_output=True, text=True)
        if bl.returncode != 0:
            print("BLENDER STDOUT:\n" + bl.stdout)
            print("BLENDER STDERR:\n" + bl.stderr)
            bl.check_returncode()
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W281:")][0]
        bl_data = json.loads(bl_line.split("BL_W281:", 1)[1])

    env = dict(os.environ, CARGO_NET_OFFLINE="true", TMP=tmp_dir, TEMP=tmp_dir)
    if os.path.isdir(os.path.join(ROOT, "target", "cargo-home", "registry")):
        env["CARGO_HOME"] = os.path.join(ROOT, "target", "cargo-home")
    ae = subprocess.run(
        ["cargo", "run", "--offline", "--target-dir", "target/sub_comp", "-p", "aether_render",
         "--all-features", "--example", "wave281_shaders", "--quiet"],
        cwd=ROOT, env=env, check=True, capture_output=True, text=True,
    )
    ae_data = json.loads(ae.stdout.strip())

    tests = []
    for name, bl_v in bl_data.items():
        ae_v = ae_data[name]
        max_abs = max(abs(ae_v[i] - bl_v[i]) for i in range(3))
        tol = 1e-4
        tests.append({"name": name, "aether": ae_v, "blender": bl_v, "max_abs": max_abs, "tol": tol, "pass": max_abs <= tol})

    # Exact GLSL oracle from upstream/blender/source/blender/gpu/shaders/material/gpu_shader_material_squeeze.glsl
    # (ShaderNodeSqueeze is legacy EEVEE-only; Cycles ignores it and outputs default 1.0).
    sq_ref = 1.0 / (1.0 + pow(2.71828183, -((0.42 - 0.35) * 5.0)))
    sq_ae = ae_data["squeeze"]
    sq_err = max(abs(sq_ae[i] - sq_ref) for i in range(3))
    tests.append({"name": "squeeze_glsl_formula", "aether": sq_ae, "blender": [sq_ref]*3, "max_abs": sq_err, "tol": 1e-4, "note": "EEVEE/legacy GLSL (no Cycles SVM)", "pass": sq_err <= 1e-4})

    bm = ae_data["bsdf_metallic_smoke"]
    bm_ok = all(math.isfinite(x) and x >= 0.0 for x in bm) and sum(bm) > 0.01
    tests.append({"name": "bsdf_metallic_smoke", "aether": bm, "note": "GGX metallic smoke (Cycles uses F82/IOR+Extinction)", "pass": bm_ok})

    passed = sum(1 for t in tests if t["pass"])
    report = {
        "wave": 281,
        "blender_version": "5.2.2 LTS",
        "blender_hash": "d13f752e3b9c",
        "total": len(tests),
        "passed": passed,
        "failed": len(tests) - passed,
        "tests": tests,
    }
    out_p = os.path.join(ROOT, "mapping", "w281_shaders_parity_report.json")
    with open(out_p, "w", encoding="utf-8") as f:
        json.dump(report, f, indent=2)
    print(json.dumps(report, indent=2))
    sys.exit(0 if passed == len(tests) else 1)

if __name__ == "__main__":
    main()
