"""Actual headless Blender compositor graphs against AETHER's CPU DAG."""
import json, math, hashlib, subprocess, sys, tempfile, time, os
from pathlib import Path
from codex_common import ROOT, HASH, blender

OPS=[
 ('exposure','CompositorNodeExposure',{'Exposure':1.5}),
 ('bright_positive','CompositorNodeBrightContrast',{'Brightness':12.5,'Contrast':37.}),
 ('bright_negative','CompositorNodeBrightContrast',{'Brightness':-25.,'Contrast':-62.}),
 ('invert_color','CompositorNodeInvert',{'Factor':.625,'Invert Color':True,'Invert Alpha':False}),
 ('invert_alpha','CompositorNodeInvert',{'Factor':.375,'Invert Color':False,'Invert Alpha':True}),
 ('alpha_replace','CompositorNodeSetAlpha',{'Alpha':.625,'Type':'Replace Alpha'}),
 ('alpha_apply','CompositorNodeSetAlpha',{'Alpha':.375,'Type':'Apply Mask'}),
 ('premultiply','CompositorNodePremulKey',{'Type':'To Premultiplied'}),
 ('unpremultiply','CompositorNodePremulKey',{'Type':'To Straight'}),
 ('over_straight','CompositorNodeAlphaOver',{'Factor':.625,'Straight Alpha':True,'Type':'Over'}),
 ('over_associated','CompositorNodeAlphaOver',{'Factor':.75,'Straight Alpha':False,'Type':'Over'}),
 ('over_disjoint','CompositorNodeAlphaOver',{'Factor':1.,'Straight Alpha':False,'Type':'Disjoint Over'}),
 ('over_conjoint','CompositorNodeAlphaOver',{'Factor':1.,'Straight Alpha':False,'Type':'Conjoint Over'}),
]
BG=[[.125,.25,.375,1.],[.5,.75,1.5,.75],[.0625,.125,0.,.25],[0.,0.,0.,0.],
    [.25,.5,.75,1.],[1.5,2.,-.125,.5],[.125,.25,.375,.5],[.5,.5,.5,1.],
    [.125,.25,.375,.25],[.5,.75,1.5,.75],[.0625,.125,0.,.125],[.125,.03,.01,0.],
    [.375,.75,.2,1.],[.75,.125,.25,.5],[.125,.125,.0625,.5],[.5,.625,.375,1.]]
FG=[[1.,.5,.25,.25],[.25,.25,.125,.125],[.25,.125,.125,.75],[0.,.5,1.,.5],
    [.125,.25,.5,1.],[.5,1.5,.125,.75],[.125,.25,.125,.25],[.25,.25,.25,.5],
    [.375,.125,.25,.5],[.5,.25,.125,.25],[.5,.25,.125,.125],[0.,0.,0.,0.],
    [.5,.125,.375,.25],[.25,.125,.375,.75],[.125,.125,.125,.5],[.625,.5,.25,1.]]
