"""W2 action/NLA numeric corpus; genuine slotted Blender actions and NLA tracks."""
from pathlib import Path
import argparse, datetime,json, math, os, subprocess,tempfile,time,sys
ROOT=Path(__file__).resolve().parents[2]
TARGET=ROOT/'target/codex_w2_rigs'
REPORT=ROOT/'mapping/codex_w2_rigs_animation_report.json'
BLENDER=Path(os.environ.get('AETHER_BLENDER',r'C:\Program Files\Blender Foundation\Blender 5.2\blender.exe'))
ORACLE=r"""
import bpy,json,math,sys
from pathlib import Path
assert bpy.app.version[:3]==(5,2,2) and bpy.app.build_hash.startswith(b'd13f752e3b9c')
D=Path(sys.argv[-1])
def action(name,path,values):
 a=bpy.data.actions.new(name);slot=a.slots.new('OBJECT',name);layer=a.layers.new('Layer')
 bag=layer.strips.new(type='KEYFRAME').channelbag(slot,ensure=True)
 for i,arr in values:
  c=bag.fcurves.new(data_path=path,index=i);c.keyframe_points.add(len(arr))
  for k,(f,v,ipo) in zip(c.keyframe_points,arr):
   k.co=f,v;k.interpolation=ipo
  c.update()
 return a,slot,bag
a,s,b=action('step','location',[(0,[(1,2,'CONSTANT'),(4,8,'CONSTANT'),(9,-3,'CONSTANT')])])
cv=[b.fcurves[0].evaluate(t) for t in (1,2,3.999,4,4.001,9,12)]
a,s,b=action('curve','location',[(0,[(1,2,'BEZIER'),(9,6,'BEZIER')])])
f=b.fcurves[0];f.extrapolation='LINEAR'
for k,(l,r) in zip(f.keyframe_points, [((-1,-3),(18,13)),((-8,-13),(12,4))]):
 k.handle_left_type=k.handle_right_type='FREE';k.handle_left=l;k.handle_right=r
f.update();print('handles',[(list(k.handle_left),list(k.handle_right)) for k in f.keyframe_points])
bv=[f.evaluate(t) for t in (-3,0,1,2,3.25,5,7.75,9,10,15)]
def make(name,path,vals):
 a,s,_=action(name,path,[(i,[(2,v,'LINEAR'),(6,w,'LINEAR')]) for i,(v,w) in vals]);return a,s
def build(name,path,lower,upper=None,mode='REPLACE',reverse=False):
 o=bpy.data.objects.new(name,None);bpy.context.scene.collection.objects.link(o);ad=o.animation_data_create()
 if path=='rotation_quaternion':o.rotation_mode='QUATERNION'
 def tr(name,vals,mode,w,rev):
  a,s=make(name,path,vals);n=ad.nla_tracks.new(prev=ad.nla_tracks[-1] if ad.nla_tracks else None);st=n.strips.new(name,0,a)
  st.action_slot=s;st.action_frame_start=2.;st.action_frame_end=6.;st.scale=1.5;st.repeat=2
  st.influence=w;st.use_animated_influence=True;st.blend_type=mode;st.extrapolation='HOLD_FORWARD';st.use_reverse=rev
  print('strip',name,st.frame_start,st.frame_end,st.repeat,st.scale,st.influence,st.blend_type)
 tr(name+'LOW',lower,'REPLACE',1.,reverse)
 if upper is not None:tr(name+'UP',upper,mode,.37,False)
 return o
def sample(o,path,times):
 ans=[]
 for t in times:
  f=math.floor(t);bpy.context.scene.frame_set(f,subframe=t-f);bpy.context.view_layer.update()
  ans.append(list(getattr(o.evaluated_get(bpy.context.evaluated_depsgraph_get()),path)))
 return ans
times=[-1,0,1.25,4,6,7.25,12,13];ts=[1.25,4,6,7.25,12]
fwd=build('fwd','location',[(0,[1,5])]);forward=[r[0] for r in sample(fwd,'location',times)]
rev=build('rev','location',[(0,[1,5])],reverse=True);reverse=[r[0] for r in sample(rev,'location',times)]
blend=[]
for mode in ['REPLACE','ADD','SUBTRACT','MULTIPLY','COMBINE']:
 o=build(mode,'location',[(0,[1,5])],[(0,[-.2,.8]),(1,[2,-3])],mode)
 blend.append(sample(o,'location',ts))
o=build('scale','scale',[(0,[1.5,2]),(1,[.5,1]),(2,[1,3])],[(0,[2,4]),(2,[.25,.5])],'COMBINE')
scale=sample(o,'scale',ts)
qv=[]
for sign in [1.,-1.]:
 h=math.sqrt(.5)
 o=build('quat'+str(sign),'rotation_quaternion',[(0,[h,h]),(1,[h,h]),(2,[0,0]),(3,[0,0])],[(0,[sign*h,sign*h]),(1,[0,0]),(2,[0,0]),(3,[sign*h,sign*h])],'COMBINE')
 qv.append(sample(o,'rotation_quaternion',ts))
(D/'animation.json').write_text(json.dumps(dict(constant=cv,bezier=bv,forward=forward,reverse=reverse,blend=blend,scale=scale,quaternion=qv)),encoding='utf-8')
print((D/'animation.json').read_text())
"""
def dist(a,b): 
 if isinstance(a,list) and isinstance(b,list) and len(a)==len(b): return max((dist(x,y) for x,y in zip(a,b)),default=0.)
 if isinstance(a,(int,float)) and isinstance(b,(int,float)) and math.isfinite(a) and math.isfinite(b):return abs(a-b)
 return math.inf
