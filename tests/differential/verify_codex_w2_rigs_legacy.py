"""W2 inspect native legacy .blend reading against Blender 5.2.2 loading real upstream fixtures."""
from pathlib import Path
import argparse,datetime,json,math,os,shutil,subprocess,sys,tempfile,time,hashlib
ROOT=Path(__file__).resolve().parents[2]
TARGET=ROOT/'target/codex_w2_rigs'
REPORT=ROOT/'mapping/codex_w2_rigs_legacy_report.json'
BLENDER=Path(os.environ.get('AETHER_BLENDER',r'C:\Program Files\Blender Foundation\Blender 5.2\blender.exe'))
FIXTURES={"legacy_26":"io_tests/blend_parsing/BHead4.blend","legacy_cube_sphere":"animation/cubesphere.blend","legacy_array":"modifier_stack/array3.blend"}
ORACLE=r"""
import bpy,json,sys
from pathlib import Path
assert bpy.app.version[:3]==(5,2,2) and bpy.app.build_hash.startswith(b'd13f752e3b9c')
D=Path(sys.argv[-1]);out={}
for p in (D/'legacy_26.blend',D/'legacy_cube_sphere.blend',D/'legacy_array.blend'):
 bpy.ops.wm.open_mainfile(filepath=str(p),load_ui=False,use_scripts=False)
 out[p.stem]=[dict(name=m.name,vertices=[list(v.co) for v in m.vertices],faces=[dict(vertices=list(f.vertices),smooth=f.use_smooth,material=f.material_index) for f in m.polygons],edges=[sorted(e.vertices) for e in m.edges]) for m in bpy.data.meshes]
(D/'legacy.json').write_text(json.dumps(out))
for k,v in out.items():print(k,[(m['name'],len(m['vertices']),len(m['faces']),len(m['edges'])) for m in v])

"""
def dist(a,b):
 if isinstance(a,list) and isinstance(b,list) and len(a)==len(b):return max((dist(x,y) for x,y in zip(a,b)),default=0.)
 if isinstance(a,dict) and isinstance(b,dict) and a.keys()==b.keys():return max((dist(a[k],b[k]) for k in a),default=0.)
 if isinstance(a,(int,float)) and isinstance(b,(int,float)) and math.isfinite(a) and math.isfinite(b):return abs(a-b)
 if isinstance(a,str) and a==b:return 0.
 return math.inf
def canonical(faces):
 def face(f):
  v=f['vertices'];return [min(v[i:]+v[:i] for i in range(len(v))),f['material'],f['smooth']]
 return sorted(map(face,faces))
def main():
 p=argparse.ArgumentParser();p.add_argument('--no-build',action='store_true');args=p.parse_args()
 env=dict(os.environ,PYTHONUTF8='1',PYTHONDONTWRITEBYTECODE='1',CARGO_BUILD_JOBS='2',CARGO_PROFILE_TEST_DEBUG='0',TEMP=str(ROOT/'tests'),TMP=str(ROOT/'tests'))
 env['PATH']=os.pathsep.join([str(Path.home()/'.cargo/bin'),env['PATH'],r'D:\msys64\ucrt64\bin'])
 if (ROOT/'target/cargo-home/registry').exists():env['CARGO_HOME']=str(ROOT/'target/cargo-home')
 if not args.no_build:subprocess.run(['cargo','build','-j','2','--target-dir',str(TARGET),'-p','aether_dna','--example','codex_w2_legacy'],cwd=ROOT,env=env,check=True)
 exe=TARGET/'debug/examples'/('codex_w2_legacy.exe' if os.name=='nt' else 'codex_w2_legacy')
 start=time.monotonic();report={'generated_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'cases':[],'fixtures':{},'limitations':['Big endian legacy files rejected by Blender 5.2.2: no differential parity claim; no older Blender installed/tested for this campaign.','Only authored direct position/topology/material-index/smooth membership, no full legacy versioning, UV/color/animation conversion.']}
 def record(id,a,b,tol,cmp='Blender differential'):
  e=dist(a,b);report['cases'].append(dict(id=id,type=cmp,inputs=dict(seed=None),rust_values=a,reference_values=b,max_abs_error=e if math.isfinite(e) else None,tolerance=tol,status=('EXACT_MATCH' if e==0 else 'NUMERICAL_MATCH') if e<=tol else 'FAILED'))
 with tempfile.TemporaryDirectory(prefix='codex_w2_legacy_',dir=ROOT/'tests') as td:
  d=Path(td);p=d/'oracle.py';p.write_text(ORACLE,encoding='utf-8')
  for key,rel in FIXTURES.items():
   f=ROOT/'upstream/blender/tests/files'/rel
   shutil.copyfile(f,d/(key+'.blend'));report['fixtures'][key]={'file':rel,'sha256':hashlib.sha256(f.read_bytes()).hexdigest()}
  b=subprocess.run([BLENDER,'--background','--factory-startup','--disable-autoexec','--threads','1','--python-exit-code','7','--python',p,'--',d],cwd=ROOT,env=env,capture_output=True,encoding='utf8',errors='replace')
  if b.returncode:raise RuntimeError((b.stdout+b.stderr)[-2500:])
  oracle=json.loads((d/'legacy.json').read_text(encoding='utf-8')); report.update(blender_version='5.2.2 LTS',blender_hash='d13f752e3b9c')
  for key,blender_meshes in oracle.items():
   try:
    info=json.loads(subprocess.check_output([exe,d/(key+'.blend')],cwd=ROOT,env=env,encoding='utf-8'))
    report['fixtures'][key].update({k:info[k] for k in ('version','pointer_size','little_endian','compression')})
    actual={m['name']:m for m in info['meshes']};expected={m['name']:m for m in blender_meshes}
    record(key+'.mesh_names',sorted(actual),sorted(expected),0)
    for name,b in expected.items():
     a=actual.get(name,{})
     for label,fun in [('vertices',lambda x:x),('faces',canonical),('edges',lambda x:sorted(map(sorted,x)))]:
      record(key+'.'+name+'.'+label,fun(a[label]) if label in a else a.get('error'),fun(b[label]),1e-7 if label=='vertices' else 0)
   except Exception as e:record(key+'.exception',str(e),'success',0)
  neg=subprocess.check_output([exe,d/'legacy_26.blend','--negative'],cwd=ROOT,env=env,encoding='utf-8').strip()
  record('gzip.corrupt_crc',neg,'REJECTED_CRC',0,'native expected error')
 report['duration_s']=time.monotonic()-start;report['passed']=sum(c['status'].endswith('MATCH') for c in report['cases']);report['failed']=len(report['cases'])-report['passed']
 REPORT.write_text(json.dumps(report,indent=2,allow_nan=False),encoding='utf8')
 for c in report['cases']:print(c['id'],c['status'],c['max_abs_error'])
 return int(report['failed']!=0)
if __name__=='__main__':sys.exit(main())
