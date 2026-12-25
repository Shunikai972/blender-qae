"""Real Blender cross-object Lattice/Array modifier stack over changing owner
transform, nonuniform transformed target parent, groups, and control mutation."""
import argparse,math,json,pathlib,subprocess,sys
ROOT=pathlib.Path(__file__).resolve().parents[2]
BLENDER=pathlib.Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
EXE=ROOT/"target/codex_w2_core/debug/examples/codex_w2_cross_lattice.exe"
def reference():
    import bpy
    assert bpy.app.version==(5,2,2) and bpy.app.build_hash.decode().startswith("d13f752e3b9c")
    cases=[];out={}
    for mode in ["before","after","missing","missing_invert","real_invert"]:
        bpy.ops.wm.read_factory_settings(use_empty=True);s=bpy.context.scene
        latt=bpy.data.lattices.new("Data");lo=bpy.data.objects.new("Lattice",latt);s.collection.objects.link(lo)
        latt.points_u=3;latt.points_v=2;latt.points_w=4
        latt.interpolation_type_u='KEY_CARDINAL';latt.interpolation_type_v='KEY_LINEAR';latt.interpolation_type_w='KEY_BSPLINE'
        lo.location=(.1,-.2,.3);lo.rotation_euler=(.3,-.2,.4);lo.scale=(1.2,.7,1.8)
        rest=[list(p.co) for p in latt.points]
        for i,p in enumerate(latt.points):
            a=p.co;p.co_deform=[a[0]+.13*math.sin(i*.7),a[1]+.09*math.cos(i*.5),a[2]+.21*math.sin(i*.3)]
        def lattice():
            return dict(dims=[3,2,4],origin=rest[0],step=[rest[1][0]-rest[0][0],rest[3][1]-rest[0][1],rest[6][2]-rest[0][2]],
                basis=["Cardinal","Linear","BSpline"],displacements=[[float(a)-b for a,b in zip(p.co_deform,co)] for p,co in zip(latt.points,rest)],control_weights=None)
        initial=lattice()
        pts=[(-1.3,-.8,-.4),(.1,.2,.3),(.8,-.2,.5),(.2,-.4,.15),(.5,.5,.5),(.8,.3,-.2)]
        mesh=bpy.data.meshes.new("Data");mesh.from_pydata(pts,[],[(0,1,2)])
        parent=bpy.data.objects.new("Parent",None);s.collection.objects.link(parent);parent.location=(.1,.2,-.1);parent.rotation_euler=(.2,-.1,.3);parent.scale=(1.2,.8,.9)
        ob=bpy.data.objects.new("Target",mesh);s.collection.objects.link(ob);ob.parent=parent;ob.location=(-.2,.1,.05);ob.rotation_euler=(-.2,.1,.4);ob.scale=(.8,1.1,1.3)
        independent=bpy.data.objects.new("SharedOther",mesh);s.collection.objects.link(independent)
        def arr():
            m=ob.modifiers.new("Array","ARRAY");m.count=2;m.use_relative_offset=False;m.use_constant_offset=True;m.constant_offset_displace=(1.1,-.2,.3)
        def modlat():
            m=ob.modifiers.new("Lattice","LATTICE");m.object=lo;m.strength=.65
            if mode!="after":
                g=ob.vertex_groups.new(name="Weights")
                for i,w in enumerate([0,.25,.5,.75,1,.4]):g.add([i],w,"REPLACE")
                m.vertex_group="Missing" if mode.startswith("missing") else g.name
                m.invert_vertex_group=mode.endswith("invert")
            return m
        if mode!="after":m=modlat();arr()
        else:arr();m=modlat()
        def trs(o):return dict(location=list(o.location),rotation_euler=list(o.rotation_euler),scale=list(o.scale))
        start=trs(lo);lo.keyframe_insert(data_path="location",frame=1);lo.location=(.8,.1,-.2);end=trs(lo);lo.keyframe_insert(data_path="location",frame=11)
        ad=lo.animation_data
        for curve in ad.action.layers[0].strips[0].channelbag(ad.action_slot).fcurves:
            for k in curve.keyframe_points:k.interpolation='LINEAR'
        groups=[]
        for g in ob.vertex_groups:
            groups.append(dict(name=g.name,weights=[[v.index,gg.weight] for v in mesh.vertices for gg in v.groups if gg.group==g.index]))
        raw=dict(name=mesh.name,source_precision="F32",vertices=[list(v.co) for v in mesh.vertices],edges=[list(e.vertices) for e in mesh.edges],faces=[dict(vertices=list(f.vertices),material_index=f.material_index,smooth=f.use_smooth) for f in mesh.polygons],vertex_normals=[],face_normals=[],uv_layers=[],vertex_colors={},vertex_groups=groups,custom_attributes=[],shape_keys=[],material_slots=[],regions=[],analytical_source=None)
        for i,f in enumerate([1.,6.,6.5,11.,6.,6.]):
            s.frame_set(int(f),subframe=f-int(f))
            if i==5:
                latt.points[0].co_deform.z+=.3
                latt.update_tag();lo.update_tag();bpy.context.view_layer.update()
            dg=bpy.context.evaluated_depsgraph_get();ev=ob.evaluated_get(dg);me=ev.to_mesh()
            k=f"{mode}.{i}";out[k+".local"]=[list(v.co) for v in me.vertices];out[k+".world"]=[list(ev.matrix_world @ v.co) for v in me.vertices];ev.to_mesh_clear()
            ctl=independent.evaluated_get(dg);me=ctl.to_mesh();out[k+".control"]=[list(ctl.matrix_world @ v.co) for v in me.vertices];ctl.to_mesh_clear()
        cases.append(dict(id=mode,mesh=raw,target=trs(ob),parent=trs(parent),owner=start,owner_end=end,lattice=initial,mutated=lattice(),before_array=mode!="after",group=m.vertex_group or None,invert=m.invert_vertex_group,strength=m.strength))
    print("CODEX_W2_CROSS_LATTICE="+json.dumps(dict(cases=cases,expected=out),allow_nan=False))
