import argparse,json,math,os,pathlib,subprocess

ROOT=pathlib.Path(__file__).resolve().parents[2]
LEVELS=[[0.0,1.0],[-0.5,1.5],[-0.5,0.9],[0.2,1.5]]
PROBE=r'''
import bpy,pathlib,json
D=pathlib.Path(__file__).parent
assert bpy.app.version == (5,2,2)
assert bpy.app.build_hash.decode() == "d13f752e3b9c"
s=bpy.context.scene
s.render.engine='CYCLES';s.cycles.samples=1;s.cycles.device='CPU';s.cycles.use_adaptive_sampling=False;s.render.compositor_device='CPU'
s.render.resolution_x=s.render.resolution_y=8;s.render.resolution_percentage=100
s.render.image_settings.file_format='OPEN_EXR';s.render.image_settings.color_mode='RGBA';s.render.image_settings.color_depth='32'
s.render.film_transparent=True;s.view_settings.view_transform='Raw'
for obj in list(bpy.data.objects):bpy.data.objects.remove(obj,do_unlink=True)
bpy.ops.object.camera_add(location=(0,0,4));s.camera=bpy.context.object
s.compositing_node_group=bpy.data.node_groups.new('Probe','CompositorNodeTree');t=s.compositing_node_group
t.interface.new_socket('Image',in_out='OUTPUT',socket_type='NodeSocketColor')
im=bpy.data.images.new('Fixture',width=8,height=8,float_buffer=True,alpha=True)
im.colorspace_settings.name='Non-Color';im.alpha_mode='CHANNEL_PACKED';im.pixels.foreach_set([.2,.5,.1,1.]*64);im.update()
def run(lo,hi):
 t.nodes.clear();dst=t.nodes.new('NodeGroupOutput');inp=t.nodes.new('CompositorNodeImage');inp.image=im
 n=t.nodes.new('CompositorNodeKeying');t.links.new(inp.outputs['Image'],n.inputs['Image'])
 n.inputs['Key Color'].default_value=(.1,.9,.1,1);n.inputs['Black Level'].default_value=lo;n.inputs['White Level'].default_value=hi
 n.inputs['Edge Search Size'].default_value=0;n.inputs['Edge Tolerance'].default_value=.1
 t.links.new(n.outputs['Matte'],dst.inputs[0]);p=D/(str(lo)+'_'+str(hi)+'_key.exr');s.render.filepath=str(p)
 bpy.ops.render.render(write_still=True);out=bpy.data.images.load(str(p),check_existing=False);out.alpha_mode='CHANNEL_PACKED'
 a=list(out.pixels);bpy.data.images.remove(out);assert len(a)==256;return a[0::4]
r=[]
for lo,hi in [(0.,1.),(-.5,1.5),(-.5,.9),(.2,1.5)]:r.append({'levels':[lo,hi],'reds':run(lo,hi)})
(D/'keying_clamp_reference.json').write_text(json.dumps(r))
'''

def validate(data):
 assert isinstance(data,list) and len(data)==4
 for case,levels in zip(data,LEVELS):
  assert case["levels"]==levels and len(case["reds"])==64
  assert all(math.isfinite(x) for x in case["reds"])

p=argparse.ArgumentParser();p.add_argument("--reference-only",action="store_true");p.add_argument("--rust-exe");args=p.parse_args()
with __import__("tempfile").TemporaryDirectory() as td:
 d=pathlib.Path(td);probe=d/"probe.py";probe.write_text(PROBE)
 cmd=[r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe","--background","--factory-startup","--python-exit-code","1","--threads","2","--python",str(probe)]
 subprocess.run(cmd,check=True)
 reference=json.loads((d/"keying_clamp_reference.json").read_text());validate(reference)
 if args.reference_only:
  print(json.dumps(reference,indent=2));raise SystemExit(0)
 env=os.environ.copy();cargo_home=ROOT/"target/cargo-home"
 if (cargo_home/"registry").exists():env["CARGO_HOME"]=str(cargo_home.resolve())
 if args.rust_exe:cmd=[str(pathlib.Path(args.rust_exe).resolve())]
 else:cmd=["cargo","run","--offline","--target-dir","target/sub_comp","-p","aether_compositor","--example","nano_context_keying_levels"]
 result=subprocess.run(cmd,cwd=ROOT,env=env,text=True,capture_output=True,check=True)
 rust=json.loads(result.stdout);validate(rust)
 report=[]
 for ref,got in zip(reference,rust):
  error=max(abs(a-b) for a,b in zip(ref["reds"],got["reds"]))
  report.append({"levels":ref["levels"],"max_abs_error":error})
 bad=any(case["max_abs_error"]>3e-6 for case in report)
 print(json.dumps({"cases":report,"ok":not bad},indent=2));raise SystemExit(1 if bad else 0)
