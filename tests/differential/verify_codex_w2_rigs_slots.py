"""W2 slotted action channelbags + actual Blender anim.version_bone_hide_property."""
from pathlib import Path
import argparse,datetime,json,math,os,subprocess,sys,tempfile,time
ROOT=Path(__file__).resolve().parents[2]
TARGET=ROOT/'target/codex_w2_rigs'
REPORT=ROOT/'mapping/codex_w2_rigs_slots_report.json'
BLENDER=Path(os.environ.get('AETHER_BLENDER',r'C:\Program Files\Blender Foundation\Blender 5.2\blender.exe'))
ORACLE=r"""
import bpy,json,sys
from pathlib import Path
assert bpy.app.version[:3]==(5,2,2) and bpy.app.build_hash.startswith(b'd13f752e3b9c')
D=Path(sys.argv[-1]);bpy.ops.wm.read_factory_settings(use_empty=True)
sc=bpy.context.scene
a=bpy.data.actions.new('MultiSlot')
l=a.layers.new('Layer')
s=l.strips.new(type='KEYFRAME')
out={}
for i,name in enumerate(['ActorA','ActorB','ActorC']):
 o=bpy.data.objects.new(name,None);sc.collection.objects.link(o);ad=o.animation_data_create()
 slot=a.slots.new('OBJECT',name);bag=s.channelbag(slot,ensure=True);ad.action=a;ad.action_slot=slot
 for j,axis in enumerate([i%3,(i+1)%3]):
  c=bag.fcurves.new(data_path='location',index=axis)
  for f,x in [(1,(i+1)*.25+j*.1),(4,(i+1)*.65-j*.35),(9,-.7*i+.25*j)]:
   k=c.keyframe_points.insert(f,x);k.interpolation='LINEAR'
  c.update()
 out[name]={'slot':slot.handle,'identifier':slot.identifier,'target':slot.target_id_type,'values':[]}
for t in [1,2.5,4,7,9]:
 sc.frame_set(int(t),subframe=t-int(t));dg=bpy.context.evaluated_depsgraph_get()
 for name,v in out.items():v['values'].append(list(bpy.data.objects[name].evaluated_get(dg).location))
errs=[]
for f in [lambda:a.layers.new('Second'),lambda:l.strips.new(type='KEYFRAME')]:
 try:f();errs.append('unexpected success')
 except RuntimeError as e:errs.append(str(e).strip())
(D/'slot_errors.json').write_text(json.dumps(errs))
print(out)
(D/'slots.json').write_text(json.dumps(out))

import bpy,json,sys
from pathlib import Path
assert bpy.app.version[:3]==(5,2,2) and bpy.app.build_hash.startswith(b'd13f752e3b9c')
D=Path(sys.argv[-1]);bpy.ops.wm.read_factory_settings(use_empty=True);bpy.ops.object.armature_add()
ob=bpy.context.object;arm=ob.data
bone=arm.bones[0].name
src=bpy.data.actions.new('ArmSource');slot=src.slots.new('ARMATURE','Data');src_layer=src.layers.new('Layer')
bag=src_layer.strips.new(type='KEYFRAME').channelbag(slot,ensure=True);ad=arm.animation_data_create();ad.action=src;ad.action_slot=slot
fc=bag.fcurves.new(data_path='bones["'+bone+'"].hide',index=0)
for i,(frame,val,ip) in enumerate([(1,0,'CONSTANT'),(4,1,'LINEAR'),(9,0,'CONSTANT')]):
 k=fc.keyframe_points.insert(frame,val);k.interpolation=ip;k.handle_left_type=k.handle_right_type='FREE';k.handle_left=(frame-.4,val-.2);k.handle_right=(frame+.6,val+.25)
fc.update()
dst=bpy.data.actions.new('ObjectTarget');dest=dst.slots.new('OBJECT','Object');ad=ob.animation_data_create();ad.action=dst;ad.action_slot=dest
assert len(dst.layers)==0
rc=bpy.ops.anim.version_bone_hide_property()
assert rc=={'FINISHED'}
a=dst.layers[0].strips[0].channelbag(dest);assert len(a.fcurves)==1
def get(c):return dict(path=c.data_path,index=c.array_index,keys=[dict(frame=k.co[0],value=k.co[1],interpolation=k.interpolation,left=list(k.handle_left),right=list(k.handle_right)) for k in c.keyframe_points])
out={'source':get(fc),'destination':get(a.fcurves[0]),'source_count':len(bag.fcurves),'destination_count':len(a.fcurves),'created_layer':len(dst.layers),'created_strip':len(dst.layers[0].strips)}
rc2=bpy.ops.anim.version_bone_hide_property()
out['second_operator_status']=list(rc2);out['second_destination']=get(a.fcurves[0]);out['second_count']=len(a.fcurves)
print(out)
(D/'hide.json').write_text(json.dumps(out))

"""
def dist(a,b):
 if isinstance(a,list) and isinstance(b,list) and len(a)==len(b):return max((dist(x,y) for x,y in zip(a,b)),default=0.)
 if isinstance(a,dict) and isinstance(b,dict) and a.keys()==b.keys():return max((dist(a[k],b[k]) for k in a),default=0.)
 if isinstance(a,(int,float)) and isinstance(b,(int,float)) and math.isfinite(a) and math.isfinite(b):return abs(a-b)
 if isinstance(a,str) and a==b:return 0.
 return math.inf
