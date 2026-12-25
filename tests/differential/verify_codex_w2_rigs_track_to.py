"""W2 Track To: native world matrices vs genuine Blender constraints, plus legacy route."""
from pathlib import Path
import argparse,datetime,json,math,os,subprocess,sys,tempfile,time
ROOT=Path(__file__).resolve().parents[2]
TARGET=ROOT/'target/codex_w2_rigs'
REPORT=ROOT/'mapping/codex_w2_rigs_track_to_report.json'
BLENDER=Path(os.environ.get('AETHER_BLENDER',r'C:\Program Files\Blender Foundation\Blender 5.2\blender.exe'))
ORACLE=r"""
import bpy,json,sys
from mathutils import Vector,Matrix
from pathlib import Path
assert bpy.app.version[:3]==(5,2,2) and bpy.app.build_hash.startswith(b'd13f752e3b9c')
D=Path(sys.argv[-1]);bpy.ops.wm.read_factory_settings(use_empty=True)
def obj(name):
 o=bpy.data.objects.new(name,None);bpy.context.scene.collection.objects.link(o);return o
own=obj('Owner');target=obj('Target')
own.location=(.2,-.4,.7);own.rotation_euler=(.3,-.48,.21);own.scale=(1.1,.82,1.3)
target.location=(1.3,1.1,-.6);target.rotation_euler=(-.2,.37,1.2);target.scale=(.7,1.3,1.7)
bpy.context.view_layer.update()
base=own.matrix_world.copy();out={};worst=0.
for ax in range(3):
 for negative in [False,True]:
  for up in range(3):
   if up==ax:continue
   for uz in [False,True]:
    for w in [0.,.37,1.]:
     c=own.constraints.new('TRACK_TO');c.target=target;c.track_axis='TRACK_'+('NEGATIVE_' if negative else '')+'XYZ'[ax];c.up_axis='UP_'+'XYZ'[up];c.use_target_z=uz;c.influence=w
     bpy.context.view_layer.update();got=own.evaluated_get(bpy.context.evaluated_depsgraph_get()).matrix_world.copy()
     key=f'{ax}.{int(negative)}.{up}.{int(uz)}.{w}'
     out[key]=[list(row) for row in got]
     n=(target.location-own.location).normalized()
     if negative:n=-n
     u=target.matrix_world.to_3x3().col[2] if uz else Vector((0,0,1))
     p=(u-n*n.dot(u)).normalized();r=p.cross(n).normalized()
     j=3-ax-up;sign=1 if ax-up in [1,-2] else -1
     cols=[None]*3;cols[ax]=n;cols[up]=p;cols[j]=r*sign
     desired=Matrix(cols).transposed()
     q=base.to_quaternion().slerp(desired.to_quaternion(),w);m=q.to_matrix().to_4x4()
     for i in range(3):
      for j in range(3):m[i][j]*=own.scale[j]
     m.translation=own.location;worst=max(worst,max(abs(m[i][j]-got[i][j]) for i in range(4) for j in range(4)))
     own.constraints.remove(c)
print("TRACK_TO",len(out),worst)
(D/'track.json').write_text(json.dumps(out))

"""
def main():
 p=argparse.ArgumentParser();p.add_argument('--no-build',action='store_true');args=p.parse_args()
 env=dict(os.environ,PYTHONUTF8='1',PYTHONDONTWRITEBYTECODE='1',CARGO_BUILD_JOBS='2',CARGO_PROFILE_TEST_DEBUG='0',TEMP=str(ROOT/'tests'),TMP=str(ROOT/'tests'))
 env['PATH']=os.pathsep.join([str(Path.home()/'.cargo/bin'),env['PATH'],r'D:\msys64\ucrt64\bin'])
 if (ROOT/'target/cargo-home/registry').exists():env['CARGO_HOME']=str(ROOT/'target/cargo-home')
 if not args.no_build:subprocess.run(['cargo','build','-j','2','--target-dir',str(TARGET),'-p','aether_rigging','--example','codex_w2_track_to'],cwd=ROOT,env=env,check=True)
 exe=TARGET/'debug/examples'/('codex_w2_track_to.exe' if os.name=='nt' else 'codex_w2_track_to')
 start=time.monotonic();report={'generated_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'cases':[]}
 with tempfile.TemporaryDirectory(prefix='codex_w2_track_',dir=ROOT/'tests') as td:
  d=Path(td);p=d/'oracle.py';p.write_text(ORACLE,encoding='utf-8')
  b=subprocess.run([BLENDER,'--background','--factory-startup','--threads','1','--python-exit-code','7','--python',p,'--',d],cwd=ROOT,env=env,capture_output=True,encoding='utf8',errors='replace')
  if b.returncode:raise RuntimeError((b.stdout+b.stderr)[-2500:])
  oracle=json.loads((d/'track.json').read_text(encoding='utf-8')); report.update(blender_version='5.2.2 LTS',blender_hash='d13f752e3b9c')
  for w in [0.,.37,1.]:oracle['legacy.'+str(w)]=oracle['2.1.1.0.'+str(w)]
  actual=json.loads(subprocess.check_output([exe],cwd=ROOT,env=env,encoding='utf-8'))
  for k,o in oracle.items():
   r=actual.get(k)
   e=max(abs(x-y) for a,b in zip(r,o) for x,y in zip(a,b)) if r is not None and len(r)==len(o)==4 and all(len(row)==4 for row in r) else math.inf
   tol=3e-5;rel=e/max(abs(v) for row in o for v in row) if math.isfinite(e) else None
   report['cases'].append(dict(id=k,type='Blender differential'+(' legacy API replay' if k.startswith('legacy') else ''),inputs=dict(seed=None,owner=[.2,-.4,.7],target=[1.3,1.1,-.6]),rust_values=r,blender_values=o,max_abs_error=e if math.isfinite(e) else None,relative_error=rel,tolerance=tol,status=('EXACT_MATCH' if e==0 else 'NUMERICAL_MATCH') if e<=tol else 'FAILED',limitations='Positive scale TRS, world space, valid distinct track + up axes; no arbitrary shear/negative scale/owner spaces certified.'))
 report['duration_s']=time.monotonic()-start;report['passed']=sum(c['status'].endswith('MATCH') for c in report['cases']);report['failed']=len(report['cases'])-report['passed']
 REPORT.write_text(json.dumps(report,indent=2,allow_nan=False),encoding='utf8')
 for c in report['cases']:print(c['id'],c['status'],c['max_abs_error'])
 return int(report['failed']!=0)
if __name__=='__main__':sys.exit(main())
