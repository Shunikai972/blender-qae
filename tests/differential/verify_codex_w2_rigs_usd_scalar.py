"""W2 scalar USD compose proof: real PXR Crate files authored and resolved in Blender."""
from pathlib import Path
import argparse,datetime,json,math,os,subprocess,sys,tempfile,time
ROOT=Path(__file__).resolve().parents[2]
TARGET=ROOT/'target/codex_w2_rigs'
REPORT=ROOT/'mapping/codex_w2_rigs_usd_scalar_report.json'
BLENDER=Path(os.environ.get('AETHER_BLENDER',r'C:\Program Files\Blender Foundation\Blender 5.2\blender.exe'))
ORACLE=r"""
from pxr import Sdf,Usd,Gf
from pathlib import Path
import bpy,json,sys
D=Path(sys.argv[-1]);assert bpy.app.version[:3]==(5,2,2) and bpy.app.build_hash.startswith(b'd13f752e3b9c')
T=Sdf.ValueTypeNames
def prop(p,name,typ,val):a=p.CreateAttribute(name,typ);a.Set(val);return a
def stage(name):return Usd.Stage.CreateNew(str(D/name))
for asset,value,label in [('baseA.usdc',10,'A'),('baseB.usdc',20,'B')]:
 s=stage(asset);p=s.DefinePrim('/Asset','Xform');s.SetDefaultPrim(p)
 prop(p,'value',T.Int,value);prop(p,'tag',T.Token,label);prop(p,'blocked',T.Int,99);prop(p,label+'Only',T.Bool,True)
 prop(p,'large',T.Int64,1234567890123);prop(p,'fraction',T.Double,0.1234567890123)
 child=s.DefinePrim('/Asset/Child','Xform');prop(child,'note',T.String,label+' child');prop(child,'vector',T.Float3,Gf.Vec3f(1.25,-2.5,0.75))
 assert s.GetRootLayer().Save()
weak=stage('weak.usdc');p=weak.DefinePrim('/Sub','Xform');prop(p,'w',T.Int,1);prop(p,'weakOnly',T.String,'weak')
p=weak.DefinePrim('/External','Xform');prop(p,'value',T.Int,7)
p=weak.DefinePrim('/List','Xform');p.GetReferences().SetReferences([Sdf.Reference('baseA.usdc','/Asset'),Sdf.Reference('baseB.usdc','/Asset')])
p=weak.DefinePrim('/Empty','Xform');p.GetReferences().AddReference('baseA.usdc','/Asset')
assert weak.GetRootLayer().Save()
strong=stage('strong.usdc');p=strong.DefinePrim('/Sub','Xform');prop(p,'w',T.Int,2);prop(p,'strongOnly',T.Bool,True);assert strong.GetRootLayer().Save()
root=stage('root.usdc');root.GetRootLayer().subLayerPaths=['strong.usdc','weak.usdc']
p=root.DefinePrim('/Sub','Xform');prop(p,'top',T.Token,'TOP')
p=root.DefinePrim('/External');p.GetReferences().AddReference('baseA.usdc','/Asset');p.CreateAttribute('blocked',T.Int).Block()
p=root.DefinePrim('/DefaultCopy');p.GetReferences().AddReference('baseB.usdc')
p=root.DefinePrim('/List');p.GetReferences().RemoveReference(Sdf.Reference('baseA.usdc','/Asset'))
p=root.DefinePrim('/Empty');p.GetReferences().SetReferences([])
base=root.DefinePrim('/LocalBase','Xform');prop(base,'flag',T.Bool,True);c=root.DefinePrim('/LocalBase/Child','Xform');prop(c,'name',T.String,'internal')
p=root.DefinePrim('/Internal');p.GetReferences().AddInternalReference('/LocalBase')
v=root.DefinePrim('/Variant','Xform');vs=v.GetVariantSets().AddVariantSet('kind')
for choice in ['red','blue']:
 vs.AddVariant(choice);vs.SetVariantSelection(choice)
 with vs.GetVariantEditContext():
  prop(v,'choice',T.String,choice)
  ch=root.DefinePrim('/Variant/'+choice.capitalize(),'Xform');prop(ch,'chosen',T.Token,choice)
vs.SetVariantSelection('blue')
assert root.GetRootLayer().Save()
root=Usd.Stage.Open(str(D/'root.usdc'))
attrs={}
for p in root.Traverse():
 for a in p.GetAttributes():
  if not a.HasAuthoredValueOpinion():continue
  value=a.Get()
  if isinstance(value,(Gf.Vec3d,Gf.Vec3f)):value=list(value)
  attrs[str(a.GetPath())]=value
(D/'usd_scalar.json').write_text(json.dumps(attrs,sort_keys=True))
print('defaults',len(attrs),attrs)

"""
def dist(a,b):
 if isinstance(a,list) and isinstance(b,list) and len(a)==len(b):return max((dist(x,y) for x,y in zip(a,b)),default=0.)
 if isinstance(a,dict) and isinstance(b,dict) and a.keys()==b.keys():return max((dist(a[k],b[k]) for k in a),default=0.)
 if isinstance(a,bool) or isinstance(b,bool):return 0. if type(a)==type(b) and a==b else math.inf
 if isinstance(a,int) and isinstance(b,int):return abs(a-b)
 if isinstance(a,(int,float)) and isinstance(b,(int,float)) and math.isfinite(a) and math.isfinite(b):return abs(a-b)
 if type(a)==type(b) and a==b:return 0.
 return math.inf
