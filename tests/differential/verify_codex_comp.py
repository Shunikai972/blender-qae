"""Blender 5.2.2 compositor CPU differential suite. Render fixture adapted from W271 D."""
import json
import math
import os
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")


W = H = 16
IMG = []
for y in range(H):
    for x in range(W):
        fx = x / W
        fy = y / H
        r = 0.08 + 0.72 * fx
        g = 0.12 + 0.65 * fy
        b = 0.18 + 0.55 * (1.0 - fx * fy)
        a = 0.75 + 0.25 * ((x + y) % 3) / 2.0
        if (x == 5 and y == 6) or (x == 11 and y == 10):
            r, g, b = 3.2, 2.1, 0.9
        elif x == 8 and y == 4:
            r, g, b = 0.7, 2.8, 4.5
        IMG.append([r, g, b, a])

DISP_IMG = []
for y in range(H):
    for x in range(W):
        dx = math.sin(x * 0.4 + y * 0.2) * 2.5
        dy = math.cos(y * 0.35 - x * 0.15) * 2.0
        DISP_IMG.append([dx, dy, 0.0, 1.0])

BODY = r"""
import bpy, json, pathlib
assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"
D = pathlib.Path(__file__).parent
inp = json.loads((D / "inputs.json").read_text(encoding="utf-8"))
sc = bpy.context.scene
sc.render.engine = 'CYCLES'; sc.cycles.samples = 1; sc.cycles.device = 'CPU'; sc.cycles.use_adaptive_sampling = False
if hasattr(sc.render, 'compositor_device'):
    sc.render.compositor_device = 'CPU'
sc.render.resolution_percentage = 100
sc.render.image_settings.file_format = 'OPEN_EXR'; sc.render.image_settings.color_mode = 'RGBA'; sc.render.image_settings.color_depth = '32'
sc.render.film_transparent = True; sc.view_settings.view_transform = 'Raw'
for obj in list(bpy.data.objects):
    bpy.data.objects.remove(obj, do_unlink=True)
bpy.ops.object.camera_add(location=(0, 0, 4)); sc.camera = bpy.context.object
tree = bpy.data.node_groups.new('W271D', 'CompositorNodeTree'); sc.compositing_node_group = tree
tree.interface.new_socket('Image', in_out='OUTPUT', socket_type='NodeSocketColor')

def make_img(name, rows, w, h):
    im = bpy.data.images.new(name, width=w, height=h, float_buffer=True, alpha=True)
    im.colorspace_settings.name = 'Non-Color'; im.alpha_mode = 'CHANNEL_PACKED'
    im.pixels.foreach_set([x for r in rows for x in r]); im.update()
    return im

im_main = make_img('Main', inp['img'], 16, 16)
im_disp = make_img('Disp', inp['disp'], 16, 16)
im_rect = make_img('Rect', [[0.5, 0.5, 0.5, 1.0]] * (16 * 8), 16, 8)

def img_node(t, im):
    n = t.nodes.new('CompositorNodeImage'); n.image = im
    return n.outputs['Image']

def run_case(label, build, w=16, h=16):
    sc.render.resolution_x = w; sc.render.resolution_y = h
    tree.nodes.clear()
    dst = tree.nodes.new('NodeGroupOutput')
    sock = build(tree)
    tree.links.new(sock, dst.inputs[0])
    p = D / (label + '.exr'); sc.render.filepath = str(p)
    bpy.ops.render.render(write_still=True)
    im = bpy.data.images.load(str(p), check_existing=False); im.alpha_mode = 'CHANNEL_PACKED'
    pts = list(im.pixels); bpy.data.images.remove(im)
    return [pts[i:i+4] for i in range(0, len(pts), 4)]

def comb4(t, r, g, b, a):
    c = t.nodes.new('CompositorNodeCombineColor')
    c.mode = 'RGB'
    for idx, src in enumerate((r, g, b, a)):
        if isinstance(src, (int, float)):
            c.inputs[idx].default_value = float(src)
        else:
            t.links.new(src, c.inputs[idx])
    return c.outputs['Image']

out = {}

def b_disp(t, interp, ext):
    n = t.nodes.new('CompositorNodeDisplace')
    t.links.new(img_node(t, im_main), n.inputs['Image'])
    t.links.new(img_node(t, im_disp), n.inputs['Displacement'])
    n.inputs['Interpolation'].default_value = interp
    n.inputs['Extension X'].default_value = ext
    n.inputs['Extension Y'].default_value = ext
    return n.outputs['Image']
def b_cp(t, ll, lr, ur, ul, interp, ext, out_name):
    n = t.nodes.new('CompositorNodeCornerPin')
    t.links.new(img_node(t, im_main), n.inputs['Image'])
    n.inputs['Lower Left'].default_value = ll
    n.inputs['Lower Right'].default_value = lr
    n.inputs['Upper Right'].default_value = ur
    n.inputs['Upper Left'].default_value = ul
    n.inputs['Interpolation'].default_value = interp
    n.inputs['Extension X'].default_value = ext
    n.inputs['Extension Y'].default_value = ext
    return n.outputs[out_name]
def b_glare(t, gtype, quality='HIGH', out_name='Image', **kw):
    n = t.nodes.new('CompositorNodeGlare')
    t.links.new(img_node(t, im_main), n.inputs['Image'])
    n.inputs['Type'].default_value = gtype
    n.inputs['Quality'].default_value = quality
    n.inputs['Threshold'].default_value = kw.get('threshold', 0.5)
    n.inputs['Smoothness'].default_value = kw.get('smoothness', 0.1)
    n.inputs['Clamp'].default_value = kw.get('clamp', False)
    n.inputs['Maximum'].default_value = kw.get('max_hl', 10.0)
    n.inputs['Strength'].default_value = kw.get('strength', 1.0)
    n.inputs['Saturation'].default_value = kw.get('saturation', 1.0)
    n.inputs['Tint'].default_value = kw.get('tint', (1.0, 1.0, 1.0, 1.0))
    if 'size' in kw:
        n.inputs['Size'].default_value = kw['size']
    if 'sun_pos' in kw:
        n.inputs['Sun Position'].default_value = kw['sun_pos']

    n.inputs['Jitter'].default_value=kw['jitter']
    return n.outputs[out_name]

def key(t,label):
    n=t.nodes.new('CompositorNodeKeying')
    t.links.new(img_node(t,im_main),n.inputs['Image'])
    n.inputs['Key Color'].default_value=(0.1,0.9,0.1,1.0)
    return n.outputs[label]

def ids(t,aa):
    n=t.nodes.new('CompositorNodeIDMask')
    sep=t.nodes.new('CompositorNodeSeparateColor')
    t.links.new(img_node(t,im_main),sep.inputs[0])
    t.links.new(sep.outputs[0],n.inputs['ID value'])
    n.inputs['Index'].default_value=1
    n.inputs['Anti-Alias'].default_value=aa
    return comb4(t,*([n.outputs['Alpha']]*3),1.0)

def coords(t,label):
    n=t.nodes.new('CompositorNodeImageCoordinates')
    t.links.new(img_node(t,im_main),n.inputs[0])
    return n.outputs[label]

def scene(t):
    n=t.nodes.new('CompositorNodeSceneTime')
    m=t.nodes.new('CompositorNodeTime')
    m.inputs['Start Frame'].default_value=2
    m.inputs['End Frame'].default_value=22
    return comb4(t,n.outputs['Frame'],n.outputs['Seconds'],m.outputs[0],1.0)

def vector(t):
    n=t.nodes.new('CompositorNodeVecBlur')
    t.links.new(img_node(t,im_main),n.inputs['Image'])
    speed=make_img("Motion",[[4.0 if i%16<8 else -2.0,1.0,0.5,-1.0] for i in range(256)],16,16)
    t.links.new(img_node(t,speed),n.inputs['Speed'])
    n.inputs['Depth'].default_value=2.0
    n.inputs['Samples'].default_value=8
    n.inputs['Shutter'].default_value=1.0
    return n.outputs[0]

def info(t,label):
    n=t.nodes.new('CompositorNodeImageInfo')
    t.links.new(img_node(t,im_rect),n.inputs['Image'])
    return n.outputs[label]

sc.frame_set(9)
for name in ['Resolution','Dimensions']:
    out[name]=run_case(name,lambda t:info(t,name))
out['vector']=run_case('vector',vector)
sc.render.fps=24
sc.render.fps_base=1.0
out['time']=run_case('time',scene)
for label in ['Uniform','Normalized','Pixel']:
    out[label]=run_case(label,lambda t:coords(t,label))
for label in ['Image','Matte','Edges']:
    out['key'+label]=run_case('key'+label,lambda t:key(t,label))
for aa in [False,True]:
    label='id'+str(int(aa))
    out[label]=run_case(label,lambda t:ids(t,aa))
for interp in ['Bicubic','Anisotropic']:
    out['disp'+interp]=run_case('disp'+interp,lambda t:b_disp(t,interp,'Clip'))
    out['cp'+interp]=run_case('cp'+interp,lambda t:b_cp(t,(0.12,0.08),(0.92,0.16),(0.82,0.90),(0.06,0.84),interp,'Clip','Image'))
for jitter in [0.35,1.0]:
    label='sun'+str(int(jitter*100))
    out[label]=run_case(label,lambda t:b_glare(t,'Sun Beams','High','Image',size=0.6,sun_pos=(0.35,0.65),jitter=jitter))
(D / "reference.json").write_text(json.dumps(out, allow_nan=False), encoding="utf-8")
"""

