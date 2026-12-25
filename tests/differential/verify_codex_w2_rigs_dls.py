"""W2 bounded rigid revolute DLS position-task quality vs genuine Blender iTaSC DLS."""
from pathlib import Path
import argparse,datetime,json,math,os,subprocess,sys,tempfile,time
ROOT=Path(__file__).resolve().parents[2]
TARGET=ROOT/'target/codex_w2_rigs'
REPORT=ROOT/'mapping/codex_w2_rigs_dls_report.json'
BLENDER=Path(os.environ.get('AETHER_BLENDER',r'C:\Program Files\Blender Foundation\Blender 5.2\blender.exe'))
ORACLE=r"""
import bpy,json,math,sys
from pathlib import Path
assert bpy.app.version[:3]==(5,2,2) and bpy.app.build_hash.startswith(b'd13f752e3b9c')
D=Path(sys.argv[-1]);out={}
for i,(target,initial,limits) in enumerate([
 ((-.65,1.30,0.),(-.15,.85),((-1.4,1.3),(.2,2.4))),
 ((.65,1.3,0.),(.12,-.7),((-1.3,1.4),(-2.4,-.2))),
 ((-.2,1.82,0.),(-.3,.7),((-1.4,1.3),(.15,2.3))),
 ((0.,2.8,0.),(-.1,.3),((-1.4,1.3),(-2.,2.))),
]):
 bpy.ops.wm.read_factory_settings(use_empty=True)
 a=bpy.data.armatures.new('TwoBone');ob=bpy.data.objects.new('TwoBone',a);bpy.context.scene.collection.objects.link(ob)
 bpy.context.view_layer.objects.active=ob;ob.select_set(True);bpy.ops.object.mode_set(mode='EDIT')
 p=a.edit_bones.new('Upper');p.head=(0,0,0);p.tail=(0,1.1,0)
 q=a.edit_bones.new('Lower');q.head=p.tail;q.tail=(0,1.9,0);q.parent=p;q.use_connect=True
 bpy.ops.object.mode_set(mode='OBJECT');ob.pose.ik_solver='ITASC';param=ob.pose.ik_param
 print('param',param.mode,param.solver,param.precision,param.iterations)
 param.solver='DLS'
 param.precision=0.00001
 param.iterations=500
 for j,name in enumerate(['Upper','Lower']):
  b=ob.pose.bones[name];b.rotation_mode='XYZ';b.rotation_euler.z=initial[j]
  b.lock_ik_x=b.lock_ik_y=True;b.use_ik_limit_z=True;b.ik_min_z,b.ik_max_z=limits[j]
 tar=bpy.data.objects.new('Target',None);bpy.context.scene.collection.objects.link(tar);tar.location=target
 c=ob.pose.bones['Lower'].constraints.new('IK');c.target=tar;c.chain_count=2;c.use_rotation=False;c.use_tail=True
 bpy.context.view_layer.update();ev=ob.evaluated_get(bpy.context.evaluated_depsgraph_get());bs=[ev.pose.bones[n] for n in ['Upper','Lower']]
 out[str(i)]={'joints':[list(b.head) for b in bs]+[list(bs[-1].tail)],'matrices':[[list(row) for row in b.matrix] for b in bs],'target_error':(bs[-1].tail-tar.location).length}
 print(i,out[str(i)]['joints'],out[str(i)]['target_error'])
(D/'ik.json').write_text(json.dumps(out))

"""
def dist(a,b):
 if isinstance(a,list) and isinstance(b,list) and len(a)==len(b):return max((dist(x,y) for x,y in zip(a,b)),default=0.)
 if isinstance(a,(int,float)) and isinstance(b,(int,float)) and math.isfinite(a) and math.isfinite(b):return abs(a-b)
 return math.inf