def main():
 p=argparse.ArgumentParser();p.add_argument('--no-build',action='store_true');args=p.parse_args()
 env=dict(os.environ,PYTHONUTF8='1',PYTHONDONTWRITEBYTECODE='1',CARGO_BUILD_JOBS='2',CARGO_PROFILE_TEST_DEBUG='0',TEMP=str(ROOT/'tests'),TMP=str(ROOT/'tests'))
 env['PATH']=os.pathsep.join([str(Path.home()/'.cargo/bin'),env['PATH'],r'D:\msys64\ucrt64\bin'])
 if (ROOT/'target/cargo-home/registry').exists():env['CARGO_HOME']=str(ROOT/'target/cargo-home')
 if not args.no_build:subprocess.run(['cargo','build','-j','2','--target-dir',str(TARGET),'-p','aether_animation','--example','codex_w2_animation'],cwd=ROOT,env=env,check=True)
 exe=TARGET/'debug/examples'/('codex_w2_animation.exe' if os.name=='nt' else 'codex_w2_animation')
 start=time.monotonic(); report=dict(generated_at=datetime.datetime.now(datetime.timezone.utc).isoformat(),cases=[])
 with tempfile.TemporaryDirectory(prefix='codex_w2_anim_',dir=ROOT/'tests') as td:
  d=Path(td); p=d/'oracle.py';p.write_text(ORACLE,encoding='utf-8')
  b=subprocess.run([BLENDER,'--background','--factory-startup','--threads','1','--python-exit-code','7','--python',p,'--',d],cwd=ROOT,env=env,capture_output=True,encoding='utf8',errors='replace')
  if b.returncode:raise RuntimeError((b.stdout+b.stderr)[-2500:])
  oracle=json.loads((d/'animation.json').read_text(encoding='utf-8'))
  native=json.loads(subprocess.check_output([exe],cwd=ROOT,env=env,encoding='utf-8')); report.update(blender_version='5.2.2 LTS',blender_hash='d13f752e3b9c')
  for k,o in oracle.items():
   r=native[k]
   if k=='blend': pairs=[('blend.'+m,a,b) for m,a,b in zip(['REPLACE','ADD','SUBTRACT','MULTIPLY','COMBINE'],r,o)]
   else:pairs=[(k,r,o)]
   for id,a,b in pairs:
    error=dist(a,b);tol=3e-5
    report['cases'].append(dict(id=id,type='differential',inputs=dict(seed=None),rust_values=a,blender_values=b,max_abs_error=error if math.isfinite(error) else None,tolerance=tol,status=('EXACT_MATCH' if error==0 else 'NUMERICAL_MATCH') if error<=tol else 'FAILED'))
 report['duration_s']=time.monotonic()-start;report['passed']=sum(c['status'].endswith('MATCH') for c in report['cases']);report['failed']=len(report['cases'])-report['passed']
 REPORT.write_text(json.dumps(report,indent=2,allow_nan=False),encoding='utf-8')
 for c in report['cases']:print(c['id'],c['status'],c['max_abs_error'])
 return int(report['failed']!=0)
if __name__=='__main__':sys.exit(main())