def reference():
    with tempfile.TemporaryDirectory(prefix="codex_comp_",dir=ROOT/"tests") as tmp:
        d=Path(tmp)
        (d/"inputs.json").write_text(json.dumps(dict(img=IMG,disp=DISP_IMG)), encoding="utf-8")
        script=d/"codex_comp.py"
        try:
            script.write_text(BODY,encoding="utf-8")
            subprocess.run([str(BLENDER),"--background","--factory-startup","--python-exit-code","1","--python",str(script)],check=True)
            return json.loads((d/"reference.json").read_text(encoding="utf-8"))
        finally:
            script.unlink(missing_ok=True)

def main():
    ref=reference()
    cmd=["cargo","run","--offline","--target-dir","target/codex_comp","-p","aether_compositor","--example","codex_comp"]
    if os.environ.get("CODEX_COMP_DIRECT")=="1":
        cmd=[str(ROOT/"target/codex_comp/codex_comp.exe")]
    proc=subprocess.run(cmd,cwd=ROOT,stdout=subprocess.PIPE,text=True,check=True)
    rust=json.loads(proc.stdout)
    if rust.keys()!=ref.keys():
        raise ValueError(f'Case mismatch {rust.keys() ^ ref.keys()}')
    cases={}
    for name,pixels in ref.items():
        actual=rust[name]
        assert len(actual)==len(pixels)==256
        assert all(len(p)==4 and all(map(math.isfinite,p)) for p in actual+pixels)
        error,i,ch=max((abs(a[c]-b[c]),i,c) for i,(a,b) in enumerate(zip(actual,pixels)) for c in range(4))
        tol=3e-6
        cases[name]=dict(max_abs_error=error,worst_xy=[i%16,i//16],channel=ch,actual=actual[i],reference=pixels[i],tolerance=tol,status="PASS" if error<=tol else "FAIL")
        print(name,error,actual[i],pixels[i])
    report=dict(reference="Blender 5.2.2 LTS CPU "+'d13f752e3b9c',cases=cases)
    (ROOT/"mapping/codex_comp_parity_report.json").write_text(json.dumps(report,indent=2),encoding="utf-8")
    return int(any(v["status"]!="PASS" for v in cases.values()))
if __name__=="__main__":
    raise SystemExit(main())