def main():
 p=argparse.ArgumentParser();p.add_argument('--no-build',action='store_true');args=p.parse_args()
 env=dict(os.environ,PYTHONUTF8='1',PYTHONDONTWRITEBYTECODE='1',CARGO_BUILD_JOBS='2',CARGO_PROFILE_TEST_DEBUG='0',TEMP=str(ROOT/'tests'),TMP=str(ROOT/'tests'))
 env['PATH']=os.pathsep.join([str(Path.home()/'.cargo/bin'),env['PATH'],r'D:\msys64\ucrt64\bin'])
 if (ROOT/'target/cargo-home/registry').exists():env['CARGO_HOME']=str(ROOT/'target/cargo-home')
 if not args.no_build:subprocess.run(['cargo','build','--locked','-j','2','--target-dir',str(TARGET),'-p','aether_io','--example','codex_w2_usd_scalar'],cwd=ROOT,env=env,check=True)
 exe=TARGET/'debug/examples'/('codex_w2_usd_scalar.exe' if os.name=='nt' else 'codex_w2_usd_scalar')
 start=time.monotonic();report={'generated_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'cases':[]}
 def record(id,a,b,tol,cmp='Blender/PXR differential'):
  e=dist(a,b);report['cases'].append(dict(id=id,type=cmp,inputs=dict(seed=None),rust_values=a,blender_values=b,max_abs_error=e if math.isfinite(e) else None,tolerance=tol,status=('EXACT_MATCH' if e==0 else 'NUMERICAL_MATCH') if e<=tol else 'FAILED',limitations='Authored scalar/default vector opinions and list operations, not general USD composition of time, payloads, instances or all arrays.'))
 with tempfile.TemporaryDirectory(prefix='codex_w2_usd_scalar_',dir=ROOT/'tests') as td:
  d=Path(td);p=d/'oracle.py';p.write_text(ORACLE,encoding='utf-8')
  b=subprocess.run([BLENDER,'--background','--factory-startup','--threads','1','--python-exit-code','7','--python',p,'--',d],cwd=ROOT,env=env,capture_output=True,encoding='utf8',errors='replace')
  if b.returncode:raise RuntimeError((b.stdout+b.stderr)[-2500:])
  oracle=json.loads((d/'usd_scalar.json').read_text(encoding='utf-8')); report.update(blender_version='5.2.2 LTS',blender_hash='d13f752e3b9c')
  try:
   actual=json.loads(subprocess.check_output([exe,d/'root.usdc'],cwd=ROOT,env=env,encoding='utf-8'))
   record('defaults.path_set',sorted(actual['defaults']),sorted(oracle),0)
   for k,v in oracle.items():
    record('defaults.'+k,actual['defaults'].get(k,{'missing':True}),v,1e-7 if isinstance(v,(float,list)) else 0)
   record('defaults.no_unresolved',actual['unresolved_assets'],[],0,'native expected resolved inputs')
   record('defaults.no_unsupported_arcs',actual['unsupported_arcs'],[],0,'native supported corpus scope')
   missing=json.loads(subprocess.check_output([exe,d/'root.usdc','baseB.usdc'],cwd=ROOT,env=env,encoding='utf-8'))
   record('negative.missing_asset_reported',int('baseB.usdc' in missing['unresolved_assets']),1,0,'native missing asset guard')
   record('negative.no_fabrication',int(not any(k.startswith('/DefaultCopy.') or k.startswith('/DefaultCopy/') for k in missing['defaults'])),1,0,'native missing asset guard')
  except Exception as e:record('campaign_exception',str(e),'success',0)
 report['duration_s']=time.monotonic()-start;report['passed']=sum(c['status'].endswith('MATCH') for c in report['cases']);report['failed']=len(report['cases'])-report['passed']
 REPORT.write_text(json.dumps(report,indent=2,allow_nan=False),encoding='utf8')
 for c in report['cases']:print(c['id'],c['status'],c['max_abs_error'])
 return int(report['failed']!=0)
if __name__=='__main__':sys.exit(main())
