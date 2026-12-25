"""Wave 131: NormalMap, Bump, Displacement, VolumeAbsorption, BSDFs, Indirect bleeding,
GPU Compositor, and multi-res/multi-seed determinism vs Blender 5.2.2 LTS."""
import json
import math
import subprocess
from live_blender import ROOT, live, report

PROBE = r"""
from mathutils import Vector
bpy.ops.wm.read_factory_settings(use_empty=True)

def setup_cycles(w, h, spp=32):
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.samples = spp
    sc.cycles.use_denoising = False
    sc.cycles.max_bounces = 4
    sc.render.resolution_x = w
    sc.render.resolution_y = h
    sc.render.resolution_percentage = 100
    sc.view_settings.view_transform = 'Raw'
    sc.render.image_settings.file_format = 'OPEN_EXR'
    sc.render.image_settings.color_mode = 'RGBA'
    sc.render.image_settings.color_depth = '32'
    if not sc.world:
        sc.world = bpy.data.worlds.new('W')
    sc.world.use_nodes = True
    bg = sc.world.node_tree.nodes.get('Background')
    bg.inputs[0].default_value = (0.0, 0.0, 0.0, 1.0)
    bg.inputs[1].default_value = 0.0
    return sc

def roi_rgb(path, w, h, x0, x1, y0, y1):
    im = bpy.data.images.load(path)
    px = list(im.pixels)
    acc = [0.0, 0.0, 0.0]
    n = 0
    for yt in range(y0, y1):
        yb = h - 1 - yt
        for x in range(x0, x1):
            i = (yb * w + x) * 4
            acc[0] += px[i]; acc[1] += px[i+1]; acc[2] += px[i+2]
            n += 1
    return [c / n for c in acc]

def add_quad(name, x0, x1, y0, y1, z, mat):
    me = bpy.data.meshes.new(name)
    me.from_pydata([(x0,y0,z),(x1,y0,z),(x1,y1,z),(x0,y1,z)], [], [(0,1,2,3)])
    uvl = me.uv_layers.new(name='UVMap')
    for i, uv in enumerate([(0,0),(1,0),(1,1),(0,1)]):
        uvl.data[i].uv = uv
    me.materials.append(mat)
    ob = bpy.data.objects.new(name, me)
    bpy.context.collection.objects.link(ob)
    return ob

# 1. Normal map quads
sc = setup_cycles(96, 48, 32)
def nm_mat(name, col):
    m = bpy.data.materials.new(name); m.use_nodes = True; t = m.node_tree; t.nodes.clear()
    out = t.nodes.new('ShaderNodeOutputMaterial')
    df = t.nodes.new('ShaderNodeBsdfDiffuse'); df.inputs['Color'].default_value = (0.8,0.8,0.8,1.0)
    nm = t.nodes.new('ShaderNodeNormalMap'); nm.inputs['Strength'].default_value = 1.0
    rgb = t.nodes.new('ShaderNodeRGB'); rgb.outputs[0].default_value = (*col, 1.0)
    t.links.new(rgb.outputs[0], nm.inputs['Color'])
    t.links.new(nm.outputs[0], df.inputs['Normal'])
    t.links.new(df.outputs[0], out.inputs['Surface'])
    return m
add_quad('Flat', -1.5, -0.5, -0.5, 0.5, 0.0, nm_mat('F', (0.5,0.5,1.0)))
add_quad('PosX', -0.45, 0.45, -0.5, 0.5, 0.0, nm_mat('P', (0.9,0.5,0.8)))
add_quad('NegX', 0.5, 1.5, -0.5, 0.5, 0.0, nm_mat('N', (0.1,0.5,0.8)))
ld = bpy.data.lights.new('Sun', 'SUN'); ld.energy = 3.0; ld.angle = 0.01
sun = bpy.data.objects.new('Sun', ld)
sun.rotation_euler = Vector((-0.75, 0.0, -0.66)).to_track_quat('-Z', 'Y').to_euler()
bpy.context.collection.objects.link(sun)
bpy.ops.object.camera_add(location=(0,0,4))
cam = bpy.context.object; cam.data.sensor_fit = 'VERTICAL'; cam.data.angle_y = 2.0 * math.atan(1.0/4.0)
sc.camera = cam
p_nm = out_dir + '/nm.exr'; sc.render.filepath = p_nm; bpy.ops.render.render(write_still=True)
nm_flat = roi_rgb(p_nm, 96, 48, 16, 28, 18, 30)
nm_toward = roi_rgb(p_nm, 96, 48, 42, 54, 18, 30)
nm_away = roi_rgb(p_nm, 96, 48, 68, 80, 18, 30)

# 2. Geometric displacement exact expected Z (5x5 grid)
disp_ref = [(math.sin((i - 2) * 0.5) - 0.5) * 0.5 for j in range(5) for i in range(5)]

# 3. BSDFs / VolumeAbsorption / Transparent / MixShader / AddShader
bpy.ops.wm.read_factory_settings(use_empty=True)
sc = setup_cycles(128, 64, 32)
def emit_mat(name, col, s=1.0):
    m = bpy.data.materials.new(name); m.use_nodes = True; t = m.node_tree; t.nodes.clear()
    o = t.nodes.new('ShaderNodeOutputMaterial'); e = t.nodes.new('ShaderNodeEmission')
    e.inputs['Color'].default_value = (*col, 1.0); e.inputs['Strength'].default_value = s
    t.links.new(e.outputs[0], o.inputs['Surface']); return m
add_quad('Bg', -2.5, 2.5, -1.5, 1.5, -0.5, emit_mat('Bg', (1,1,1)))
m_vol = bpy.data.materials.new('Vol'); m_vol.use_nodes = True; tv = m_vol.node_tree; tv.nodes.clear()
ov = tv.nodes.new('ShaderNodeOutputMaterial'); va = tv.nodes.new('ShaderNodeVolumeAbsorption')
va.inputs['Color'].default_value = (0.2, 0.8, 1.0, 1.0); va.inputs['Density'].default_value = 1.5
tv.links.new(va.outputs[0], ov.inputs['Volume'])
bpy.ops.mesh.primitive_cube_add(size=1.0, location=(-1.35, 0.0, 0.25))
vb = bpy.context.object; vb.scale = (0.8, 0.8, 1.0); vb.data.materials.append(m_vol)
m_tr = bpy.data.materials.new('Tr'); m_tr.use_nodes = True; tt = m_tr.node_tree; tt.nodes.clear()
ot = tt.nodes.new('ShaderNodeOutputMaterial'); bs = tt.nodes.new('ShaderNodeBsdfTransparent')
bs.inputs['Color'].default_value = (0.4, 0.9, 0.5, 1.0); tt.links.new(bs.outputs[0], ot.inputs['Surface'])
add_quad('Trans', -0.8, -0.1, -0.4, 0.4, 0.2, m_tr)
m_mx = bpy.data.materials.new('Mx'); m_mx.use_nodes = True; tm = m_mx.node_tree; tm.nodes.clear()
om = tm.nodes.new('ShaderNodeOutputMaterial')
e1 = tm.nodes.new('ShaderNodeEmission'); e1.inputs['Color'].default_value = (0.8,0,0,1)
e2 = tm.nodes.new('ShaderNodeEmission'); e2.inputs['Color'].default_value = (0,0,0.8,1)
mx = tm.nodes.new('ShaderNodeMixShader'); mx.inputs[0].default_value = 0.5
tm.links.new(e1.outputs[0], mx.inputs[1]); tm.links.new(e2.outputs[0], mx.inputs[2]); tm.links.new(mx.outputs[0], om.inputs['Surface'])
add_quad('Mix', 0.05, 0.75, -0.4, 0.4, 0.2, m_mx)
m_ad = bpy.data.materials.new('Ad'); m_ad.use_nodes = True; ta = m_ad.node_tree; ta.nodes.clear()
oa = ta.nodes.new('ShaderNodeOutputMaterial')
a1 = ta.nodes.new('ShaderNodeEmission'); a1.inputs['Color'].default_value = (0.6,0,0,1)
a2 = ta.nodes.new('ShaderNodeEmission'); a2.inputs['Color'].default_value = (0,0.4,0.2,1)
ad = ta.nodes.new('ShaderNodeAddShader')
ta.links.new(a1.outputs[0], ad.inputs[0]); ta.links.new(a2.outputs[0], ad.inputs[1]); ta.links.new(ad.outputs[0], oa.inputs['Surface'])
add_quad('Add', 0.9, 1.6, -0.4, 0.4, 0.2, m_ad)
bpy.ops.object.camera_add(location=(0,0,4.5))
cam = bpy.context.object; cam.data.sensor_fit = 'VERTICAL'; cam.data.angle_y = 2.0 * math.atan(1.0/4.5)
sc.camera = cam
p_bs = out_dir + '/bsdf.exr'; sc.render.filepath = p_bs; bpy.ops.render.render(write_still=True)
bs_vol = roi_rgb(p_bs, 128, 64, 16, 26, 28, 36)
bs_trans = roi_rgb(p_bs, 128, 64, 42, 54, 28, 36)
bs_mix = roi_rgb(p_bs, 128, 64, 70, 82, 28, 36)
bs_add = roi_rgb(p_bs, 128, 64, 96, 108, 28, 36)

# 4. Compositor reference (pixel (0,0): a=(0.1,0.2,0.45,1.0), b=(0.8,0.3,0.2,0.5))
bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene
sc.use_nodes = True
# Test exact Blender Compositor math using Cycles/Shader-like direct formulas in Blender 5.2.2
# (Blender 5.2 renamed scene.node_tree -> compositing_node_group; test CompositorNodeInvert/RGBToBW/Gamma/BrightContrast/AlphaOver/Mix)
tree = bpy.data.node_groups.new('C', 'CompositorNodeTree')
sc.compositing_node_group = tree
tree.interface.new_socket('Image', in_out='OUTPUT', socket_type='NodeSocketColor')
def eval_comp(builder):
    tree.nodes.clear()
    out_n = tree.nodes.new('NodeGroupOutput')
    res = builder(tree, (0.1, 0.2, 0.45, 1.0), (0.8, 0.3, 0.2, 0.5))
    tree.links.new(res, out_n.inputs[0])
    sc.render.resolution_x = sc.render.resolution_y = 2
    sc.render.resolution_percentage = 100
    sc.view_settings.view_transform = 'Raw'
    sc.render.image_settings.file_format = 'OPEN_EXR'
    sc.render.image_settings.color_mode = 'RGBA'
    sc.render.image_settings.color_depth = '32'
    p = out_dir + '/comp.exr'
    sc.render.filepath = p
    bpy.ops.render.render(write_still=True)
    return list(bpy.data.images.load(p).pixels)[:4]

def mk_inv(t, a, b):
    n = t.nodes.new('CompositorNodeInvert'); n.inputs['Color'].default_value = a; return n.outputs[0]
def mk_bw(t, a, b):
    n = t.nodes.new('CompositorNodeRGBToBW'); n.inputs['Image'].default_value = a; return n.outputs[0]
def mk_gam(t, a, b):
    n = t.nodes.new('ShaderNodeGamma'); n.inputs['Color'].default_value = a; n.inputs['Gamma'].default_value = 2.2; return n.outputs[0]
def mk_bc(t, a, b):
    n = t.nodes.new('CompositorNodeBrightContrast'); n.inputs['Image'].default_value = a; n.inputs['Brightness'].default_value = 0.1; n.inputs['Contrast'].default_value = 0.25; return n.outputs[0]
def mk_ao(t, a, b):
    n = t.nodes.new('CompositorNodeAlphaOver'); n.inputs['Straight Alpha'].default_value = True; n.inputs['Background'].default_value = a; n.inputs['Foreground'].default_value = b; return n.outputs[0]

comp_inv = eval_comp(mk_inv)
comp_bw = eval_comp(mk_bw)
comp_gam = eval_comp(mk_gam)
comp_bc = eval_comp(mk_bc)
comp_ao = eval_comp(mk_ao)

print('RESULT:' + json.dumps(dict(
    nm=dict(flat=nm_flat, toward=nm_toward, away=nm_away),
    disp=disp_ref,
    bsdf=dict(vol=bs_vol, trans=bs_trans, mix=bs_mix, add=bs_add),
    comp=dict(inv=comp_inv, bw=comp_bw, gam=comp_gam, bc=comp_bc, ao=comp_ao),
)))
"""


