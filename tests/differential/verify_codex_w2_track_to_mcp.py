"""MCP checked one-time Track To integration. Kernel separately verified by A5."""
from pathlib import Path
import tempfile,json,subprocess,sys,hashlib
ROOT=Path(__file__).resolve().parents[2];BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
REV="d13f752e3b9c";BIN=ROOT/"target/codex_w2_operators/debug/examples/codex_w2_operators.exe";REPORT=ROOT/"mapping/codex_w2_track_to_mcp_parity_report.json"
def fixture():
    def tr(loc,rot,scale):return dict(location=loc,rotation_euler=rot,scale=scale)
    a=tr([2.,-.75,1.],[.25,.125,-.5],[1.,2.,.5])
    b=tr([-1.5,2.25,3.],[.625,-.25,.3],[1.,1.,1.])
    return [
      dict(id="explicit_position",owner=a,target=b,params={"target_location":b["location"],"track_axis":"TRACK_NEGATIVE_Z","up_axis":"UP_Y","influence":1.}),
      dict(id="object_rotated_up",owner=a,target=b,params={"target_object":"Target","track_axis":"TRACK_Y","up_axis":"UP_X","use_target_z":True,"influence":.375}),
      dict(id="object_other_axis",owner=a,target=b,params={"target_object":"Target","track_axis":"TRACK_NEGATIVE_X","up_axis":"UP_Z","influence":.75}),
      dict(id="zero_influence",owner=a,target=b,params={"target_object":"Target","track_axis":"TRACK_X","up_axis":"UP_Z","influence":0.})]
def probe(job,out):
    import bpy
    assert tuple(bpy.app.version)==(5,2,2) and bpy.app.build_hash.decode().startswith(REV)
    rows=[]
    for f in json.loads(Path(job).read_text("utf8")):
        def obj(name,values):
            o=bpy.data.objects.new(name,None);bpy.context.scene.collection.objects.link(o)
            o.location=values["location"];o.rotation_euler=values["rotation_euler"];o.scale=values["scale"];return o
        o=obj("Owner",f["owner"]);t=obj("Target",f["target"]);p=f["params"]
        c=o.constraints.new("TRACK_TO");c.target=t;c.track_axis=p["track_axis"];c.up_axis=p["up_axis"]
        c.use_target_z=p.get("use_target_z",False);c.influence=p["influence"]
        bpy.context.view_layer.update();m=o.evaluated_get(bpy.context.evaluated_depsgraph_get()).matrix_world
        rows.append(dict(id=f["id"],matrix=[list(row) for row in m]))
        bpy.data.objects.remove(o,do_unlink=True);bpy.data.objects.remove(t,do_unlink=True)
    Path(out).write_text(json.dumps(dict(blender=bpy.app.version_string,hash=bpy.app.build_hash.decode(),cases=rows)),encoding="utf8")
def main():
    fs=fixture()
    with tempfile.TemporaryDirectory(prefix="w2_track_mcp_",dir=ROOT/"tests") as d:
        d=Path(d);job=d/"job.json";out=d/"out.json";job.write_text(json.dumps(fs),encoding="utf8")
        subprocess.run([str(BLENDER),"--background","--factory-startup","--threads","1","--python-exit-code","37","--python",str(Path(__file__).resolve()),"--","probe",str(job),str(out)],check=True,cwd=ROOT)
        ref=json.loads(out.read_text("utf8"))
        if "--reference-only" in sys.argv:
            print("Track To references:",len(ref["cases"]));return 0
        cmd=[str(BIN)] if "--existing-binary" in sys.argv else ["cargo","run","--quiet","--profile","test","--target-dir","target/codex_w2_operators","-p","aether_mcp","--example","codex_w2_operators"]
        run=subprocess.run(cmd,cwd=ROOT,input=json.dumps({"track_mcp":fs}),capture_output=True,text=True,check=True)
        native=json.loads(run.stdout)
    assert len(fs)==len(ref["cases"])==len(native)
    result=[]
    for f,b,r in zip(fs,ref["cases"],native):
        assert f["id"]==b["id"]==r["id"]
        e=max(abs(x-y) for a,c in zip(b["matrix"],r["matrix"]) for x,y in zip(a,c))
        same=e<=2e-6 and r["reply"]["isError"] is False and r["undo"] and r["redo"]
        result.append(dict(id=f["id"],functionality="rig.apply_constraint TRACK_TO",input=f,seed=None,
            comparison="World TRS matrix and actual transaction undo/redo; one-shot evaluated transform, reference evaluated persistent constraint",
            status="NUMERICAL_MATCH" if same else "FAILED",blender=b,rust=r,max_abs_error=e,tolerance=2e-6,
            limits="Unparented finite positive owner scales, one-time native transform application, no persistent constraint binding; A5 kernel separately verified"))
    failed=sum(c["status"]=="FAILED" for c in result)
    with BIN.open("rb") as f:sha=hashlib.file_digest(f,"sha256").hexdigest()
    REPORT.write_text(json.dumps(dict(blender=ref["blender"],hash=ref["hash"],passed=len(result)-failed,failed=failed,cases=result,native_binary_sha256=sha),indent=2)+"\n",encoding="utf8")
    print("Track To MCP",len(result)-failed,"passed;",failed,"failed:",[(c["id"],c["max_abs_error"]) for c in result])
    return int(bool(failed))
if __name__=="__main__":
    if "--" in sys.argv and sys.argv[sys.argv.index("--")+1:][:1]==["probe"]:probe(*sys.argv[sys.argv.index("--")+2:])
    else:sys.exit(main())

