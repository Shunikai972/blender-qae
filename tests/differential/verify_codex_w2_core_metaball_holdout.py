"""Independent holdouts for mixed-shape cross-object metaball families.
Uses same thresholds as main quality suite."""
import argparse,json,math,pathlib,subprocess,sys
ROOT=pathlib.Path(__file__).resolve().parents[2]
BLENDER=pathlib.Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
EXE=ROOT/"target/codex_w2_core/debug/examples/codex_w2_metaball.exe"

def reference():
    import bpy,bmesh
    from mathutils import Matrix,Euler
    assert bpy.app.version==(5,2,2) and bpy.app.build_hash.decode().startswith("d13f752e3b9c")
    cases=[]
    for mode in ["multibody","mixed_shapes"]:
        bpy.ops.wm.read_factory_settings(use_empty=True)
        s=bpy.context.scene
        records=[]
        def create(name,location,rotation,scale):
            data=bpy.data.metaballs.new(name);obj=bpy.data.objects.new(name,data);s.collection.objects.link(obj)
            obj.location=location;obj.rotation_euler=rotation;obj.scale=scale
            data.threshold=.65;data.resolution=.085
            return obj
        def add(ob,typ,co,r,ex,rot,negative=False,stiffness=2.):
            e=ob.data.elements.new(type=typ);e.co=co;e.radius=r;e.stiffness=stiffness;e.use_negative=negative
            e.rotation=Euler(rot).to_quaternion();e.size_x,e.size_y,e.size_z=ex
            records.append((ob,e))
        base=create("Field",(.15,-.25,.25),(.1,.2,-.25),(1.2,.9,1.1))
        if mode=="multibody":
            b=create("Field.001",(.9,-.15,.3),(-.1,.3,.2),(.85,1.1,.9))
            add(base,"BALL",(0,0,0),1.2,(1,1,1),(0,0,0))
            add(b,"ELLIPSOID",(0,.1,0),1.1,(1.2,.6,1.),(.2,-.3,.1))
            add(base,"BALL",(.35,.03,.35),.6,(1,1,1),(0,0,0),True,1.)
        else:
            add(base,"CAPSULE",(-.45,0,0),.75,(.4,1,1),(.1,.3,.2))
            add(base,"PLANE",(.4,.1,.1),.7,(.35,.2,.1),(-.2,.1,.3),False,1.8)
            add(base,"BALL",(.1,.0,.35),.55,(1,1,1),(0,0,0),True,1.)
        bpy.context.view_layer.update()
        inv=base.matrix_world.inverted()
        types={"BALL":"Ball","CAPSULE":"Tube","PLANE":"Plane","CUBE":"Cube","ELLIPSOID":"Ellipsoid"}
        els=[]
        for ob,e in records:
            transform=inv @ ob.matrix_world @ Matrix.Translation(e.co) @ e.rotation.to_matrix().to_4x4()
            els.append(dict(shape=types[e.type],transform={"m":[list(row) for row in transform]},radius=e.radius,stiffness=e.stiffness,negative=e.use_negative,expansion=[e.size_x,e.size_y,e.size_z]))
        ev=base.evaluated_get(bpy.context.evaluated_depsgraph_get());me=ev.to_mesh();verts=[list(v.co) for v in me.vertices]
        assert verts
        bm=bmesh.new();bm.from_mesh(me);volume=abs(bm.calc_volume());bm.free()
        bounds=[[f(v[a] for v in verts) for a in range(3)] for f in (min,max)]
        cases.append(dict(id=mode,elements=els,threshold=base.data.threshold,resolution=base.data.resolution*.5,vertices=verts,reference=dict(bounds=bounds,volume=volume)))
        ev.to_mesh_clear()
    print("CODEX_META_HOLDOUT="+json.dumps(cases,allow_nan=False))

def main():
    parser=argparse.ArgumentParser();parser.add_argument("--reference-only",action="store_true");args=parser.parse_args()
    p=subprocess.run([str(BLENDER),"--background","--factory-startup","--python-exit-code","1","--python",__file__,"--","--reference"],cwd=ROOT,capture_output=True,text=True,encoding="utf-8",check=True)
    ref=json.loads(next(l.split("=",1)[1] for l in p.stdout.splitlines() if l.startswith("CODEX_META_HOLDOUT=")))
    if args.reference_only:print("Blender holdouts",len(ref));return
    checks=[]
    for c in ref:
        k=c["id"];r=c.pop("reference")
        p=subprocess.run([str(EXE)],cwd=ROOT,input=json.dumps([c]),capture_output=True,encoding="utf-8")
        if p.returncode:
            checks.append(dict(id=k,status="FAILED",expected=r,rc=p.returncode,diagnostic=p.stderr));continue
        a=json.loads(p.stdout)[k]
        bound=max(abs(x-y) for b,d in zip(a["bounds"],r["bounds"]) for x,y in zip(b,d))
        vol=abs(a["volume"]-r["volume"])/r["volume"]
        ok=bound<=.03 and vol<=.04 and a["blender_density_residual"]<=.02 and a["native_density_residual"]<=.006 and a["watertight"]
        checks.append(dict(id=k,status="QUALITY_COMPARISON" if ok else "FAILED",expected=r,actual=a,max_bound_error=bound,relative_volume_error=vol))
        print(k,bound,vol,a["blender_density_residual"],a["native_density_residual"],a["watertight"],"PASS" if ok else "FAIL")
    import hashlib
    report=dict(reference="Blender 5.2.2 d13f752e3b9c",binary_sha256=hashlib.sha256(EXE.read_bytes()).hexdigest(),acceptance=dict(bound_abs=.03,volume_rel=.04,reference_field_resid=.02,native_field_resid=.006,watertight=True),checks=checks,passed=sum(c["status"]!="FAILED" for c in checks),failed=sum(c["status"]=="FAILED" for c in checks))
    (ROOT/"mapping/codex_w2_core_metaball_holdout_report.json").write_text(json.dumps(report,indent=2),encoding="utf-8")
    raise SystemExit(bool(report["failed"]))
if __name__=="__main__":
    if "--reference" in sys.argv:reference()
    else:main()