def main():
    parser=argparse.ArgumentParser();parser.add_argument("--reference-only",action="store_true");args=parser.parse_args()
    p=subprocess.run([str(BLENDER),"--background","--factory-startup","--python-exit-code","1","--python",__file__,"--","--reference"],cwd=ROOT,capture_output=True,text=True,encoding="utf-8",check=True)
    ref=json.loads(next(l.split("=",1)[1] for l in p.stdout.splitlines() if l.startswith("CODEX_W2_CROSS_LATTICE=")))
    if args.reference_only:print("Cross-object Blender checks",len(ref["expected"]));return
    actual=json.loads(subprocess.run([str(EXE)],cwd=ROOT,input=json.dumps(ref["cases"]),capture_output=True,encoding="utf-8",check=True).stdout)
    assert set(actual)==set(ref["expected"])
    checks=[]
    for k,expected in ref["expected"].items():
        got=actual[k]
        error=max(abs(x-y) for a,b in zip(expected,got) for x,y in zip(a,b))
        ok=len(expected)==len(got) and all(len(a)==len(b)==3 for a,b in zip(expected,got)) and error<=3e-6
        checks.append(dict(id=k,status="NUMERICAL_MATCH" if ok else "FAILED",expected=expected,actual=got,max_abs=error));print(k,error,"PASS" if ok else "FAIL")
    result=dict(reference="Blender 5.2.2 d13f752e3b9c",checks=checks,passed=sum(c["status"]=="NUMERICAL_MATCH" for c in checks),failed=sum(c["status"]=="FAILED" for c in checks),atol=3e-6)
    (ROOT/"mapping/codex_w2_cross_lattice_report.json").write_text(json.dumps(result,indent=2),encoding="utf-8")
    raise SystemExit(bool(result["failed"]))
if __name__=="__main__":
    if "--reference" in sys.argv:reference()
    else:main()