BODY="""
data=json.loads((D/'cases.json').read_text(encoding='utf8'));sc=bpy.context.scene
sc.render.engine='CYCLES';sc.cycles.samples=1;sc.cycles.device='CPU'
if hasattr(sc.render,'compositor_device'):sc.render.compositor_device='CPU'
sc.render.resolution_x=sc.render.resolution_y=4;sc.render.resolution_percentage=100
sc.render.image_settings.file_format='OPEN_EXR';sc.render.image_settings.color_mode='RGBA';sc.render.image_settings.color_depth='32'
sc.render.film_transparent=True;sc.view_settings.view_transform='Raw'
for obj in list(bpy.data.objects):bpy.data.objects.remove(obj,do_unlink=True)
bpy.ops.object.camera_add(location=(0,0,4));sc.camera=bpy.context.object
tree=bpy.data.node_groups.new('Actual compositor fixture','CompositorNodeTree');sc.compositing_node_group=tree
tree.interface.new_socket('Image',in_out='OUTPUT',socket_type='NodeSocketColor')
def image(label,pixels):
    im=bpy.data.images.new(label,width=4,height=4,float_buffer=True,alpha=True)
    im.colorspace_settings.name='Non-Color';im.alpha_mode='CHANNEL_PACKED'
    im.pixels.foreach_set([x for row in pixels for x in row]);im.update()
    return im
bg=image('BG',data['bg']);fg=image('FG',data['fg'])
for label,node,parameters in data['ops']:
    tree.nodes.clear()
    src=tree.nodes.new('CompositorNodeImage');src.image=bg
    other=tree.nodes.new('CompositorNodeImage');other.image=fg
    dst=tree.nodes.new('NodeGroupOutput')
    n=tree.nodes.new(node)
    key='Background'if node=='CompositorNodeAlphaOver'else'Color'if node=='CompositorNodeInvert'else'Image'
    tree.links.new(src.outputs['Image'],n.inputs[key])
    if node=='CompositorNodeAlphaOver':tree.links.new(other.outputs['Image'],n.inputs['Foreground'])
    for k,v in parameters.items():
        n.inputs[k].default_value=v
    tree.links.new(n.outputs[0],dst.inputs[0])
    path=D/(label+'.exr');sc.render.filepath=str(path)
    bpy.ops.render.render(write_still=True)
    im=bpy.data.images.load(str(path),check_existing=False);im.alpha_mode='CHANNEL_PACKED'
    assert list(im.size)==[4,4]
    pts=list(im.pixels);out[label]=[pts[i:i+4]for i in range(0,len(pts),4)]
    bpy.data.images.remove(im)
"""
def main():
    exe=ROOT/'target/codex_w2_nodes/debug/examples/codex_w2_compositor.exe'
    env=dict(os.environ,CARGO_BUILD_JOBS='2',CARGO_PROFILE_TEST_DEBUG='0')
    if '--built' not in sys.argv:
        subprocess.run(['cargo','build','--offline','--profile','test','--jobs','2','--target-dir','target/codex_w2_nodes','-p','aether_compositor','--example','codex_w2_compositor'],cwd=ROOT,env=env,check=True)
    with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='codex_w2_compositor_')as d:
        d=Path(d);(d/'cases.json').write_text(json.dumps(dict(bg=BG,fg=FG,ops=OPS)),encoding='utf8')
        oracle=blender(d,BODY)
    rust=json.loads(subprocess.check_output([exe],encoding='utf8',text=True,cwd=ROOT))
    assert rust.keys()==oracle.keys()=={item[0]for item in OPS}
    rows={}
    for k,n,p in OPS:
        a,b=rust[k],oracle[k];assert len(a)==len(b)==16 and all(len(x)==len(y)==4 for x,y in zip(a,b))
        e=max(abs(x-y)for u,v in zip(a,b)for x,y in zip(u,v));rows[k]=dict(bl_idname=n,parameters=p,rust=a,blender=b,max_abs_error=e,tolerance=2e-6,
            status='EXACT_MATCH'if e==0 else'NUMERICAL_MATCH'if e<=2e-6 else'FAILED',limits='Actual 4x4 image DAG with HDR, mixed alpha, raw 32-bit OpenEXR output. No claim different-size inputs or realtime GPU parity.',passed=e<=2e-6)
    report=dict(blender='5.2.2 LTS',hash=HASH,native_sha256=hashlib.sha256(exe.read_bytes()).hexdigest(),passed=sum(c['passed']for c in rows.values()),failed=sum(not c['passed']for c in rows.values()),cases=rows)
    (ROOT/'mapping/codex_w2_compositor_parity_report.json').write_text(json.dumps(report,indent=2,allow_nan=False)+'\n',encoding='utf8')
    print(report['passed'],report['failed'],[(k,c['max_abs_error'])for k,c in rows.items()if not c['passed']]);sys.exit(bool(report['failed']))
if __name__=='__main__':main()
