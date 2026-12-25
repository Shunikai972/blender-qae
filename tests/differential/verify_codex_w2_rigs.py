"""W2 rigs: FBX from both native and an independent authored Blender scene."""
from pathlib import Path
import argparse, datetime, json, math, os, struct, subprocess, sys, tempfile, time
ROOT=Path(__file__).resolve().parents[2]
REPORT=ROOT/'mapping/codex_w2_rigs_fbx_report.json'
TARGET=ROOT/'target/codex_w2_rigs'
BLENDER=Path(os.environ.get('AETHER_BLENDER',r'C:\Program Files\Blender Foundation\Blender 5.2\blender.exe'))
HASH='d13f752e3b9c'
ORACLE=r"""
import bpy,json,sys
from pathlib import Path
assert bpy.app.version[:3]==(5,2,2) and bpy.app.build_hash.startswith(b'd13f752e3b9c')
D=Path(sys.argv[-1])
from mathutils import Quaternion
from pxr import Sdf
from pathlib import Path
import math,sys,bpy,json
D=Path(sys.argv[-1]);bpy.ops.wm.read_factory_settings(use_empty=True)
sc=bpy.context.scene; sc.frame_start=1;sc.frame_end=9
ad=bpy.data.armatures.new("ImportedSkel"); arm=bpy.data.objects.new("RigFromBlender",ad)
bpy.context.collection.objects.link(arm);bpy.context.view_layer.objects.active=arm
arm.select_set(True);bpy.ops.object.mode_set(mode='EDIT')
desc=[(-1,(.2,.1,.05),(.48,.8,.42),.21,False),(0,(.48,.8,.42),(.7,1.3,.77),-.31,True),(1,(.7,1.3,.77),(1.2,1.9,.8),.07,True),(0,(-.2,.61,.41),(-.49,1.1,.83),-.38,False),(3,(-.49,1.1,.83),(-.62,1.4,1.3),.19,True)]
for i,(parent,head,tail,roll,connected) in enumerate(desc):
 b=ad.edit_bones.new('J%d'%i);b.head=head;b.tail=tail;b.roll=roll
 if parent>=0: b.parent=ad.edit_bones['J%d'%parent];b.use_connect=connected
bpy.ops.object.mode_set(mode='OBJECT')
me=bpy.data.meshes.new("ForeignGeo");me.from_pydata([(.1,.2,.4),(.85,.3,.2),(-.3,1,.6),(.2,1.15,.85)],[],[(0,1,2),(0,2,3)])
ob=bpy.data.objects.new("ForeignMesh",me);bpy.context.collection.objects.link(ob)
ob.parent=arm
for j in range(5):
 vg=ob.vertex_groups.new(name="J%d"%j)
 for i in range(4):
  if j!=(i+2)%5:vg.add([i],((j+i)%5+1)/sum((l+i)%5+1 for l in range(5) if l!=(i+2)%5),'REPLACE')
m=ob.modifiers.new('Skin','ARMATURE');m.object=arm
for f,x in ((1,0.),(4,.3),(9,.66)):
 sc.frame_set(f)
 for j,b in enumerate(arm.pose.bones):
  b.rotation_mode='QUATERNION'
  b.rotation_quaternion=Quaternion((j+1,2-j,0.75),x*(j+1)*.4)
  if not b.bone.use_connect: b.location=(x*.1,-x*.2,x*.07)
  b.scale=(1+x/8,1-x*.08,1+x*.03) if j==0 else (1,1,1)
  for p in ['rotation_quaternion','location','scale']:b.keyframe_insert(data_path=p,frame=f)
sc.frame_set(1)
def samples(ob,offset=0):
 out=[]
 for f in [1,2,4,6,9]:
  sc.frame_set(f+offset);dg=bpy.context.evaluated_depsgraph_get();o=ob.evaluated_get(dg)
  out.append([list(o.matrix_world@v.co) for v in o.data.vertices])
 return out
before=samples(ob)
sc.frame_set(1)
assert bpy.ops.export_scene.fbx(filepath=str(D/'foreign.fbx'),object_types={'ARMATURE','MESH'},bake_anim=True,bake_anim_use_all_actions=False,bake_anim_use_nla_strips=False,bake_anim_simplify_factor=0.,axis_forward='-Y',axis_up='Z',apply_unit_scale=True,add_leaf_bones=False)=={'FINISHED'}
bpy.ops.wm.read_factory_settings(use_empty=True);sc=bpy.context.scene
assert bpy.ops.wm.fbx_import(filepath=str(D/'foreign.fbx'))=={'FINISHED'}
ob=next(o for o in sc.objects if o.type=='MESH')
after=samples(ob,1)
print("ROUNDTRIP_SOURCE_DRIFT",max(abs(x-y) for a,b in zip(before,after) for v,w in zip(a,b) for x,y in zip(v,w)))
print("FIRST_POSES", [(aa[0],bb[0]) for aa,bb in zip(before,after)]);print("ACT_RANGE",[list(a.frame_range) for a in bpy.data.actions]);print("ACTIONS_REIMPORTED",[a.name for a in bpy.data.actions]); print("BONES_REIMPORTED", [(b.name,b.use_connect) for b in next(o for o in sc.objects if o.type=='ARMATURE').data.bones])
weights={g.name:[next((w.weight for w in v.groups if w.group==g.index),0.) for v in ob.data.vertices] for g in ob.vertex_groups}
(D/'foreign.json').write_text(json.dumps({"verts":after,"weights":weights,"roundtrip_source_drift":max(abs(x-y) for a,b in zip(before,after) for v,w in zip(a,b) for x,y in zip(v,w))}))
bpy.ops.wm.read_factory_settings(use_empty=True)
sc=bpy.context.scene
assert bpy.ops.wm.fbx_import(filepath=str(D/'w2.fbx'))=={'FINISHED'}
ob=next(o for o in sc.objects if o.type=='MESH')
out=[]
for f in [1,4,9]:
 sc.frame_set(f);dg=bpy.context.evaluated_depsgraph_get();o=ob.evaluated_get(dg)
 out.append([list(o.matrix_world@v.co) for v in o.data.vertices])
(D/'w2_blender.json').write_text(json.dumps({"verts":out,"version":bpy.app.version_string,"hash":bpy.app.build_hash.decode()}),encoding='utf-8')
"""
def dist(a,b):
 if isinstance(a,list) and isinstance(b,list) and len(a)==len(b):return max((dist(x,y) for x,y in zip(a,b)),default=0.)
 if isinstance(a,dict) and isinstance(b,dict) and a.keys()==b.keys():return max((dist(a[k],b[k]) for k in a),default=0.)
 if isinstance(a,(int,float)) and isinstance(b,(int,float)) and math.isfinite(a) and math.isfinite(b):return abs(a-b)
 return math.inf
