"""W2 checked world positive-TRS copy and limit constraint matrix differential."""
from pathlib import Path
import argparse,datetime,json,math,os,subprocess,sys,tempfile,time
ROOT=Path(__file__).resolve().parents[2]
TARGET=ROOT/'target/codex_w2_rigs'
REPORT=ROOT/'mapping/codex_w2_rigs_copy_limits_report.json'
BLENDER=Path(os.environ.get('AETHER_BLENDER',r'C:\Program Files\Blender Foundation\Blender 5.2\blender.exe'))
ORACLE=r"""
import bpy,json,sys
from pathlib import Path
assert bpy.app.version[:3]==(5,2,2) and bpy.app.build_hash.startswith(b'd13f752e3b9c')
D=Path(sys.argv[-1]);bpy.ops.wm.read_factory_settings(use_empty=True)
def obj(name):
 o=bpy.data.objects.new(name,None);bpy.context.scene.collection.objects.link(o);return o
own=obj('Owner');target=obj('Target');own.location=(.2,-.4,.7);own.scale=(1.1,.82,1.3)
target.location=(1.3,1.1,-.6);target.scale=(.7,1.3,1.7)
out={};masks=[(True,True,True),(True,False,True)]
def sample(k,c,extra=None):
 bpy.context.view_layer.update()
 out[k]=dict(matrix=[list(row) for row in own.evaluated_get(bpy.context.evaluated_depsgraph_get()).matrix_world])
 if extra:out[k].update(extra(c))
 own.constraints.remove(c)
for case,(re,te) in enumerate([((.3,-.48,.21),(-.2,.37,1.2)),((2.4,-1.05,2.1),(-2.7,.91,-2.4))]):
 own.rotation_euler=re;target.rotation_euler=te
 for order in ['XYZ','XZY','YXZ','YZX','ZXY','ZYX']:
  for mode in ['REPLACE','ADD','BEFORE','AFTER','OFFSET']:
   for j,mask in enumerate(masks):
    for w in [.37,1.]:
     c=own.constraints.new('COPY_ROTATION');c.target=target;c.euler_order=order;c.mix_mode=mode;c.use_x,c.use_y,c.use_z=mask;c.invert_x,c.invert_y,c.invert_z=False,True,True;c.influence=w
     sample(f'rotation.{case}.{order}.{mode}.{j}.{w}',c)
own.rotation_euler=(.3,-.48,.21);target.rotation_euler=(-.2,.37,1.2)
for j,mask in enumerate(masks):
 for off in [False,True]:
  for w in [.37,1.]:
   c=own.constraints.new('COPY_LOCATION');c.target=target;c.use_x,c.use_y,c.use_z=mask;c.invert_x,c.invert_y,c.invert_z=True,False,True;c.use_offset=off;c.influence=w
   sample(f'location.{j}.{int(off)}.{w}',c)
for j,mask in enumerate(masks):
 for uni in [False,True]:
  for mode in ['NONE','MULTIPLY','ADD']:
   for power in [.5,1.3]:
    for w in [.37,1.]:
     c=own.constraints.new('COPY_SCALE');c.target=target;c.use_x,c.use_y,c.use_z=mask;c.use_make_uniform=uni;c.power=power;c.use_offset=mode!='NONE';c.use_add=mode=='ADD';c.influence=w
     sample(f'scale.{j}.{int(uni)}.{mode}.{power}.{w}',c)
for radius in [0.,.5,3.]:
 for mode in ['LIMITDIST_INSIDE','LIMITDIST_OUTSIDE','LIMITDIST_ONSURFACE']:
  for w in [.37,1.]:
   c=own.constraints.new('LIMIT_DISTANCE');c.target=target;c.limit_mode=mode;c.distance=radius;c.influence=w
   sample(f'distance.{radius}.{mode}.{w}',c,lambda c:dict(radius=c.distance))
for w in [.37,1.]:
 c=own.constraints.new('LIMIT_SCALE');c.use_min_x=c.use_max_y=c.use_max_z=True;c.min_x=1.4;c.max_y=.65;c.max_z=.92;c.influence=w
 sample(f'scale_limit.{w}',c)
print('COPY_CONSTRAINTS',len(out))
(D/'copy_limits.json').write_text(json.dumps(out))

"""
def dist(a,b):
 if isinstance(a,list) and isinstance(b,list) and len(a)==len(b):return max((dist(x,y) for x,y in zip(a,b)),default=0.)
 if isinstance(a,dict) and isinstance(b,dict) and a.keys()==b.keys():return max((dist(a[k],b[k]) for k in a),default=0.)
 if isinstance(a,(int,float)) and isinstance(b,(int,float)) and math.isfinite(a) and math.isfinite(b):return abs(a-b)
 return math.inf