def main():
 p=argparse.ArgumentParser();p.add_argument('--no-build',action='store_true');args=p.parse_args()
 env=dict(os.environ,PYTHONUTF8='1',PYTHONDONTWRITEBYTECODE='1',CARGO_BUILD_JOBS='2',CARGO_PROFILE_TEST_DEBUG='0',TEMP=str(ROOT/'tests'),TMP=str(ROOT/'tests'))
 env['PATH']=os.pathsep.join([str(Path.home()/'.cargo/bin'),env['PATH'],r'D:\msys64\ucrt64\bin'])
 if (ROOT/'target/cargo-home/registry').exists():env['CARGO_HOME']=str(ROOT/'target/cargo-home')
 if not args.no_build:subprocess.run(['cargo','build','-j','2','--target-dir',str(TARGET),'-p','aether_rigging','--example','codex_w2_task_ik'],cwd=ROOT,env=env,check=True)
 exe=TARGET/'debug/examples'/('codex_w2_task_ik.exe' if os.name=='nt' else 'codex_w2_task_ik')
 start=time.monotonic();report={'generated_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'cases':[],'limitations':['Explicit rigid single-axis chain with one position goal. This damped least squares task kernel is not an iTaSC full-state/SDLS/modal/simulation port. Solver damping/iterations differ intentionally; quality goals compare endpoint, branches/limits and matrices.']}
 limits=[((-1.4,1.3),(.2,2.4)),((-1.3,1.4),(-2.4,-.2)),((-1.4,1.3),(.15,2.3)),((-1.4,1.3),(-2.,2.))]
 with tempfile.TemporaryDirectory(prefix='codex_w2_dls_',dir=ROOT/'tests') as td:
  d=Path(td);p=d/'oracle.py';p.write_text(ORACLE,encoding='utf-8')
  b=subprocess.run([BLENDER,'--background','--factory-startup','--threads','1','--python-exit-code','7','--python',p,'--',d],cwd=ROOT,env=env,capture_output=True,encoding='utf8',errors='replace')
  if b.returncode:raise RuntimeError((b.stdout+b.stderr)[-2500:])
  oracle=json.loads((d/'ik.json').read_text(encoding='utf-8')); report.update(blender_version='5.2.2 LTS',blender_hash='d13f752e3b9c')
  actual=json.loads(subprocess.check_output([exe],cwd=ROOT,env=env,encoding='utf-8'))
  for k,o in oracle.items():
   r=actual[k];i=int(k)
   ep=dist(r['joints'],o['joints']);em=dist(r['matrices'],o['matrices']);er=abs(r['target_error']-o['target_error']);tol=0.003
   inside=all(lo-1e-10<=q<=hi+1e-10 for q,(lo,hi) in zip(r['angles'],limits[i]))
   reach=(r['reached'] and r['target_error']<=1.1e-7) if i<3 else (not r['reached'] and er<=0.001)
   lengths=[math.dist(a,b) for a,b in zip(r['joints'],r['joints'][1:])]
   max_radius_error=max(abs(a-b) for a,b in zip(lengths,[1.1,0.8]))
   ok=ep<=0.002 and em<=tol and reach and inside and max_radius_error<1e-8
   report['cases'].append(dict(id='itasc_dls_position.'+k,type='QUALITY_COMPARISON',inputs=dict(seed=None,limits=limits[i],blender_solver='DLS',blender_precision=1e-5,blender_iterations=500,native_damping=.05,native_max_step=.2,native_tolerance=1e-7,native_iterations=1000),rust_values=r,blender_values=o,max_abs_error=max(ep,em),relative_error=max(ep,em)/max(abs(x) for m in o['matrices'] for row in m for x in row),tolerance=tol,status='QUALITY_COMPARISON' if ok else 'FAILED',metrics=dict(joints_abs=ep,matrix_abs=em,residual_difference=er,limits_preserved=inside,max_length_error=max_radius_error,correct_reach_state=reach),limitations='No mathematical equivalence of complete iTaSC solver.'))
 report['duration_s']=time.monotonic()-start;report['passed']=sum(c['status']=='QUALITY_COMPARISON' for c in report['cases']);report['failed']=len(report['cases'])-report['passed']
 REPORT.write_text(json.dumps(report,indent=2,allow_nan=False),encoding='utf8')
 for c in report['cases']:print(c['id'],c['status'],c['metrics'])
 return int(report['failed']!=0)
if __name__=='__main__':sys.exit(main())
