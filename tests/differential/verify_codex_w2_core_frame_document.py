"""Document-level hierarchy fixture, ordinary Blender TRS comparisons separate
from exact-preservation AETHER shear extension (Blender itself loses shear)."""
import argparse,json,pathlib,subprocess,sys
ROOT=pathlib.Path(__file__).resolve().parents[2]
BLENDER=pathlib.Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
EXE=ROOT/"target/codex_w2_core/debug/examples/codex_w2_frame_document.exe"
def reference():
    import bpy
    from mathutils import Matrix
    assert bpy.app.version==(5,2,2) and bpy.app.build_hash.decode().startswith("d13f752e3b9c")
    cases=[]
    for mode in ["REPARENT","APPLY"]:
        for shear in (False,True):
            bpy.ops.wm.read_factory_settings(use_empty=True);s=bpy.context.scene
            m=bpy.data.meshes.new("Mesh");m.from_pydata([(0,0,0),(1,0,0),(0,1,0)],[],[(0,1,2)])
            p=bpy.data.objects.new("Parent",m);q=bpy.data.objects.new("NewParent",None);c=bpy.data.objects.new("Child",None)
            for o in (p,q,c):s.collection.objects.link(o)
            p.location=(2,0,1);p.rotation_euler=(.3,.2,-.4);p.scale=(1.5,.7,1.3) if shear else (1.2,1.2,1.2)
            q.location=(-2,.3,.5);q.rotation_euler=(.2,-.3,.1);q.scale=(.8,1.3,1.1)
            c.location=(.2,.3,.4);c.rotation_euler=(.4,.15,.65);c.parent=p;c.matrix_parent_inverse=Matrix.Translation((.1,-.2,.3))
            bpy.context.view_layer.update()
            def rows(m):return [list(row) for row in m]
            def trs(o):return dict(location=list(o.location),rotation_euler=list(o.rotation_euler),scale=list(o.scale))
            job=dict(id=mode.lower()+("_shear" if shear else "_trs"),mode=mode,parent=trs(p),new_parent=trs(q),child=trs(c),parent_inverse={"m":rows(c.matrix_parent_inverse)})
            before=rows(c.matrix_world)
            if mode=="REPARENT":
                c.select_set(True);q.select_set(True);bpy.context.view_layer.objects.active=q
                assert bpy.ops.object.parent_set(type="OBJECT",keep_transform=True)=={"FINISHED"}
            else:
                p.select_set(True);bpy.context.view_layer.objects.active=p
                assert bpy.ops.object.transform_apply(location=True,rotation=True,scale=True)=={"FINISHED"}
            bpy.context.view_layer.update()
            cases.append(dict(job=job,reference=dict(before=before,after=rows(c.matrix_world),shear=shear)))
    print("CODEX_W2_FRAME_DOCUMENT="+json.dumps(cases,allow_nan=False))
def delta(a,b):return max(abs(x-y) for ra,rb in zip(a,b) for x,y in zip(ra,rb))
def main():
    parser=argparse.ArgumentParser();parser.add_argument("--reference-only",action="store_true");args=parser.parse_args()
    p=subprocess.run([str(BLENDER),"--background","--factory-startup","--python-exit-code","1","--python",__file__,"--","--reference"],cwd=ROOT,capture_output=True,text=True,encoding="utf-8",check=True)
    ref=json.loads(next(l.split("=",1)[1] for l in p.stdout.splitlines() if l.startswith("CODEX_W2_FRAME_DOCUMENT=")))
    for c in ref:print("Blender",c["job"]["id"],"world_delta",delta(c["reference"]["before"],c["reference"]["after"]))
    if args.reference_only:return
    got=json.loads(subprocess.run([str(EXE)],cwd=ROOT,input=json.dumps([c["job"] for c in ref]),capture_output=True,encoding="utf-8",check=True).stdout)
    cases=[]
    for c,n in zip(ref,got):
        r=c["reference"];assert c["job"]["id"]==n["id"]
        before_err=delta(r["before"],n["before"]);after_err=delta(r["after"],n["after"])
        world_delta=delta(n["before"],n["after"]);reload=delta(n["after"],n["restored"])
        if r["shear"]:
            ok=before_err<=3e-6 and world_delta<=1e-8 and reload<=1e-10
            status="QUALITY_COMPARISON" if ok else "FAILED"
            scope="Explicit AETHER exact shear preservation; not Blender operator parity."
        else:
            ok=before_err<=3e-6 and after_err<=3e-6 and world_delta<=1e-8 and reload<=1e-10
            status="NUMERICAL_MATCH" if ok else "FAILED"
            scope="Shear-free Blender keep-world matrix comparison."
        cases.append(dict(id=n["id"],status=status,scope=scope,before_error=before_err,after_error=after_err,native_world_delta=world_delta,blender_world_delta=delta(r["before"],r["after"]),reload_error=reload,reference=r,native=n))
        print(n["id"],status,before_err,after_err,world_delta,reload)
    result=dict(reference="Blender 5.2.2 d13f752e3b9c",cases=cases,passed=sum(c["status"]!="FAILED" for c in cases),failed=sum(c["status"]=="FAILED" for c in cases))
    (ROOT/"mapping/codex_w2_frame_document_report.json").write_text(json.dumps(result,indent=2),encoding="utf-8")
    raise SystemExit(bool(result["failed"]))
if __name__=="__main__":
    if "--reference" in sys.argv:reference()
    else:main()
