"""W2 HalfFloat writer and frustum map: native AETHER <-> independent Blender OpenVDB."""
import os,sys,subprocess,tempfile,json,time,math,hashlib
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
BLENDER=os.getenv("AETHER_BLENDER",r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
TARGET=ROOT/"target/codex_w2_volumes"
EXE=TARGET/"debug/examples/codex_w2_volumes.exe"
HEADER=r'''
import bpy, openvdb as v, json,sys,struct
from pathlib import Path
assert bpy.app.build_hash==b'd13f752e3b9c',bpy.app.build_hash
d=Path(sys.argv[-1])
POS=[(-1000000,12,-32)]+[(i,0,0) for i in range(8)]+[(17,)*3,(257,)*3,(4097,)*3]
Q=[(-4.,-6.,-2.),(12.,10.,20.),(0.,0.,4.),(-4.,-6.,20.),(2.5,-1.25,8.75),(5.3,1.7,-1.)]
vals=[1.00048828125,1.00146484375,2.**-25,3*2.**-25,-0.,65504.,-1.11,4.1273]
matrix=((1.,0.25,0.,0.),(-0.5,2.,0.,0.),(0.,0.,1.5,0.),(2.,-3.,4.,1.))
def measure(g):
    a=g.getAccessor()
    value=lambda x:list(x) if hasattr(x,'__iter__') else [x]
    world=[list(g.transform.indexToWorld(p)) for p in Q]
    return dict(samples=[[value(a.getValue(p)),a.isValueOn(p)] for p in POS],background=value(g.background),world=world,inverse=[list(g.transform.worldToIndex(p)) for p in world])
def read(path):
    try: gs,_=v.readAll(str(path))
    except Exception as exc: raise RuntimeError(f'{path.name}: {type(exc).__name__}: {str(exc)[:160]}') from None
    return {g.name:measure(g) for g in gs}
'''
SOURCE=r'''
g=v.FloatGrid(background=0.33333); g.name='scalar'
h=v.Vec3SGrid(background=(0.5,0.66666,-0.33333)); h.name='vector'
for x in [g,h]:
    x.transform=v.createLinearTransform(matrix)
    x.saveFloatAsHalf=True
for i,val in enumerate(vals):
    for x,value in [(g,val),(h,(val,val*0.25,-val))]:
        a=x.getAccessor()
        if i%2:a.setValueOff((i,0,0),value)
        else:a.setValueOn((i,0,0),value)
for a,side,on in [(16,8,True),(256,128,False),(4096,4096,True)]:
    for x,value in [(g,4.1273),(h,(4.1273,0.125,-1.11))]:
        x.fill((a,)*3,(a+side-1,)*3,value,on)
g.getAccessor().setValueOn((-1000000,12,-32),1.75)
h.getAccessor().setValueOn((-1000000,12,-32),(1.75,-0.5,2.25))
v.write(str(d/'half_ref.vdb'),grids=[g,h])
f=v.FloatGrid(background=0.125);f.name='frustum'
f.transform=v.createFrustumTransform((-4,-6,-2),(12,10,20),0.35,3.0,1.7)
f.getAccessor().setValueOn((0,0,0),4.1273);f.getAccessor().setValueOff((1,0,0),-0.25)
v.write(str(d/'frustum_ref.vdb'),grids=[f])
base=v.FloatGrid(background=0.25);base.name='base';base.getAccessor().setValueOn((1,0,0),4.5);base['tag']='base data'
link=base.copy();link.name='link';link.transform=v.createLinearTransform(0.5);link.transform.postTranslate((2.,3.,4.));link['tag']='instance data'
assert base.sharesWith(link)
v.write(str(d/'instance_ref.vdb'),grids=[base,link])
gs,_=v.readAll(str(d/'half_ref.vdb'))
stream={g.name:dict(active_count=g.activeVoxelCount(),active_leaf=g.activeLeafVoxelCount(),bounds=[list(x) for x in g.evalActiveVoxelBoundingBox()]) for g in gs}
(d/'ref.json').write_text(json.dumps({'half':read(d/'half_ref.vdb'),'frustum':read(d/'frustum_ref.vdb')['frustum'],'instances':read(d/'instance_ref.vdb'),'stream':stream}))
'''
REOPEN=r'''
out={key:read(d/(key+'.vdb')) for key in ['raw','zip','mask','zipmask']}
out['frustum']=read(d/'frustum_roundtrip.vdb')['frustum']
out['native_frustum']=read(d/'native_frustum.vdb')['native_frustum']
out['instances']=read(d/'instance_roundtrip.vdb')
out['shared']=read(d/'instance_shared.vdb')
gs,_=v.readAll(str(d/'instance_shared.vdb'));assert len(gs)==2 and gs[0].sharesWith(gs[1]);out['shared_tags']={g.name:g['tag'] for g in gs}
(d/'reopen.json').write_text(json.dumps(out))
'''
def blender(path,src):
    p=path/'blender_w2.py';p.write_text(HEADER+src,encoding="utf-8")
    subprocess.run([BLENDER,"--background","--factory-startup","--threads","2","--python-exit-code","1","--python",str(p),"--",str(path)],check=True,timeout=240)
def compare(a,b,tol=1e-10):
    if isinstance(a,bool) or isinstance(b,bool): assert type(a)==type(b) and a==b;return 0.
    if isinstance(a,str):assert a==b,(a,b);return 0.
    if isinstance(a,(int,float)): e=abs(a-b);assert e<=tol,(a,b,e);return e
    if isinstance(a,list):assert len(a)==len(b);return max((compare(x,y,tol) for x,y in zip(a,b)),default=0.)
    assert a.keys()==b.keys();return max((compare(a[k],b[k],tol) for k in a),default=0.)
def main():
    if "--no-build" not in sys.argv:
        subprocess.run(["cargo","build","--offline","--jobs","2","-p","aether_io","--target-dir",str(TARGET),"--example","codex_w2_volumes"],cwd=ROOT,check=True)
    with tempfile.TemporaryDirectory(prefix="codex_w2_vdb_",dir=ROOT/"tests") as tmp:
        d=Path(tmp);blender(d,SOURCE)
        subprocess.run([str(EXE),str(d)],check=True,timeout=120)
        blender(d,REOPEN)
        read=lambda p:json.loads((d/p).read_text())
        ref,nat,again=[read(x) for x in ["ref.json","native.json","reopen.json"]]
        cases=[]
        def case(name,a,b,tol=1e-10):
            try:
                error=compare(a,b,tol);cases.append(dict(id=name,status="EXACT_MATCH" if error==0 else "NUMERICAL_MATCH",max_abs_error=error))
            except Exception as exc:cases.append(dict(id=name,status="FAILED",reason=str(exc)))
        for mode in ["raw","zip","mask","zipmask"]:
            for name in ["scalar","vector"]:
                for k in ["samples","background","world","inverse"]:
                    case(f"{mode}_{name}_{k}_official",ref["half"][name][k],again[mode][name][k])
                    case(f"{mode}_{name}_{k}_native",nat[mode][name][k],again[mode][name][k])
        for k in ["samples","background","world","inverse"]:
            case("frustum_import_"+k,ref["frustum"][k],nat["frustum"][k])
            case("frustum_export_"+k,ref["frustum"][k],again["frustum"][k])
            case("frustum_native_"+k,nat["native_frustum"][k],again["native_frustum"][k])
        for name in ['base','link']:
            for k in ['samples','background','world','inverse']:
                case('instance_import_'+name+'_'+k,ref['instances'][name][k],nat['instances'][name][k])
                case('instance_expanded_'+name+'_'+k,ref['instances'][name][k],again['instances'][name][k])
                case('instance_shared_'+name+'_'+k,ref['instances'][name][k],again['shared'][name][k])
        case('shared_metadata',{'base':'base data','link':'instance data'},again['shared_tags'])
        for name in ['scalar','vector']:
            for k in ['active_count','active_leaf','bounds']:
                case('stream_'+name+'_'+k,ref['stream'][name][k],nat['stream'][name][k])
        report=dict(reference="Blender 5.2.2 d13f752e3b9c",stream_stats=nat['stream'],cases=cases,passed=sum(c["status"]!="FAILED" for c in cases),failed=sum(c["status"]=="FAILED" for c in cases),fixture_sha256=hashlib.sha256((d/"half_ref.vdb").read_bytes()).hexdigest())
        (ROOT/"mapping/codex_w2_volumes_vdb_report.json").write_text(json.dumps(report,indent=2))
        print(json.dumps({k:v for k,v in report.items() if k!="cases"}));print([c for c in cases if c["status"]=="FAILED"])
        return int(report["failed"]!=0)
if __name__=="__main__":sys.exit(main())