def main():
 p=argparse.ArgumentParser();p.add_argument('--no-build',action='store_true');args=p.parse_args()
 env=dict(os.environ,PYTHONUTF8='1',PYTHONDONTWRITEBYTECODE='1',CARGO_BUILD_JOBS='2',CARGO_PROFILE_TEST_DEBUG='0',TEMP=str(ROOT/'tests'),TMP=str(ROOT/'tests'))
 env['PATH']=os.pathsep.join([str(Path.home()/'.cargo/bin'),env['PATH'],r'D:\msys64\ucrt64\bin'])
 if (ROOT/'target/cargo-home/registry').exists():env['CARGO_HOME']=str(ROOT/'target/cargo-home')
 if not args.no_build:subprocess.run(['cargo','build','-j','2','--target-dir',str(TARGET),'-p','aether_rigging','--example','codex_w2_copy_limits'],cwd=ROOT,env=env,check=True)
 exe=TARGET/'debug/examples'/('codex_w2_copy_limits.exe' if os.name=='nt' else 'codex_w2_copy_limits')
 start=time.monotonic();report={'generated_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'cases':[]}
 with tempfile.TemporaryDirectory(prefix='codex_w2_copy_limits_',dir=ROOT/'tests') as td:
  d=Path(td);p=d/'oracle.py';p.write_text(ORACLE,encoding='utf-8')
  b=subprocess.run([BLENDER,'--background','--factory-startup','--threads','1','--python-exit-code','7','--python',p,'--',d],cwd=ROOT,env=env,capture_output=True,encoding='utf8',errors='replace')
  if b.returncode:raise RuntimeError((b.stdout+b.stderr)[-2500:])
  oracle=json.loads((d/'copy_limits.json').read_text(encoding='utf-8')); report.update(blender_version='5.2.2 LTS',blender_hash='d13f752e3b9c')
  actual=json.loads(subprocess.check_output([exe],cwd=ROOT,env=env,encoding='utf-8'))
  assert len(oracle)==316
  for k,o in oracle.items():
   r=actual.get(k);e=dist(r,o);tol=3e-5;rel=e/max(abs(v) for row in o['matrix'] for v in row) if math.isfinite(e) else None
   report['cases'].append(dict(id=k,type='Blender differential',inputs=dict(seed=None,owner=[.2,-.4,.7],target=[1.3,1.1,-.6]),rust_values=r,blender_values=o,max_abs_error=e if math.isfinite(e) else None,relative_error=rel,tolerance=tol,status=('EXACT_MATCH' if e==0 else 'NUMERICAL_MATCH') if e<=tol else 'FAILED',limitations='World-space positive TRS only; no arbitrary shear, negative-scale decomposition or general owner/target space composition.'))
 report['duration_s']=time.monotonic()-start;report['passed']=sum(c['status'].endswith('MATCH') for c in report['cases']);report['failed']=len(report['cases'])-report['passed']
 REPORT.write_text(json.dumps(report,indent=2,allow_nan=False),encoding='utf8')
 for c in report['cases']:print(c['id'],c['status'],c['max_abs_error'])
 return int(report['failed']!=0)
if __name__=='__main__':sys.exit(main())
