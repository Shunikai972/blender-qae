"""Wave 247: Simultaneous single-dispatch multi-feature Cycles GPU integration suite —
RadialTiling + Exact Bump + Stratified BevelNormal + Tangent NormalMap + VectorTransform + LM-63 IES
+ Nishita MS sun-guided sky all compiled into ONE Vulkan compute shader vs Blender 5.2.2 LTS."""
import json
import os
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"

SAMPLE_IES = """IESNA:LM-63-2002
[TEST] Hero Luminaire
TILT=NONE
1 1200 1.25 6 4 1 2 0.1 0.1 0.05
0.95 1.0 15.0
0 15 35 55 75 90
0 30 60 90
100 92 70 40 15 0
140 110 75 30 10 0
80 68 50 28 12 0
50 42 30 18 6 0
"""


def run_aether(ies_path, out_path):
    env = os.environ.copy()
    ch = ROOT / "target" / "cargo-home"
    if (ch / "registry").exists():
        env["CARGO_HOME"] = str(ch)
    env["TMP"] = env["TEMP"] = str(ROOT / "tests")
    exe = ROOT / "target" / "debug" / "examples" / "wave247_cycles_hero_suite.exe"
    cmd = [str(exe), str(ies_path), str(out_path)] if exe.exists() else [
        "cargo", "run", "--offline", "-p", "aether_render", "--features", "vulkan", "--example", "wave247_cycles_hero_suite", "--quiet", "--", str(ies_path), str(out_path)
    ]
    subprocess.run(cmd, cwd=ROOT, env=env, check=True)
    return json.loads(Path(out_path).read_text(encoding="utf-8"))


