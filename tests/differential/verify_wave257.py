"""Wave 257 differential parity vs Blender 5.2.2 LTS Cycles:
ShaderNodeObjectInfo, ShaderNodeVectorDisplacement (TANGENT & WORLD), and vector ShaderNodeDisplacement.
"""
import json, os, subprocess, sys, tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"

BL_SCRIPT = r"""
import bpy, json, math, mathutils, os, sys
out_dir = sys.argv[-1]

def render_case(name, build_fn, obj_loc=(0.0, 0.0, 0.0)):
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
    cam = bpy.data.objects.new("C", cd)
    cam.location = (obj_loc[0], obj_loc[1] - 3.0, obj_loc[2])
    cam.rotation_euler = mathutils.Vector((0.0, 1.0, 0.0)).to_track_quat('-Z', 'Y').to_euler()
    bpy.context.collection.objects.link(cam); sc.camera = cam

    me = bpy.data.meshes.new("P")
    me.from_pydata([(-2.0, 0.0, -2.0), (2.0, 0.0, -2.0), (2.0, 0.0, 2.0), (-2.0, 0.0, 2.0)], [], [(0, 3, 2, 1)])
    me.update()
    uv = me.uv_layers.new(name="UVMap")
    for li, c in enumerate([(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)]):
        uv.data[li].uv = c
    ob = bpy.data.objects.new("P", me)
    ob.location = obj_loc
    ob.color = (0.25, 0.6, 0.9, 0.7)
    ob.pass_index = 3
    bpy.context.collection.objects.link(ob)

    mat = bpy.data.materials.new("M"); mat.use_nodes = True; mat.pass_index = 2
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

def oi(sock, remap=False):
    def fn(nt):
        n = nt.nodes.new("ShaderNodeObjectInfo")
        return n.outputs[sock], remap
    return fn

def vdisp(space):
    def fn(nt):
        c = nt.nodes.new("ShaderNodeCombineXYZ")
        c.inputs["X"].default_value = 0.2; c.inputs["Y"].default_value = 0.5; c.inputs["Z"].default_value = -0.3
        vd = nt.nodes.new("ShaderNodeVectorDisplacement"); vd.space = space
        vd.inputs["Midlevel"].default_value = 0.1
        vd.inputs["Scale"].default_value = 1.5
        nt.links.new(c.outputs["Vector"], vd.inputs["Vector"])
        return vd.outputs["Displacement"], True
    return fn

def disp_vec():
    def fn(nt):
        d = nt.nodes.new("ShaderNodeDisplacement"); d.space = 'WORLD'
        d.inputs["Height"].default_value = 0.9
        d.inputs["Midlevel"].default_value = 0.5
        d.inputs["Scale"].default_value = 2.0
        return d.outputs["Displacement"], True
    return fn

loc = (0.3, -0.4, 0.8)
res = {
    "oi_location": render_case("oi_location", oi("Location", True), loc),
    "oi_color": render_case("oi_color", oi("Color", False), loc),
    "oi_alpha": render_case("oi_alpha", oi("Alpha", False), loc),
    "oi_obj_idx": render_case("oi_obj_idx", oi("Object Index", False), loc),
    "oi_mat_idx": render_case("oi_mat_idx", oi("Material Index", False), loc),
    "vdisp_tangent": render_case("vdisp_tangent", vdisp('TANGENT')),
    "vdisp_world": render_case("vdisp_world", vdisp('WORLD')),
    "disp_vec": render_case("disp_vec", disp_vec()),
}
print("BL_W257:" + json.dumps(res))
"""

def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w257_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(BL_SCRIPT)
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps, "--", td],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W257:")][0]
        bl_data = json.loads(bl_line.split("BL_W257:", 1)[1])

        ae = subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave257_objinfo_vdisp", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        )
        ae_data = json.loads(ae.stdout.strip())

        tests = []
        for name, bl_v in bl_data.items():
            ae_v = ae_data[name]
            max_abs = max(abs(ae_v[i] - bl_v[i]) for i in range(3))
            tol = 1e-4
            tests.append({"name": name, "aether": ae_v, "blender": bl_v, "max_abs": max_abs, "tol": tol, "pass": max_abs <= tol})
        # Also verify explicit GpuObjectInfo random round-trip (Blender hashes object name internally)
        r_ae = ae_data["oi_random"]
        r_err = max(abs(r_ae[i] - 0.42) for i in range(3))
        tests.append({"name": "oi_random_passthrough", "aether": r_ae, "blender": [0.42, 0.42, 0.42], "max_abs": r_err, "tol": 1e-4, "pass": r_err <= 1e-4})

        passed = sum(1 for t in tests if t["pass"])
        report = {
            "wave": 257,
            "blender_version": "5.2.2 LTS",
            "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
            "total": len(tests),
            "passed": passed,
            "failed": len(tests) - passed,
            "tests": tests,
        }
        out_p = os.path.join(ROOT, "mapping", "wave257_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if passed == len(tests) else 1)

if __name__ == "__main__":
    main()
