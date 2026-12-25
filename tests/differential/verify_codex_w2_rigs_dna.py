"""W2 .blend real linked ID override reader oracle and failure path."""
from pathlib import Path
import argparse, datetime,json, math, os, subprocess,tempfile,time,sys
ROOT=Path(__file__).resolve().parents[2]
TARGET=ROOT/'target/codex_w2_rigs'
REPORT=ROOT/'mapping/codex_w2_rigs_dna_report.json'
BLENDER=Path(os.environ.get('AETHER_BLENDER',r'C:\Program Files\Blender Foundation\Blender 5.2\blender.exe'))
ORACLE=r"""
import bpy,json,sys
from pathlib import Path
assert bpy.app.version[:3]==(5,2,2) and bpy.app.build_hash.startswith(b'd13f752e3b9c')
D=Path(sys.argv[-1]);bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add();o=bpy.context.object;o.name='SourceObject';o.location=(.1,.2,.3);o.modifiers.new('ReferenceBevel','BEVEL').width=.125
bpy.ops.wm.save_as_mainfile(filepath=str(D/'library.blend'),compress=False)
bpy.ops.wm.read_factory_settings(use_empty=True)
with bpy.data.libraries.load(str(D/'library.blend'),link=True) as (source,dest):dest.objects=['SourceObject']
linked=dest.objects[0];bpy.context.collection.objects.link(linked)
over=linked.override_create(remap_local_usages=True)
if not over.users_collection:bpy.context.collection.objects.link(over)
over.location=(1.25,-2.5,3.75);over.scale=(1.1,1.2,.9);over.modifiers.new('AddedSmooth','SMOOTH').factor=.3;over.modifiers['ReferenceBevel'].width=.25
print("override",over.name,over.override_library,over.override_library.reference.name)
over.override_library.operations_update()
bpy.ops.wm.save_as_mainfile(filepath=str(D/'override.blend'),compress=False)
bpy.ops.wm.open_mainfile(filepath=str(D/'override.blend'))
out=[]
for o in bpy.data.objects:
 if not o.override_library:continue
 p=o.override_library
 out.append(dict(id_name='OB'+o.name,reference_name='OB'+p.reference.name,location=list(o.location),scale=list(o.scale),modifiers=[m.name for m in o.modifiers],properties=[dict(path=x.rna_path,operations=[dict(operation=i.operation,reference_index=i.subitem_reference_index,local_index=i.subitem_local_index,reference_name=i.subitem_reference_name,local_name=i.subitem_local_name) for i in x.operations]) for x in p.properties]))
print(out)
(D/'override.json').write_text(json.dumps(out))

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
 if not args.no_build:subprocess.run(['cargo','build','-j','2','--target-dir',str(TARGET),'-p','aether_dna','--example','codex_w2_overrides'],cwd=ROOT,env=env,check=True)
 exe=TARGET/'debug/examples'/('codex_w2_overrides.exe' if os.name=='nt' else 'codex_w2_overrides')
 start=time.monotonic();report={'generated_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'cases':[]}
 def record(id,a,b,tol,cmp='Blender differential'):
  e=dist(a,b);report['cases'].append(dict(id=id,type=cmp,inputs=dict(seed=None),rust_values=a,reference_values=b,max_abs_error=e if math.isfinite(e) else None,tolerance=tol,status=('EXACT_MATCH' if e==0 else 'NUMERICAL_MATCH') if e<=tol else 'FAILED'))
 with tempfile.TemporaryDirectory(prefix='codex_w2_overrides_',dir=ROOT/'tests') as td:
  d=Path(td);p=d/'oracle.py';p.write_text(ORACLE,encoding='utf-8')
  b=subprocess.run([BLENDER,'--background','--factory-startup','--threads','1','--python-exit-code','7','--python',p,'--',d],cwd=ROOT,env=env,capture_output=True,encoding='utf8',errors='replace')
  if b.returncode:raise RuntimeError((b.stdout+b.stderr)[-2500:])
  oracle=json.loads((d/'override.json').read_text(encoding='utf-8')); report.update(blender_version='5.2.2 LTS',blender_hash='d13f752e3b9c')
  try:
   lines=subprocess.check_output([exe,d/'override.blend'],cwd=ROOT,env=env,encoding='utf-8').splitlines();out=[];props=None
   for line in lines:
    s=line.split('\t')
    if s[0]=='LIB':
     record('override.library_filepath',s[1],'//library.blend',0)
    elif s[0]=='ID':
     actual={'id_name':s[1],'reference_name':s[2],'properties':[],'modifiers':[]};out.append(actual);props={}
     record('override.reference_pointer_distinct',int(int(s[3])!=int(s[4]) and int(s[4])!=0),1,0,'native pointer integrity')
    elif s[0]=='TRANSFORM':actual.update(location=list(map(float,s[1:4])),scale=list(map(float,s[4:])))
    elif s[0]=='MOD':actual['modifiers'].append(s[1])
    elif s[0]=='OP':
     p=props.get(s[1])
     if p is None:p={'path':s[1],'operations':[]};actual['properties'].append(p);props[s[1]]=p
     p['operations'].append(dict(operation=s[2],reference_index=int(s[3]),local_index=int(s[4]),reference_name=s[5],local_name=s[6]))
   assert len(out)==len(oracle)==1
   for key,val in oracle[0].items():record('override.'+key,out[0].get(key),val,3e-5 if key in ['location','scale'] else 0)
   neg=subprocess.check_output([exe,d/'override.blend','--cycle'],cwd=ROOT,env=env,encoding='utf-8').strip()
   record('override.cycle_rejected',neg,'REJECTED_CYCLE',0,'native negative guard')
  except Exception as e:record('campaign_error',str(e),'success',0)
 report['duration_s']=time.monotonic()-start;report['passed']=sum(c['status'].endswith('MATCH') for c in report['cases']);report['failed']=len(report['cases'])-report['passed']
 REPORT.write_text(json.dumps(report,indent=2,allow_nan=False),encoding='utf8')
 for c in report['cases']:print(c['id'],c['status'],c['max_abs_error'])
 return int(report['failed']!=0)
if __name__=='__main__':sys.exit(main())
