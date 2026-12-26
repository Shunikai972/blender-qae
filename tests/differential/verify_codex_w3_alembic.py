"""Alembic nonuniform clock and inheritance: actual SDK + Blender independent import."""
import os,sys,subprocess,tempfile,json,re,math
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
BLENDER=os.getenv("AETHER_BLENDER",r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
SDK=ROOT/"upstream/blender/lib/windows_x64"
TARGET=ROOT/"target/codex_w2_volumes"
SRC=r'''
import bpy,sys,json
from mathutils import Vector
from pathlib import Path
assert bpy.app.build_hash==b'd13f752e3b9c'
root=Path.cwd()/'upstream/blender/tests/files/alembic';d=Path(sys.argv[-1])
def load(path):
    bpy.ops.wm.read_factory_settings(use_empty=True);bpy.context.scene.render.fps=24
    bpy.ops.wm.alembic_import(filepath=str(path),as_background_job=False)
def measure(name,f):
    bpy.context.scene.frame_set(f);bpy.context.view_layer.update()
    o=bpy.data.objects[name].evaluated_get(bpy.context.evaluated_depsgraph_get());return [list(o.matrix_world@Vector(p)) for p in [(0,0,0),(1,0,0),(0,1,0),(0,0,1)]]
load(root/'T52022-inheritance.abc');inherit=[measure(x,1) for x in ['locator1','locator2','locatorShape2']]
load(root/'cube-rotating1.abc');rotation=[measure('Cube',f) for f in range(1,11)]
timed={}
for n,frames in [('acyclic',[0,3,12,30]),('cyclic',[0,3,12,15])]:
    load(d/(n+'.abc'));name=next(o.name for o in bpy.context.scene.objects if o.type=='MESH');timed[n]=[measure(name,f)[0][0] for f in frames]
(d/'blender.json').write_text(json.dumps(dict(inherit=inherit,rotations=rotation,timed=timed)))
'''
def max_err(a,b):
    if isinstance(a,list):assert len(a)==len(b);return max((max_err(x,y) for x,y in zip(a,b)),default=0.)
    return abs(a-b)
def main():
    if "--no-build" not in sys.argv:
        subprocess.run(["cargo","build","--offline","--jobs","2","-p","aether_io","--target-dir",str(TARGET),"--example","codex_w3_alembic"],cwd=ROOT,check=True)
    with tempfile.TemporaryDirectory(prefix="codex_w3_abc_",dir=ROOT/"tests") as tmp:
        d=Path(tmp);subprocess.run([str(TARGET/"debug/examples/codex_w3_alembic.exe"),str(d)],check=True,timeout=60)
        p=d/"probe.py";p.write_text(SRC)
        subprocess.run([BLENDER,"--background","--factory-startup","--threads","2","--python-exit-code","1","--python",str(p),"--",tmp],cwd=ROOT,check=True,timeout=120)
        nat,ref=[json.loads((d/n).read_text()) for n in ["native.json","blender.json"]]
        cases=[]
        for k,tol in [("inherit",2e-7),("rotations",1e-5)]:
            e=max_err(nat[k],ref[k]);cases.append(dict(id=k,status="EXACT_MATCH" if e==0 else "NUMERICAL_MATCH" if e<=tol else "FAILED",max_abs_error=e,tol=tol))
        env={**os.environ,"PATH":str(SDK/"imath/bin")+os.pathsep+os.environ.get("PATH","")}
        for name,expected in [("acyclic",[0.,0.125,0.5,1.25]),("cyclic",[0.,0.125,0.5,0.625])]:
            text=subprocess.check_output([str(SDK/"alembic/bin/abcls.exe"),"-t",str(d/(name+".abc"))],cwd=ROOT,env=env,text=True,timeout=30)
            ok=(name.lower() in text.lower()) and "Max Num Samples: 4" in text
            err=max_err(nat["times"][name],expected);cases.append(dict(id=name+"_SDK_times",status="EXACT_MATCH" if ok and err==0 else "FAILED",sdk=text,max_abs_error=err))
            e=max_err(ref["timed"][name],[0.,1.,2.,3.]);cases.append(dict(id=name+"_Blender_samples",status="NUMERICAL_MATCH" if e<=1e-6 else "FAILED",max_abs_error=e,blender=ref["timed"][name]))
        report=dict(reference="Blender 5.2.2 d13f752e3b9c + bundled Alembic SDK",cases=cases,passed=sum(c["status"]!="FAILED" for c in cases),failed=sum(c["status"]=="FAILED" for c in cases))
        (ROOT/"mapping/codex_w3_volumes_alembic_report.json").write_text(json.dumps(report,indent=2));print(json.dumps(report,indent=2))
        return int(report["failed"]!=0)
if __name__=="__main__":sys.exit(main())
