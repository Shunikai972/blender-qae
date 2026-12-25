import argparse,json,pathlib,subprocess,sys
ROOT=pathlib.Path(__file__).resolve().parents[2]
BLENDER=pathlib.Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
EXE=ROOT/"target/codex_w2_core/debug/examples/codex_w2_join.exe"
def reference():
    import bpy
    assert bpy.app.version==(5,2,2) and bpy.app.build_hash.decode().startswith("d13f752e3b9c")
    bpy.ops.wm.read_factory_settings(use_empty=True);s=bpy.context.scene
    m=bpy.data.meshes.new("Mesh");m.from_pydata([(0,0,0),(1,.2,0),(.1,1,.4)],[],[(0,1,2)]);m.update()
    a=bpy.data.objects.new("Active",m);s.collection.objects.link(a);a.location=(2,.3,-1);a.rotation_euler=(.3,-.25,.4);a.scale=(1.2,.7,1.3)
    b=bpy.data.objects.new("Child",None);s.collection.objects.link(b);b.parent=a;b.location=(.2,1,2);b.scale=(.8,1.1,.9)
    basis=a.shape_key_add(name="Basis",from_mix=False);k=a.shape_key_add(name="Morph",from_mix=False);k.data[0].co=(.2,.3,.4);k.value=.35
    bpy.context.view_layer.update()
    def trs(o):return dict(location=list(o.location),rotation_euler=list(o.rotation_euler),scale=list(o.scale))
    def keys():return [dict(name=k.name,value=k.value,offsets=[list(p.co-basis.data[i].co) for i,p in enumerate(k.data)])]
    def rows(m):return [list(row) for row in m]
    raw=dict(name=m.name,source_precision="F32",vertices=[list(v.co) for v in m.vertices],edges=[list(e.vertices) for e in m.edges],faces=[dict(vertices=list(f.vertices),material_index=f.material_index,smooth=f.use_smooth) for f in m.polygons],vertex_normals=[],face_normals=[],uv_layers=[],vertex_colors={},vertex_groups=[],custom_attributes=[],shape_keys=keys(),material_slots=[],regions=[],analytical_source=None)
    job=dict(mesh=raw,active=trs(a),child=trs(b));before=rows(b.matrix_world)
    a.select_set(True);bpy.context.view_layer.objects.active=a
    assert bpy.ops.object.transform_apply(location=True,rotation=True,scale=True)=={"FINISHED"}
    bpy.context.view_layer.update()
    expected=dict(vertices=[list(v.co) for v in m.vertices],shape_keys=keys(),transform=trs(a),child_world_before=before,child_world_after=rows(b.matrix_world))
    print("CODEX_W2_APPLY_JSON="+json.dumps(dict(job=job,expected=expected),allow_nan=False))
def main():
    parser=argparse.ArgumentParser();parser.add_argument("--reference-only",action="store_true");args=parser.parse_args()
    p=subprocess.run([str(BLENDER),"--background","--factory-startup","--python-exit-code","1","--python",__file__,"--","--reference"],cwd=ROOT,capture_output=True,text=True,encoding="utf-8",check=True)
    ref=json.loads(next(l.split("=",1)[1] for l in p.stdout.splitlines() if l.startswith("CODEX_W2_APPLY_JSON=")))
    if args.reference_only:print("Blender apply transform reference, child world matrix preserved");return
    actual=json.loads(subprocess.run([str(EXE),"--apply"],cwd=ROOT,input=json.dumps(ref["job"]),capture_output=True,encoding="utf-8",check=True).stdout)
    checks=[]
    def flat(k,a,b):
        if isinstance(a,dict):
            assert set(a)==set(b)
            for i,v in a.items():flat(k+"."+i,v,b[i])
        elif isinstance(a,list):
            assert len(a)==len(b)
            for i,(l,r) in enumerate(zip(a,b)):flat(k+f".{i}",l,r)
        else:
            ok=abs(a-b)<=3e-6 if type(a) is float else a==b
            checks.append(dict(id=k,status=("EXACT_MATCH" if a==b else "NUMERICAL_MATCH") if ok else "FAILED",expected=a,actual=b))
    flat("apply",ref["expected"],actual)
    report=dict(reference="Blender 5.2.2 d13f752e3b9c actual bpy.ops.object.transform_apply; local child representation may differ; world preserved",atol=3e-6,checks=checks,passed=sum(c["status"]!="FAILED" for c in checks),failed=sum(c["status"]=="FAILED" for c in checks))
    (ROOT/"mapping/codex_w2_core_apply_transform_report.json").write_text(json.dumps(report,indent=2),encoding="utf-8")
    print(report["passed"],"/",len(checks),"apply transform scalar checks")
    for c in checks:
        if c["status"]=="FAILED":print(c)
    raise SystemExit(bool(report["failed"]))
if __name__=="__main__":
    if "--reference" in sys.argv:reference()
    else:main()