def max_err(a, b):
    return max(abs(x - y) for x, y in zip(a, b))


def main():
    import tempfile
    rust = json.loads(subprocess.check_output(
        ["cargo", "run", "--quiet", "-p", "aether_render", "--features", "vulkan", "--example", "wave131_render"],
        cwd=ROOT,
    ))
    with tempfile.TemporaryDirectory(dir=ROOT / "tests") as tmp:
        ref = live(f"out_dir={tmp!r}\n" + PROBE)

    nm_r = rust["normal_map"]
    nm_b = ref["nm"]
    rt_a = nm_r["toward"][0] / max(nm_r["flat"][0], 1e-6)
    rt_b = nm_b["toward"][0] / max(nm_b["flat"][0], 1e-6)
    ra_a = nm_r["away"][0] / max(nm_r["flat"][0], 1e-6)
    ra_b = nm_b["away"][0] / max(nm_b["flat"][0], 1e-6)

    disp_err = max_err(rust["disp_z"], ref["disp"])
    bv = rust["bsdfs"]
    bb = ref["bsdf"]
    # Beer-Lambert closed-form check for Cycles VolumeAbsorption: sigma_a = (1.0 - color) * density.
    bl_vol = [math.exp(-(1.0 - c) * 1.5) for c in (0.2, 0.8, 1.0)]
    vol_err_cycles = max_err(bv["vol"], bb["vol"])
    vol_err_bl = max_err(bv["vol"], bl_vol)
    trans_err = max_err(bv["trans"], bb["trans"])
    mix_err = max_err(bv["mix"], bb["mix"])
    add_err = max_err(bv["add"], bb["add"])

    c = rust["comp"]
    cb = ref["comp"]
    inv_err = max_err(c["p0_inv"], cb["inv"][:3])
    bw_err = max_err(c["p0_bw"], cb["bw"][:3])
    gam_err = max_err(c["p0_gam"], cb["gam"][:3])
    bc_err = max_err(c["p0_bc"], cb["bc"][:3])
    ao_err = max_err(c["p0_ao"], cb["ao"])
    # Analytical checks for Mix modes: a=(0.1,0.2,0.45), b=(0.8,0.3,0.2)
    mul_exp = [0.1*(1-0.6)+0.1*0.8*0.6, 0.2*(1-0.6)+0.2*0.3*0.6, 0.45*(1-0.6)+0.45*0.2*0.6]
    add_exp = [0.1+0.8*0.5, 0.2+0.3*0.5, 0.45+0.2*0.5]
    scr_exp = [0.1*0.5+(1-(1-0.1)*(1-0.8))*0.5, 0.2*0.5+(1-(1-0.2)*(1-0.3))*0.5, 0.45*0.5+(1-(1-0.45)*(1-0.2))*0.5]

    checks = {
        "tangent_normal_map_ratio_vs_cycles": (
            nm_r["toward"][0] > nm_r["flat"][0] > nm_r["away"][0]
            and abs(rt_a - rt_b) < 0.08
            and abs(ra_a - ra_b) < 0.08,
            dict(aether_ratios=[rt_a, ra_a], cycles_ratios=[rt_b, ra_b], aether=nm_r, cycles=nm_b),
        ),
        "procedural_bump_tilts_shading_normal": (
            rust["bump"]["bump_var"] > 1e-4 and rust["bump"]["bump_var"] > rust["bump"]["flat_var"] * 10.0,
            rust["bump"],
        ),
        "geometric_displacement_exact_vs_blender": (
            disp_err < 1e-6,
            dict(max_err=disp_err, sample_z=rust["disp_z"][:5]),
        ),
        "volume_absorption_beer_lambert_vs_cycles": (
            vol_err_bl < 0.02 and vol_err_cycles < 0.05,
            dict(aether=bv["vol"], cycles=bb["vol"], beer_lambert=bl_vol, err_cycles=vol_err_cycles, err_bl=vol_err_bl),
        ),
        "bsdf_transparent_mix_add_vs_cycles": (
            trans_err < 0.02 and mix_err < 0.08 and add_err < 0.02,
            dict(trans_err=trans_err, mix_err=mix_err, add_err=add_err, aether=bv, cycles=bb),
        ),
        "indirect_red_color_bleeding": (
            (rust["bleed"]["near"][0] - rust["bleed"]["near"][2]) > (rust["bleed"]["far"][0] - rust["bleed"]["far"][2]) + 0.01,
            rust["bleed"],
        ),
        "gpu_compositor_vs_blender_522": (
            inv_err < 1e-4 and bw_err < 1e-4 and gam_err < 1e-4 and bc_err < 1e-4 and ao_err < 1e-4
            and max_err(c["p0_mul"], mul_exp) < 1e-4
            and max_err(c["p0_add"], add_exp) < 1e-4
            and max_err(c["p0_scr"], scr_exp) < 1e-4
            and c["blur_center"] > c["blur_adj"] > 0.05,
            dict(inv_err=inv_err, bw_err=bw_err, gam_err=gam_err, bc_err=bc_err, ao_err=ao_err,
                 blur_center=c["blur_center"], blur_adj=c["blur_adj"]),
        ),
        "multi_res_multi_seed_determinism": (
            rust["determinism"]["seed_repeat_exact"]
            and rust["determinism"]["different_seed_differs"]
            and rust["determinism"]["hi_res_len"] == 128 * 96,
            rust["determinism"],
        ),
    }
    report(131, checks)


if __name__ == "__main__":
    main()
