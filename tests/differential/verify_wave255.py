"""Wave 255 differential parity vs Blender 5.2.2 LTS Cycles:
ShaderNodeCameraData, ShaderNodeNewGeometry, and ShaderNodeLightPath.
"""
import json, math, os, subprocess, sys, tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"

BL_SCRIPT = r"""
import bpy, json, math, mathutils, os, sys
out_dir = sys.argv[-1]

def setup_scene(pos, target, fov_deg, sun_dir=None, sun_energy=0.0):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.samples = 64
    sc.cycles.use_adaptive_sampling = False
    sc.cycles.max_bounces = 3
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
    cd = bpy.data.cameras.new("C")
    cd.angle = math.radians(fov_deg)
    cd.clip_start = 1e-5
    cam = bpy.data.objects.new("C", cd)
    cam.location = pos
    d = mathutils.Vector(target) - mathutils.Vector(pos)
    cam.rotation_euler = d.to_track_quat('-Z', 'Y').to_euler()
    bpy.context.collection.objects.link(cam)
    sc.camera = cam
    if sun_dir is not None and sun_energy > 0.0:
        ld = bpy.data.lights.new("S", type='SUN')
        ld.energy = sun_energy
        ld.angle = 0.0
        lo = bpy.data.objects.new("S", ld)
        lo.rotation_euler = mathutils.Vector(sun_dir).to_track_quat('Z', 'Y').to_euler()
        bpy.context.collection.objects.link(lo)
    return sc

def render_px(sc, name):
    p = os.path.join(out_dir, f"{name}.exr")
    sc.render.filepath = p
    bpy.ops.render.render(write_still=True)
    img = bpy.data.images.load(p)
    px = list(img.pixels)
    # Aether row 2 (top-down) == Blender row 1 (bottom-up), col 2
    idx = (1 * 4 + 2) * 4
    return [float(px[idx]), float(px[idx+1]), float(px[idx+2])]

def tilted_mat_case(name, node_type, out_sock, remap=False, flip=False):
    sc = setup_scene((0.0, -4.0, 0.5), (0.3, 0.0, 0.2), 2.0)
    verts = [(-2.0, -2.0, 0.0), (2.0, -2.0, 0.0), (2.0, 2.0, 0.0), (-2.0, 2.0, 0.0)]
    faces = [(0, 3, 2, 1)] if flip else [(0, 1, 2, 3)]
    me = bpy.data.meshes.new("Plane"); me.from_pydata(verts, [], faces); me.update()
    ob = bpy.data.objects.new("Plane", me)
    ob.location = (0.2, 0.1, 0.0)
    ob.rotation_euler = (1.2, 0.0, 0.3)
    bpy.context.collection.objects.link(ob)
    mat = bpy.data.materials.new("M"); mat.use_nodes = True
    nt = mat.node_tree; nt.nodes.clear()
    om = nt.nodes.new("ShaderNodeOutputMaterial")
    em = nt.nodes.new("ShaderNodeEmission"); em.inputs["Strength"].default_value = 1.0
    nd = nt.nodes.new(node_type)
    if remap:
        mr = nt.nodes.new("ShaderNodeMapRange"); mr.data_type = 'FLOAT_VECTOR'; mr.clamp = True
        mr.inputs["From Min"].default_value = (-1.0, -1.0, -1.0)
        mr.inputs["From Max"].default_value = (1.0, 1.0, 1.0)
        mr.inputs["To Min"].default_value = (0.0, 0.0, 0.0)
        mr.inputs["To Max"].default_value = (1.0, 1.0, 1.0)
        nt.links.new(nd.outputs[out_sock], mr.inputs["Vector"])
        nt.links.new(mr.outputs["Vector"], em.inputs["Color"])
    else:
        nt.links.new(nd.outputs[out_sock], em.inputs["Color"])
    nt.links.new(em.outputs["Emission"], om.inputs["Surface"])
    ob.data.materials.append(mat)
    return render_px(sc, name)

def make_plain_plane(name, y, size, flip=False):
    h = size * 0.5
    verts = [(-h, y, -h), (h, y, -h), (h, y, h), (-h, y, h)]
    faces = [(0, 1, 2, 3)] if flip else [(0, 3, 2, 1)]
    me = bpy.data.meshes.new(name); me.from_pydata(verts, [], faces); me.update()
    ob = bpy.data.objects.new(name, me)
    bpy.context.collection.objects.link(ob)
    return ob

def mirror_case(name, lp_sock):
    sc = setup_scene((0.0, -3.0, 0.0), (0.0, 0.0, 0.0), 2.0)
    mir = make_plain_plane("Mir", 0.0, 4.0, False)
    em_ob = make_plain_plane("Em", -4.0, 8.0, True)
    mm = bpy.data.materials.new("MM"); mm.use_nodes = True
    nt = mm.node_tree; nt.nodes.clear()
    om = nt.nodes.new("ShaderNodeOutputMaterial")
    pr = nt.nodes.new("ShaderNodeBsdfPrincipled")
    pr.inputs["Base Color"].default_value = (1.0, 1.0, 1.0, 1.0)
    pr.inputs["Metallic"].default_value = 1.0
    pr.inputs["Roughness"].default_value = 0.0
    nt.links.new(pr.outputs["BSDF"], om.inputs["Surface"])
    mir.data.materials.append(mm)
    em_mat = bpy.data.materials.new("EM"); em_mat.use_nodes = True
    ent = em_mat.node_tree; ent.nodes.clear()
    eom = ent.nodes.new("ShaderNodeOutputMaterial")
    lp = ent.nodes.new("ShaderNodeLightPath")
    em = ent.nodes.new("ShaderNodeEmission"); em.inputs["Strength"].default_value = 1.0
    ent.links.new(lp.outputs[lp_sock], em.inputs["Color"])
    ent.links.new(em.outputs["Emission"], eom.inputs["Surface"])
    em_ob.data.materials.append(em_mat)
    return render_px(sc, name)

def shadow_case(name, pass_on_shadow):
    sc = setup_scene((0.0, -3.0, 0.0), (0.0, 0.0, 0.0), 2.0, sun_dir=(0.0, -1.0, 1.0), sun_energy=3.0)
    fl = make_plain_plane("Fl", 0.0, 4.0, False)
    me = bpy.data.meshes.new("Bl")
    me.from_pydata([(-2.0, -3.5, 1.5), (2.0, -3.5, 1.5), (2.0, 0.5, 1.5), (-2.0, 0.5, 1.5)], [], [(0, 1, 2, 3)])
    me.update()
    bl = bpy.data.objects.new("Bl", me)
    bpy.context.collection.objects.link(bl)
    fm = bpy.data.materials.new("FM"); fm.use_nodes = True
    fnt = fm.node_tree; fnt.nodes.clear()
    fom = fnt.nodes.new("ShaderNodeOutputMaterial")
    fd = fnt.nodes.new("ShaderNodeBsdfDiffuse"); fd.inputs["Color"].default_value = (0.8, 0.8, 0.8, 1.0)
    fnt.links.new(fd.outputs["BSDF"], fom.inputs["Surface"])
    fl.data.materials.append(fm)
    bm = bpy.data.materials.new("BM"); bm.use_nodes = True
    bnt = bm.node_tree; bnt.nodes.clear()
    bom = bnt.nodes.new("ShaderNodeOutputMaterial")
    lp = bnt.nodes.new("ShaderNodeLightPath")
    tr = bnt.nodes.new("ShaderNodeBsdfTransparent"); tr.inputs["Color"].default_value = (1.0, 1.0, 1.0, 1.0)
    di = bnt.nodes.new("ShaderNodeBsdfDiffuse"); di.inputs["Color"].default_value = (0.0, 0.0, 0.0, 1.0)
    mx = bnt.nodes.new("ShaderNodeMixShader")
    bnt.links.new(lp.outputs["Is Shadow Ray"], mx.inputs["Fac"])
    if pass_on_shadow:
        bnt.links.new(di.outputs["BSDF"], mx.inputs[1])
        bnt.links.new(tr.outputs["BSDF"], mx.inputs[2])
    else:
        bnt.links.new(tr.outputs["BSDF"], mx.inputs[1])
        bnt.links.new(di.outputs["BSDF"], mx.inputs[2])
    bnt.links.new(mx.outputs["Shader"], bom.inputs["Surface"])
    bl.data.materials.append(bm)
    return render_px(sc, name)

res = {
    "cam_view_vec": tilted_mat_case("cam_view_vec", "ShaderNodeCameraData", "View Vector", True),
    "cam_z_depth": tilted_mat_case("cam_z_depth", "ShaderNodeCameraData", "View Z Depth", False),
    "cam_dist": tilted_mat_case("cam_dist", "ShaderNodeCameraData", "View Distance", False),
    "geom_pos": tilted_mat_case("geom_pos", "ShaderNodeNewGeometry", "Position", True),
    "geom_normal": tilted_mat_case("geom_normal", "ShaderNodeNewGeometry", "Normal", True),
    "geom_incoming": tilted_mat_case("geom_incoming", "ShaderNodeNewGeometry", "Incoming", True),
    "geom_backfacing": tilted_mat_case("geom_backfacing", "ShaderNodeNewGeometry", "Backfacing", False, True),
    "lp_cam_ray": tilted_mat_case("lp_cam_ray", "ShaderNodeLightPath", "Is Camera Ray", False),
    "lp_ray_len": tilted_mat_case("lp_ray_len", "ShaderNodeLightPath", "Ray Length", False),
    "lp_refl_ray": mirror_case("lp_refl_ray", "Is Reflection Ray"),
    "lp_refl_cam": mirror_case("lp_refl_cam", "Is Camera Ray"),
    "lp_refl_ray_depth": mirror_case("lp_refl_ray_depth", "Ray Depth"),
    "lp_refl_glossy_depth": mirror_case("lp_refl_glossy_depth", "Glossy Depth"),
    "lp_shadow_blocks": shadow_case("lp_shadow_blocks", False),
    "lp_shadow_passes": shadow_case("lp_shadow_passes", True),
}
print("BL_W255:" + json.dumps(res))
"""

def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w255_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(BL_SCRIPT)
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps, "--", td],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W255:")][0]
        bl_data = json.loads(bl_line.split("BL_W255:", 1)[1])

        ae = subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave255_cam_geom_lp", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        )
        ae_data = json.loads(ae.stdout.strip())

        tests = []
        for name, bl_v in bl_data.items():
            ae_v = ae_data[name]
            max_abs = max(abs(ae_v[i] - bl_v[i]) for i in range(3))
            tol = 0.005
            tests.append({"name": name, "aether": ae_v, "blender": bl_v, "max_abs": max_abs, "tol": tol, "pass": max_abs <= tol})
        passed = sum(1 for t in tests if t["pass"])
        report = {
            "wave": 255,
            "blender_version": "5.2.2 LTS",
            "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
            "total": len(tests),
            "passed": passed,
            "failed": len(tests) - passed,
            "tests": tests,
        }
        out_p = os.path.join(ROOT, "mapping", "wave255_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if passed == len(tests) else 1)

if __name__ == "__main__":
    main()
