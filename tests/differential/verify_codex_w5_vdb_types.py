"""Real OpenVDB DoubleGrid/Vec3DGrid and Vec3IGrid, lossless precision plus HalfFloat."""
import os,sys,subprocess,tempfile,json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2];BLENDER=os.getenv("AETHER_BLENDER",r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe");TARGET=ROOT/"target/codex_w2_volumes"
HEADER=r'''
import bpy,sys,openvdb as v,json
from pathlib import Path
assert bpy.app.build_hash==b'd13f752e3b9c'
d=Path(sys.argv[-1]);Q=[(-12,2,3),(-13,2,3),(4097,4097,4097),(0,0,0)]
def measure(path):
    gs,_=v.readAll(str(path));out={}
    def vec(x):return list(x) if hasattr(x,'__iter__') else [x]
    for g in gs:
        a=g.getAccessor();out[g.name]=dict(background=vec(g.background),samples=[[vec(a.getValue(p)),a.isValueOn(p)] for p in Q])
    return out
'''
SOURCE=r'''
gs=[]
for ty,name,bg,pos,off,tile in [(v.DoubleGrid,"double",0.125,2.0**53+4,-1.e-100,3.141592653589793),
    (v.Vec3DGrid,"vec3d",(0.25,0.5,-1.),(2.0**53+4,-3.141592653589793,1.e-100),(1.e-150,-2.e-200,4.123456789012345),(3.141592653589793,2.0**53+4,1.e-100)),
    (v.Vec3IGrid,"vec3i",(1,-2,3),(2147483647,-2147483648,16777217),(-17,42,16777219),(123,-4,999))]:
    g=ty(background=bg);g.name=name;a=g.getAccessor();a.setValueOn(Q[0],pos);a.setValueOff(Q[1],off);g.fill((4096,)*3,(8191,)*3,tile,True);gs.append(g)
for ty,name,bg,pos,off in [(v.DoubleGrid,'double_half',0.33333,4.1273,-0.000000091),
    (v.Vec3DGrid,'vec3d_half',(0.33333,-0.2,0.125),(4.1273,0.33333,-0.000000091),(-0.000000091,0.33333,4.1273))]:
    g=ty(background=bg);g.name=name;g.saveFloatAsHalf=True;g.getAccessor().setValueOn(Q[0],pos);g.getAccessor().setValueOff(Q[1],off);gs.append(g)
v.write(str(d/'reference.vdb'),grids=gs);(d/'reference.json').write_text(json.dumps(measure(d/'reference.vdb')))
'''
REOPEN=r'''
(d/'reopen.json').write_text(json.dumps({n:measure(d/(n+'.vdb')) for n in ['raw','zipmask']}))
'''
def run(d,s,name):
    p=d/(name+'.py');p.write_text(HEADER+s)
    subprocess.run([BLENDER,"--background","--factory-startup","--threads","2","--python-exit-code","1","--python",str(p),"--",str(d)],check=True,timeout=120,cwd=ROOT)
def main():
    if "--no-build" not in sys.argv:subprocess.run(["cargo","build","--offline","--jobs","2","-p","aether_io","--target-dir",str(TARGET),"--example","codex_w5_vdb_types"],cwd=ROOT,check=True)
    with tempfile.TemporaryDirectory(prefix="codex_w5_types_",dir=ROOT/"tests") as tmp:
        d=Path(tmp);run(d,SOURCE,"source");subprocess.run([str(TARGET/"debug/examples/codex_w5_vdb_types.exe"),str(d)],check=True,timeout=120);run(d,REOPEN,"reopen")
        ref,nat,again=[json.loads((d/n).read_text()) for n in ['reference.json','native.json','reopen.json']]
        cases=[]
        for name in ref:
            for k in ['background','samples']:
                cases.append(dict(id='native_read_'+name+'_'+k,status='EXACT_MATCH' if ref[name][k]==nat[name][k] else 'FAILED',expected=ref[name][k],actual=nat[name][k]))
                for mode in ['raw','zipmask']:
                    a,b=ref[name][k],again[mode][name][k];cases.append(dict(id=mode+'_'+name+'_'+k,status='EXACT_MATCH' if a==b else 'FAILED',expected=a,actual=b))
        report=dict(reference="Blender 5.2.2 d13f752e3b9c OpenVDB",cases=cases,passed=sum(c["status"]=="EXACT_MATCH" for c in cases),failed=sum(c["status"]=="FAILED" for c in cases))
        (ROOT/"mapping/codex_w5_volumes_vdb_types_report.json").write_text(json.dumps(report,indent=2));print(json.dumps({k:v for k,v in report.items() if k!="cases"}));print([c for c in cases if c["status"]=="FAILED"])
        return int(report["failed"]!=0)
if __name__=="__main__":sys.exit(main())