def run_blender(ies_path, out_json):
    probe = r"""
import bpy, json, sys, math
args = json.loads(open(sys.argv[-1], 'r', encoding='utf-8').read())
sc = bpy.context.scene
sc.render.engine = 'CYCLES'; sc.cycles.device = 'CPU'
sc.cycles.use_adaptive_sampling = False; sc.cycles.use_denoising = False
sc.cycles.max_bounces = 2; sc.cycles.diffuse_bounces = 2
sc.render.resolution_x = 8; sc.render.resolution_y = 8
sc.view_settings.view_transform = 'Raw'
sc.render.image_settings.file_format = 'OPEN_EXR'; sc.render.image_settings.color_depth = '32'

for ob in list(bpy.data.objects): bpy.data.objects.remove(ob, do_unlink=True)
# Nishita MS sun-disc world
w = sc.world; w.use_nodes = True; wnt = w.node_tree; wnt.nodes.clear()
wo = wnt.nodes.new('ShaderNodeOutputWorld'); wbg = wnt.nodes.new('ShaderNodeBackground')
sky = wnt.nodes.new('ShaderNodeTexSky')
sky.sky_type = 'MULTIPLE_SCATTERING'; sky.sun_disc = True
sky.sun_size = math.radians(2.5); sky.sun_intensity = 0.5
sky.sun_elevation = math.radians(35.0); sky.sun_rotation = math.radians(20.0)
sky.altitude = 200.0; sky.air_density = 1.0; sky.aerosol_density = 1.2; sky.ozone_density = 1.0
wnt.links.new(sky.outputs['Color'], wbg.inputs['Color'])
wnt.links.new(wbg.outputs['Background'], wo.inputs['Surface'])

def add_uv_quad(name, cx):
    m = bpy.data.meshes.new(name)
    m.from_pydata([(cx-1,-2,0),(cx+1,-2,0),(cx+1,2,0),(cx-1,2,0)], [], [(0,1,2,3)])
    uv_l = m.uv_layers.new(name="UVMap")
    uvs = [(0,0),(1,0),(1,1),(0,1)]
    for li, uv in enumerate(uvs): uv_l.data[li].uv = uv
    ob = bpy.data.objects.new(name, m); sc.collection.objects.link(ob)
    return ob

def mk_mat(name):
    mat = bpy.data.materials.new(name); mat.use_nodes = True
    mat.node_tree.nodes.clear()
    return mat

# Panel 0: RadialTiling lit by Nishita sky
p0 = add_uv_quad("p_rt", 0.0)
m0 = mk_mat("m0"); nt = m0.node_tree
v = nt.nodes.new('ShaderNodeCombineXYZ'); v.inputs[0].default_value=0.5; v.inputs[1].default_value=0.6
rt = nt.nodes.new('ShaderNodeRadialTiling'); rt.normalize=True; rt.inputs['Sides'].default_value=5.4; rt.inputs['Roundness'].default_value=0.4
df = nt.nodes.new('ShaderNodeBsdfDiffuse'); out_n = nt.nodes.new('ShaderNodeOutputMaterial')
nt.links.new(v.outputs[0], rt.inputs['Vector']); nt.links.new(rt.outputs['Segment Coordinates'], df.inputs['Color'])
nt.links.new(df.outputs['BSDF'], out_n.inputs['Surface']); p0.data.materials.append(m0)

# Panel 1: Exact Bump lit by Nishita sky
p1 = add_uv_quad("p_bump", 4.0)
m1 = mk_mat("m1"); nt = m1.node_tree
tc = nt.nodes.new('ShaderNodeTexCoord'); sp = nt.nodes.new('ShaderNodeSeparateXYZ')
ml = nt.nodes.new('ShaderNodeMath'); ml.operation='MULTIPLY'; ml.inputs[1].default_value=2.0
sn = nt.nodes.new('ShaderNodeMath'); sn.operation='SINE'
bm = nt.nodes.new('ShaderNodeBump'); bm.invert=True; bm.inputs['Strength'].default_value=0.3; bm.inputs['Distance'].default_value=2.0
df = nt.nodes.new('ShaderNodeBsdfDiffuse'); df.inputs['Color'].default_value=(0.7,0.75,0.8,1.0)
out_n = nt.nodes.new('ShaderNodeOutputMaterial')
nt.links.new(tc.outputs['Object'], sp.inputs['Vector']); nt.links.new(sp.outputs['X'], ml.inputs[0])
nt.links.new(ml.outputs[0], sn.inputs[0]); nt.links.new(sn.outputs[0], bm.inputs['Height'])
nt.links.new(bm.outputs['Normal'], df.inputs['Normal']); nt.links.new(df.outputs['BSDF'], out_n.inputs['Surface'])
p1.data.materials.append(m1)

# Panel 2: BevelNormal cube top face at z=0
bpy.ops.mesh.primitive_cube_add(size=2.0, location=(8.0, 0.0, -1.0))
p2 = bpy.context.object
m2 = mk_mat("m2"); nt = m2.node_tree
bv = nt.nodes.new('ShaderNodeBevel'); bv.samples=16; bv.inputs['Radius'].default_value=0.3
em = nt.nodes.new('ShaderNodeEmission'); out_n = nt.nodes.new('ShaderNodeOutputMaterial')
nt.links.new(bv.outputs['Normal'], em.inputs['Color']); nt.links.new(em.outputs['Emission'], out_n.inputs['Surface'])
p2.data.materials.append(m2)

# Panel 3: NormalMap TANGENT
p3 = add_uv_quad("p_nm", 12.0)
m3 = mk_mat("m3"); nt = m3.node_tree
cc = nt.nodes.new('ShaderNodeCombineColor'); cc.inputs[0].default_value=0.3; cc.inputs[1].default_value=0.7; cc.inputs[2].default_value=0.85
nm = nt.nodes.new('ShaderNodeNormalMap'); nm.space='TANGENT'; nm.inputs['Strength'].default_value=1.2
em = nt.nodes.new('ShaderNodeEmission'); out_n = nt.nodes.new('ShaderNodeOutputMaterial')
nt.links.new(cc.outputs[0], nm.inputs['Color']); nt.links.new(nm.outputs['Normal'], em.inputs['Color'])
nt.links.new(em.outputs['Emission'], out_n.inputs['Surface']); p3.data.materials.append(m3)

# Panel 4: VectorTransform WORLD->CAMERA POINT
p4 = add_uv_quad("p_vt", 16.0)
m4 = mk_mat("m4"); nt = m4.node_tree
cv = nt.nodes.new('ShaderNodeCombineXYZ'); cv.inputs[0].default_value=1.0; cv.inputs[1].default_value=-0.5; cv.inputs[2].default_value=2.0
vt = nt.nodes.new('ShaderNodeVectorTransform'); vt.vector_type='POINT'; vt.convert_from='WORLD'; vt.convert_to='CAMERA'
em = nt.nodes.new('ShaderNodeEmission'); out_n = nt.nodes.new('ShaderNodeOutputMaterial')
nt.links.new(cv.outputs[0], vt.inputs['Vector']); nt.links.new(vt.outputs['Vector'], em.inputs['Color'])
nt.links.new(em.outputs['Emission'], out_n.inputs['Surface']); p4.data.materials.append(m4)

# Panel 5: IES emitter
p5 = add_uv_quad("p_ies", 20.0)
m5 = mk_mat("m5"); nt = m5.node_tree
cv = nt.nodes.new('ShaderNodeCombineXYZ'); cv.inputs[0].default_value=0.6; cv.inputs[1].default_value=0.3; cv.inputs[2].default_value=-0.74
ie = nt.nodes.new('ShaderNodeTexIES'); ie.mode='EXTERNAL'; ie.filepath=args["ies"]; ie.inputs['Strength'].default_value=2.0
em = nt.nodes.new('ShaderNodeEmission'); out_n = nt.nodes.new('ShaderNodeOutputMaterial')
nt.links.new(cv.outputs[0], ie.inputs['Vector']); nt.links.new(ie.outputs['Fac'], em.inputs['Color'])
nt.links.new(em.outputs['Emission'], out_n.inputs['Surface']); p5.data.materials.append(m5)

bpy.ops.object.camera_add(location=(0, 0, 5))
cam = bpy.context.object; cam.data.type='PERSP'; cam.data.angle=math.radians(0.05); sc.camera = cam

targets = [
    ("hero_radial_nishita_lit", (0.0, 0.0, 5.0), 256),
    ("hero_bump_nishita_lit", (4.35, 0.0, 5.0), 256),
    ("hero_bevel_cube_edge", (8.95, 0.0, 5.0), 64),
    ("hero_normal_map_tangent", (12.0, 0.0, 5.0), 8),
    ("hero_vector_transform_cam", (16.0, 0.0, 5.0), 8),
    ("hero_ies_emitter", (20.0, 0.0, 5.0), 8),
]
out = {}
for nm, loc, spp in targets:
    cam.location = loc; sc.cycles.samples = spp; sc.render.filepath = args["exr"]
    bpy.ops.render.render(write_still=True)
    im = bpy.data.images.load(args["exr"], check_existing=False)
    px = list(im.pixels); i = (4 * im.size[0] + 4) * 4
    out[nm] = [px[i], px[i+1], px[i+2]]
    bpy.data.images.remove(im)
open(args["out"], 'w', encoding='utf-8').write(json.dumps(out))
"""
    fd_py, py_p = tempfile.mkstemp(prefix="w247_", suffix=".py", dir=ROOT / "tests")
    fd_in, in_p = tempfile.mkstemp(prefix="w247_in_", suffix=".json", dir=ROOT / "tests")
    fd_ex, ex_p = tempfile.mkstemp(prefix="w247_", suffix=".exr", dir=ROOT / "tests")
    os.close(fd_py); os.close(fd_in); os.close(fd_ex)
    try:
        Path(py_p).write_text(probe, encoding="utf-8")
        Path(in_p).write_text(json.dumps({"ies": str(ies_path), "exr": ex_p, "out": str(out_json)}), encoding="utf-8")
        res = subprocess.run([BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", py_p, "--", in_p], capture_output=True, text=True)
        if res.returncode != 0:
            raise RuntimeError(f"Blender failed (rc={res.returncode}):\n{res.stderr}\n{res.stdout[-2000:]}")
        return json.loads(Path(out_json).read_text(encoding="utf-8"))
    finally:
        for p in (py_p, in_p, ex_p):
            try:
                os.remove(p)
            except OSError:
                pass


def main():
    fd_i, i_p = tempfile.mkstemp(prefix="w247_", suffix=".ies", dir=ROOT / "tests")
    fd_a, a_p = tempfile.mkstemp(prefix="w247_a_", suffix=".json", dir=ROOT / "tests")
    fd_b, b_p = tempfile.mkstemp(prefix="w247_b_", suffix=".json", dir=ROOT / "tests")
    os.close(fd_i); os.close(fd_a); os.close(fd_b)
    try:
        Path(i_p).write_text(SAMPLE_IES, encoding="utf-8")
        aether = run_aether(i_p, a_p)
        blender = run_blender(i_p, b_p)
    finally:
        for p in (i_p, a_p, b_p):
            try:
                os.remove(p)
            except OSError:
                pass

    results = []
    passed = 0
    for nm, b in blender.items():
        a = aether[nm]
        max_abs = max(abs(a[i] - b[i]) for i in range(3))
        max_rel = max(abs(a[i] - b[i]) / max(abs(b[i]), 1e-4) for i in range(3))
        if nm in ("hero_radial_nishita_lit", "hero_bump_nishita_lit"):
            tol = 0.04
            ok = max_rel <= tol
        elif nm == "hero_bevel_cube_edge":
            tol = 0.04
            ok = max_abs <= tol
        else:
            tol = 5e-4
            ok = max_abs <= tol
        if ok:
            passed += 1
        results.append({"name": nm, "aether": a, "blender": b, "max_abs": max_abs, "max_rel": max_rel, "tolerance": tol, "pass": ok})
        print(f"[{'PASS' if ok else 'FAIL'}] {nm}: a={[round(x,5) for x in a]} b={[round(x,5) for x in b]} max_abs={max_abs:.6g} max_rel={max_rel*100:.3f}%")

    rep = {
        "wave": 247,
        "blender_version": "5.2.2 LTS",
        "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
        "throughput": {"bench_768x432_8spp_ms": aether["bench_ms"], "m_samples_per_s": aether["bench_m_samples_per_s"]},
        "total": len(results),
        "passed": passed,
        "failed": len(results) - passed,
        "tests": results,
    }
    out_file = ROOT / "mapping" / "wave247_parity_report.json"
    out_file.write_text(json.dumps(rep, indent=2), encoding="utf-8")
    print(f"Hero 768x432 8SPP: {aether['bench_ms']} ms ({aether['bench_m_samples_per_s']} M samples/s)")
    print(f"Summary: {passed}/{len(results)} PASS -> {out_file}")
    raise SystemExit(0 if passed == len(results) else 1)


if __name__ == "__main__":
    main()
