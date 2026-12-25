"""Blender BKE lattice modifier differential: all interpolation bases,
mixed bases, control groups, object groups, degenerate axis, exterior samples."""
import argparse,json,math,pathlib,subprocess,sys
ROOT=pathlib.Path(__file__).resolve().parents[2]
BLENDER=pathlib.Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
EXE=ROOT/"target/codex_w2_core/debug/examples/codex_w2_lattice.exe"

def reference():
    import bpy
    assert bpy.app.version==(5,2,2) and bpy.app.build_hash.decode().startswith("d13f752e3b9c")
    inputs=[];out={}
    enums={"KEY_LINEAR":"Linear","KEY_CARDINAL":"Cardinal","KEY_BSPLINE":"BSpline","KEY_CATMULL_ROM":"CatmullRom"}
    configs=[]
    for basis in enums:configs.append((basis,(3,2,4),(basis,)*3,False,False,False))
    configs.extend([
      ("mixed",(3,4,2),("KEY_LINEAR","KEY_CARDINAL","KEY_BSPLINE"),True,False,False),
      ("inverse",(3,2,4),("KEY_CATMULL_ROM","KEY_LINEAR","KEY_CARDINAL"),True,True,False),
      ("control_weights",(3,2,4),("KEY_BSPLINE",)*3,True,False,True),
      ("singleton_axis",(1,3,2),("KEY_CARDINAL","KEY_BSPLINE","KEY_LINEAR"),True,False,False),
    ])
    points=[(-1.3,-1.2,-1.1),(-.5,-.5,-.5),(0,0,0),(.2,-.4,.15),(.5,.5,.5),
        (2.1,1.3,-.25),(-.1,.2,.3),(.11,.12,.13),(.9,-.8,.65)]
    weights=[0,.25,.5,.75,1,.25,.4,.7,1]
    for name,dims,basis,weighted,invert,control in configs:
        bpy.ops.wm.read_factory_settings(use_empty=True)
        s=bpy.context.scene
        latt=bpy.data.lattices.new("Data");lo=bpy.data.objects.new("Lattice",latt);s.collection.objects.link(lo)
        latt.points_u,latt.points_v,latt.points_w=dims
        latt.interpolation_type_u,latt.interpolation_type_v,latt.interpolation_type_w=basis
        lo.location=(.13,-.1,.2);lo.rotation_euler=(.3,-.2,.4);lo.scale=(1.2,.7,1.8)
        rest=[list(p.co) for p in latt.points]
        origin=rest[0]
        stride=[1,dims[0],dims[0]*dims[1]]
        step=[rest[stride[a]][a]-origin[a] if dims[a]>1 else 0 for a in range(3)]
        for i,p in enumerate(latt.points):
            c=p.co
            p.co_deform=[c[0]+.13*math.sin(i*.7),c[1]+.09*math.cos(i*.5),c[2]+.21*math.sin(i*.3)]
        displacement=[[float(a)-b for a,b in zip(p.co_deform,co)] for p,co in zip(latt.points,rest)]
        cw=None
        if control:
            cg=lo.vertex_groups.new(name="Controls");cw=[(i%5)/4 for i in range(len(rest))]
            for i,w in enumerate(cw):cg.add([i],w,"REPLACE")
            latt.vertex_group=cg.name
        mesh=bpy.data.meshes.new("Points");mesh.from_pydata(points,[],[])
        ob=bpy.data.objects.new("Mesh",mesh);s.collection.objects.link(ob)
        ob.location=(-.2,.1,.05);ob.rotation_euler=(-.2,.1,.4);ob.scale=(.8,1.1,1.3)
        m=ob.modifiers.new("Lattice","LATTICE");m.object=lo;m.strength=.65
        if weighted:
            g=ob.vertex_groups.new(name="Weights")
            for i,w in enumerate(weights):g.add([i],w,"REPLACE")
            m.vertex_group=g.name;m.invert_vertex_group=invert
        bpy.context.view_layer.update()
        dg=bpy.context.evaluated_depsgraph_get();ev=ob.evaluated_get(dg)
        me=ev.to_mesh()
        out[name]=[list(v.co) for v in me.vertices]
        ev.to_mesh_clear()
        inputs.append(dict(id=name,lattice=dict(dims=dims,origin=origin,step=step,basis=[enums[b] for b in basis],displacements=displacement,control_weights=cw),
            coords=[list(v.co) for v in mesh.vertices],object_world={"m":[list(row) for row in ob.matrix_world]},lattice_world={"m":[list(row) for row in lo.matrix_world]},
            strength=m.strength,weights=([g.weight(i) for i in range(len(points))] if weighted else None),invert=invert))
    print("CODEX_LATTICE_JSON="+json.dumps(dict(cases=inputs,expected=out),allow_nan=False))

def main():
    parser=argparse.ArgumentParser();parser.add_argument("--reference-only",action="store_true");args=parser.parse_args()
    p=subprocess.run([str(BLENDER),"--background","--factory-startup","--python-exit-code","1","--python",__file__,"--","--reference"],cwd=ROOT,capture_output=True,text=True,encoding="utf-8",check=True)
    ref=json.loads(next(l.split("=",1)[1] for l in p.stdout.splitlines() if l.startswith("CODEX_LATTICE_JSON=")))
    if args.reference_only:print("Blender cases",len(ref["cases"]));return
    p=subprocess.run([str(EXE)],cwd=ROOT,input=json.dumps(ref["cases"]),capture_output=True,encoding="utf-8",check=True)
    actual=json.loads(p.stdout);checks=[]
    for k,expected in ref["expected"].items():
        got=actual[k]
        error=max(abs(x-y) for a,b in zip(expected,got) for x,y in zip(a,b))
        ok=len(expected)==len(got) and error<=3e-6
        checks.append(dict(id=k,status="NUMERICAL_MATCH" if ok else "FAILED",expected=expected,actual=got,max_abs=error))
        print(k, error, "PASS" if ok else "FAIL")
    report=dict(reference="Blender 5.2.2 d13f752e3b9c",atol=3e-6,inputs=ref["cases"],checks=checks,passed=sum(c["status"]!="FAILED" for c in checks),failed=sum(c["status"]=="FAILED" for c in checks))
    (ROOT/"mapping/codex_w2_core_lattice_report.json").write_text(json.dumps(report,indent=2),encoding="utf-8")
    raise SystemExit(bool(report["failed"]))
if __name__=="__main__":
    if "--reference" in sys.argv:reference()
    else:main()
