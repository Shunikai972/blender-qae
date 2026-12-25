"""Real reference surfaces; compare implicit-field residual and geometry quality.
Native tetrahedral topology is intentionally NOT Blender polygonizer topology."""
import argparse,json,math,pathlib,subprocess,sys
ROOT=pathlib.Path(__file__).resolve().parents[2]
BLENDER=pathlib.Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
EXE=ROOT/"target/codex_w2_core/debug/examples/codex_w2_metaball.exe"

def reference():
    import bpy,bmesh
    from mathutils import Matrix,Euler
    assert bpy.app.version==(5,2,2) and bpy.app.build_hash.decode().startswith("d13f752e3b9c")
    cases=[];measure={}
    for shape in ["BALL","CAPSULE","PLANE","CUBE","ELLIPSOID","FAMILY"]:
        # Blender RNA 'CAPSULE' may be called 'TUBE', query the pinned runtime.
        bpy.ops.wm.read_factory_settings(use_empty=True)
        s=bpy.context.scene
        mb=bpy.data.metaballs.new("Field");ob=bpy.data.objects.new("Field",mb);s.collection.objects.link(ob)
        mb.resolution=.075;mb.threshold=.6
        es=[]
        def element(kind,co,radius,ext,rot,negative=False,stiffness=2.):
            e=mb.elements.new(type=kind)
            e.co=co;e.radius=radius;e.stiffness=stiffness;e.use_negative=negative
            e.rotation=Euler(rot).to_quaternion()
            e.size_x,e.size_y,e.size_z=ext
            matrix=Matrix.Translation(e.co) @ e.rotation.to_matrix().to_4x4()
            iso={"BALL":"Ball","CAPSULE":"Tube","TUBE":"Tube","PLANE":"Plane","CUBE":"Cube","ELLIPSOID":"Ellipsoid"}
            es.append(dict(shape=iso[kind],transform={"m":[list(row) for row in matrix]},radius=e.radius,stiffness=e.stiffness,negative=e.use_negative,expansion=[e.size_x,e.size_y,e.size_z]))
        if shape=="FAMILY":
            element("BALL",(-.5,0,0),1.2,(1,1,1),(0,0,0))
            element("BALL",(.5,.2,0),1.2,(1,1,1),(0,0,0))
            element("BALL",(.05,0,.4),.65,(1,1,1),(0,0,0),True,1.3)
        else:
            element(shape,(.13,-.25,.1),.85,(.6,.8,1.3),(.25,-.2,.35))
        bpy.context.view_layer.update()
        ev=ob.evaluated_get(bpy.context.evaluated_depsgraph_get());me=ev.to_mesh()
        verts=[list(v.co) for v in me.vertices]
        assert verts
        bm=bmesh.new();bm.from_mesh(me);volume=abs(bm.calc_volume());bm.free()
        bounds=[[f(v[a] for v in verts) for a in range(3)] for f in (min,max)]
        measure[shape]=dict(bounds=bounds,volume=volume,vertices=len(verts),faces=len(me.polygons))
        ev.to_mesh_clear()
        cases.append(dict(id=shape,elements=es,threshold=mb.threshold,resolution=mb.resolution*.5,vertices=verts))
    print("CODEX_META_JSON="+json.dumps(dict(cases=cases,measure=measure),allow_nan=False))

def main():
    parser=argparse.ArgumentParser();parser.add_argument("--reference-only",action="store_true");args=parser.parse_args()
    p=subprocess.run([str(BLENDER),"--background","--factory-startup","--python-exit-code","1","--python",__file__,"--","--reference"],cwd=ROOT,capture_output=True,text=True,encoding="utf-8",check=True)
    ref=json.loads(next(l.split("=",1)[1] for l in p.stdout.splitlines() if l.startswith("CODEX_META_JSON=")))
    if args.reference_only:print("Blender metaball cases",len(ref["cases"]));return
    checks=[]
    for c in ref["cases"]:
        k=c["id"];r=ref["measure"][k]
        native=subprocess.run([str(EXE)],cwd=ROOT,input=json.dumps([c]),capture_output=True,encoding="utf-8")
        if native.returncode:
            checks.append(dict(id=k,status="FAILED",expected=r,rc=native.returncode,diagnostic=native.stderr));print(k,"FAILED",native.stderr);continue
        a=json.loads(native.stdout)[k]
        bound=max(abs(x-y) for b,c in zip(a["bounds"],r["bounds"]) for x,y in zip(b,c))
        vol=abs(a["volume"]-r["volume"])/r["volume"]
        ok=bound<=.03 and vol<=.04 and a["blender_density_residual"]<=.02 and a["native_density_residual"]<=.006 and a["watertight"]
        checks.append(dict(id=k,status="QUALITY_COMPARISON" if ok else "FAILED",expected=r,actual=a,max_bound_error=bound,relative_volume_error=vol))
        print(k,bound,vol,a["blender_density_residual"],a["native_density_residual"],a["watertight"],"PASS" if ok else "FAIL")
    import hashlib
    report=dict(binary_sha256=hashlib.sha256(EXE.read_bytes()).hexdigest(),reference="Blender 5.2.2 d13f752e3b9c",acceptance=dict(bound_abs=.03,volume_rel=.04,reference_field_resid=.02,native_field_resid=.006,watertight=True),checks=checks,passed=sum(c["status"]!="FAILED" for c in checks),failed=sum(c["status"]=="FAILED" for c in checks))
    (ROOT/"mapping/codex_w2_core_metaball_report.json").write_text(json.dumps(report,indent=2),encoding="utf-8")
    raise SystemExit(bool(report["failed"]))
if __name__=="__main__":
    if "--reference" in sys.argv:reference()
    else:main()
