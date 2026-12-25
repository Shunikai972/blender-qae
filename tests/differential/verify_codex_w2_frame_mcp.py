"""MCP frame graph integration vs real Blender parent/linear keys/COPY_LOCATION/collection instance."""
from pathlib import Path
import tempfile,json,subprocess,sys,os,hashlib,math
ROOT=Path(__file__).resolve().parents[2];BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
REV="d13f752e3b9c";TARGET="target/codex_w2_operators";BIN=ROOT/TARGET/"debug/examples"/("codex_w2_operators.exe" if sys.platform=="win32" else "codex_w2_operators")
REPORT=ROOT/"mapping/codex_w2_frame_mcp_parity_report.json"
FRAMES=[1.,6.,6.5,11.]
def probe(out):
    import bpy
    from mathutils import Matrix
    if tuple(bpy.app.version)!=(5,2,2) or not bpy.app.build_hash.decode().startswith(REV):raise AssertionError(bpy.app.version_string)
    for o in list(bpy.context.scene.objects):bpy.data.objects.remove(o,do_unlink=True)
    s=bpy.context.scene
    mesh=bpy.data.meshes.new("FixtureMesh")
    mesh.from_pydata([(-1,-1,-1),(1,-1,-1),(-1,1,1)],[],[(0,1,2)]);mesh.update()
    def obj(name,data,x):
        o=bpy.data.objects.new(name,data);s.collection.objects.link(o);o.location=(x,0,0);return o
    p=obj("Parent",None,2.)
    c=obj("Child",mesh,1.);c.parent=p;c.matrix_parent_inverse=Matrix.Translation((-.5,0,0))
    target=obj("Copy",mesh,0.);con=target.constraints.new('COPY_LOCATION');con.target=c;con.use_x=True;con.use_y=False;con.use_z=False;con.influence=.5
    p.keyframe_insert(data_path="location",frame=1);p.location.x=6.;p.keyframe_insert(data_path="location",frame=11)
    ad=p.animation_data
    for fc in ad.action.layers[0].strips[0].channelbag(ad.action_slot).fcurves:
        for kp in fc.keyframe_points:kp.interpolation="LINEAR"
    coll=bpy.data.collections.new("FixtureInstance");coll.instance_offset=(.25,0,0);coll.objects.link(target)
    root=obj("Instancer",None,10.);root.instance_type="COLLECTION";root.instance_collection=coll
    result=[]
    for frame in FRAMES:
        s.frame_set(int(frame),subframe=frame-int(frame));dg=bpy.context.evaluated_depsgraph_get()
        rows=[]
        for o in [p,c,target,root]:
            v=o.evaluated_get(dg);bounds=None
            if o.data is not None:
                pts=[v.matrix_world@q.co for q in v.data.vertices]
                bounds={"min":[min(p[i] for p in pts) for i in range(3)],"max":[max(p[i] for p in pts) for i in range(3)]}
            rows.append(dict(name=o.name,matrix=[list(x) for x in v.matrix_world],world_bounds=bounds))
        inst=[dict(name=i.object.original.name,matrix=[list(x) for x in i.matrix_world]) for i in dg.object_instances if i.is_instance and i.object.original.name=="Copy"]
        assert len(inst)==1
        result.append(dict(frame=frame,objects=rows,instances=inst))
    Path(out).write_text(json.dumps(dict(blender=bpy.app.version_string,hash=bpy.app.build_hash.decode(),cases=result)),encoding="utf8")
def main():
    with tempfile.TemporaryDirectory(prefix="w2_frame_mcp_",dir=ROOT/"tests") as d:
        out=Path(d)/"ref.json"
        subprocess.run([str(BLENDER),"--background","--factory-startup","--threads","1","--python-exit-code","37","--python",str(Path(__file__).resolve()),"--","probe",str(out)],check=True,cwd=ROOT,env={**os.environ,"TEMP":d,"TMP":d})
        ref=json.loads(out.read_text("utf8"))
        if "--reference-only" in sys.argv:
            for c in ref["cases"]:print(c["frame"],[(o["name"],o["matrix"][0][3]) for o in c["objects"]],c["instances"][0]["matrix"][0][3])
            return 0
        cmd=[str(BIN)] if "--existing-binary" in sys.argv else ["cargo","run","--quiet","--profile","test","--target-dir",TARGET,"-p","aether_mcp","--example","codex_w2_operators"]
        r=subprocess.run(cmd,cwd=ROOT,input=json.dumps({"frame_mcp":FRAMES}),capture_output=True,text=True)
        if r.returncode:raise RuntimeError(r.stderr)
        native=json.loads(r.stdout)
    assert len(ref["cases"])==len(native)==len(FRAMES)
    result=[]
    for b,x in zip(ref["cases"],native):
        assert b["frame"]==x["frame"]
        z=x["reply"]["structuredContent"]
        names={str(o["id"]):o["name"] for o in z["objects"]}
        native_rows=[{k:o[k] for k in ["name","matrix","world_bounds"]} for o in z["objects"]]
        inst=[dict(name=names[str(i["object"])],matrix=i["matrix"]) for i in z["instances"]]
        errors=[]
        mismatch=[]
        def compare(a,b):
            if isinstance(a,dict) and isinstance(b,dict) and a.keys()==b.keys():
                for k in a:compare(a[k],b[k])
            elif isinstance(a,list) and isinstance(b,list) and len(a)==len(b):
                for v,w in zip(a,b):compare(v,w)
            elif type(a) in (float,int) and type(b) in (float,int):
                errors.append(abs(a-b))
            elif a!=b:mismatch.append((a,b))
        compare(b["objects"],native_rows);compare(b["instances"],inst)
        max_abs=max(errors,default=0.0)
        same=(x["reply"]["isError"] is False and x["source_unchanged"] and z["cache_scope"]=="request_local" and not mismatch and max_abs<=1e-6)
        result.append(dict(id=f"frame_{b['frame']}",input=dict(frame=b["frame"],fixture="static parent inverse, linear keys, x-only 0.5 copy location, collection offset 0.25"),
            seed=None,functionality="scene.evaluate_frame explicit MCP",comparison="world matrices/bounds and collection instance world matrix within binary32 tolerance, source scene unchanged",
            status=("EXACT_MATCH" if max_abs==0 else "NUMERICAL_MATCH") if same else "FAILED",blender=b,rust=x,max_abs_error=max_abs,tolerance=1e-6,
            limits="Only this explicit simple frame/constraint fixture, request-local not persisted cache"))
    failed=sum(c["status"]=="FAILED" for c in result)
    with BIN.open("rb") as f:sha=hashlib.file_digest(f,"sha256").hexdigest()
    REPORT.write_text(json.dumps(dict(blender=ref["blender"],hash=ref["hash"],passed=len(result)-failed,failed=failed,
        cases=result,native_binary_sha256=sha),indent=2)+"\n",encoding="utf8")
    print("Frame MCP",len(result)-failed,"passed;",failed,"failed")
    return int(bool(failed))
if __name__=="__main__":
    if "--" in sys.argv and sys.argv[sys.argv.index("--")+1:][:1]==["probe"]:probe(sys.argv[-1])
    else:sys.exit(main())