def main():
 parser=argparse.ArgumentParser();parser.add_argument('--no-build',action='store_true');args=parser.parse_args()
 env=dict(os.environ,PYTHONUTF8='1',PYTHONDONTWRITEBYTECODE='1',CARGO_BUILD_JOBS='2',CARGO_PROFILE_TEST_DEBUG='0',TEMP=str(ROOT/'tests'),TMP=str(ROOT/'tests'))
 env['PATH']=os.pathsep.join([str(Path.home()/'.cargo/bin'),env['PATH'],r'D:\msys64\ucrt64\bin'])
 if (ROOT/'target/cargo-home/registry').exists():env['CARGO_HOME']=str(ROOT/'target/cargo-home')
 if not args.no_build:subprocess.run(['cargo','build','-j','2','--target-dir',str(TARGET),'-p','aether_io','--example','codex_w2_rigs'],cwd=ROOT,env=env,check=True)
 exe=TARGET/'debug/examples'/('codex_w2_rigs.exe' if os.name=='nt' else 'codex_w2_rigs')
 report={'generated_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'cases':[]}
 def record(name,r,b,tol,scope='Blender differential',err=None):
  e=dist(r,b)
  report['cases'].append(dict(id=name,type=scope,inputs=dict(seed=None,frames=[1,4,9] if not name.startswith('foreign') else [2,3,5,7,10]),rust_values=r,reference_values=b,tolerance=tol,max_abs_error=e if math.isfinite(e) else None,status=('EXACT_MATCH' if e==0 else 'NUMERICAL_MATCH') if e<=tol else 'FAILED',limitations=err))
 def run(*cmd):
  p=subprocess.run(list(map(str,cmd)),cwd=ROOT,env=env,capture_output=True,encoding='utf8',errors='replace')
  if p.returncode:raise RuntimeError((p.stderr+p.stdout)[-3000:])
  return p.stdout
 start=time.monotonic()
 with tempfile.TemporaryDirectory(prefix='codex_w2_rigs_',dir=ROOT/'tests') as td:
  d=Path(td);p=d/'oracle.py';p.write_text(ORACLE,encoding='utf-8')
  try:
   actual=json.loads(run(exe,'write',d/'w2.fbx'))
   run(BLENDER,'--background','--factory-startup','--threads','2','--python-exit-code','7','--python',p,'--',d)
   oracle=json.loads((d/'w2_blender.json').read_text(encoding='utf-8')); report.update(blender_version=oracle['version'],blender_hash=oracle['hash'])
   record('oriented_export.animated_vertices',actual['verts'],oracle['verts'],3e-5)
   for label,x,y in [('world_matrices','import_world','world'),('bind_matrices','import_bind','bind'),('animated_vertices','import_verts','verts')]:
    record('oriented_native_roundtrip.'+label,actual[x],actual[y],3e-5,'native roundtrip (not Blender)')
   foreign=json.loads((d/'foreign.json').read_text(encoding='utf-8'))
   report['blender_foreign_export_roundtrip_drift']=foreign['roundtrip_source_drift']
   a=json.loads(run(exe,'foreign',d/'foreign.fbx'))
   record('foreign.animated_vertices',a['verts'],foreign['verts'],3e-5)
   record('foreign.membership_weights',a['weights'],foreign['weights'],1e-7)
  except Exception as e:record('campaign_error',None,None,0,err=str(e))
 report['duration_s']=time.monotonic()-start
 report['passed']=sum(c['status'].endswith('MATCH') for c in report['cases'])
 report['failed']=len(report['cases'])-report['passed']
 REPORT.write_text(json.dumps(report,indent=2,allow_nan=False),encoding='utf-8')
 for c in report['cases']:print(c['id'],c['status'],c['max_abs_error'],c['limitations'] or '')
 return int(report['failed']!=0)
if __name__=='__main__':sys.exit(main())