def main():
 p=argparse.ArgumentParser();p.add_argument('--no-build',action='store_true');args=p.parse_args()
 env=dict(os.environ,PYTHONUTF8='1',PYTHONDONTWRITEBYTECODE='1',CARGO_BUILD_JOBS='2',CARGO_PROFILE_TEST_DEBUG='0',TEMP=str(ROOT/'tests'),TMP=str(ROOT/'tests'))
 env['PATH']=os.pathsep.join([str(Path.home()/'.cargo/bin'),env['PATH'],r'D:\msys64\ucrt64\bin'])
 if (ROOT/'target/cargo-home/registry').exists():env['CARGO_HOME']=str(ROOT/'target/cargo-home')
 if not args.no_build:subprocess.run(['cargo','build','-j','2','--target-dir',str(TARGET),'-p','aether_animation','--example','codex_w2_slots'],cwd=ROOT,env=env,check=True)
 exe=TARGET/'debug/examples'/('codex_w2_slots.exe' if os.name=='nt' else 'codex_w2_slots')
 start=time.monotonic();report={'generated_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'cases':[]}
 def record(id,a,b,tol,cmp='Blender differential'):
  e=dist(a,b);report['cases'].append(dict(id=id,type=cmp,inputs=dict(seed=None),rust_values=a,reference_values=b,max_abs_error=e if math.isfinite(e) else None,tolerance=tol,status=('EXACT_MATCH' if e==0 else 'NUMERICAL_MATCH') if e<=tol else 'FAILED'))
 with tempfile.TemporaryDirectory(prefix='codex_w2_slots_',dir=ROOT/'tests') as td:
  d=Path(td);p=d/'oracle.py';p.write_text(ORACLE,encoding='utf-8')
  b=subprocess.run([BLENDER,'--background','--factory-startup','--threads','1','--python-exit-code','7','--python',p,'--',d],cwd=ROOT,env=env,capture_output=True,encoding='utf8',errors='replace')
  if b.returncode:raise RuntimeError((b.stdout+b.stderr)[-2500:])
  oracle=json.loads((d/'slots.json').read_text(encoding='utf-8')); report.update(blender_version='5.2.2 LTS',blender_hash='d13f752e3b9c')
  report['blender_slot_api_refusals']=json.loads((d/'slot_errors.json').read_text(encoding='utf-8'))
  actual=json.loads(subprocess.check_output([exe],cwd=ROOT,env=env,encoding='utf-8'))
  errors=actual.pop('errors')
  record('slots.second_layer_refused',errors[0],int("An Action may not have more than one layer" in report['blender_slot_api_refusals'][0]),0)
  record('slots.second_strip_refused',errors[1],int("A layer may not have more than one strip" in report['blender_slot_api_refusals'][1]),0)
  record('slots.opaque_distinct_handle_count',len({v['slot'] for v in actual.values()}),len({v['slot'] for v in oracle.values()}),0)
  for key,val in oracle.items():
   for prop in ['identifier','target','values']:record('slots.'+key+'.'+prop,actual.get(key,{}).get(prop),val[prop],3e-5 if prop=='values' else 0)
  hide=json.loads((d/'hide.json').read_text(encoding='utf-8'));h=json.loads(subprocess.check_output([exe,'hide'],cwd=ROOT,env=env,encoding='utf8'))
  report['blender_second_operator_status']=hide.pop('second_operator_status')
  for key,val in hide.items():record('hide.'+key,h.get(key),val,3e-5 if key in ['source','destination','second_destination'] else 0)
 report['duration_s']=time.monotonic()-start;report['passed']=sum(c['status'].endswith('MATCH') for c in report['cases']);report['failed']=len(report['cases'])-report['passed']
 REPORT.write_text(json.dumps(report,indent=2,allow_nan=False),encoding='utf8')
 for c in report['cases']:print(c['id'],c['status'],c['max_abs_error'])
 return int(report['failed']!=0)
if __name__=='__main__':sys.exit(main())
