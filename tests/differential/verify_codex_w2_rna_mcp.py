"""Reference Blender RNA setters vs AETHER explicit bound MCP adapters."""
from pathlib import Path
import hashlib
import tempfile, json, subprocess, sys
ROOT=Path(__file__).resolve().parents[2]
BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
TARGET="target/codex_w2_operators"
BIN=ROOT/TARGET/"debug/examples"/("codex_w2_operators.exe" if sys.platform=="win32" else "codex_w2_operators")
def native_cmd():
    if "--existing-binary" in sys.argv:
        if not BIN.is_file():raise RuntimeError("Missing linked W2 example")
        return [str(BIN)]
    return ["cargo","run","--quiet","--profile","test","--target-dir",TARGET,"-p","aether_mcp","--example","codex_w2_operators"]
def digest_bin():
    with BIN.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()

REPORT=ROOT/"mapping/codex_w2_rna_mcp_parity_report.json"
def fixtures():
    object_target={"type":"OBJECT","object":"RNAFixture"}
    bevel_target={"type":"BEVEL_MODIFIER","object":"RNAFixture","modifier":"Bevel"}
    scene_target={"type":"SCENE"}
    return [
        dict(id="object_transform",target=object_target,writes=[dict(property="location",value=[1.125,2.25,-3.5]),dict(property="scale",value=[.25,-2.,3.]),dict(property="rotation_euler",value=[.375,-.625,1.25])]),
        dict(id="object_nonbinary_float32",target=object_target,writes=[dict(property="location",value=[.123456789,2.3456789,-4.56789])]),
        dict(id="bevel_clamp",target=bevel_target,writes=[dict(property="width",value=-1.0),dict(property="segments",value=2000)]),
        dict(id="bevel_value",target=bevel_target,writes=[dict(property="width",value=.3125),dict(property="segments",value=7)]),
        dict(id="scene_integer_preserves_subframe",target=scene_target,writes=[dict(property="frame_current",value=21)]),
    ]
def probe(job,out):
    import bpy
    if tuple(bpy.app.version)!=(5,2,2) or not bpy.app.build_hash.decode().startswith("d13f752e3b9c"):raise AssertionError(bpy.app.version_string)
    result=[]
    for f in json.loads(Path(job).read_text("utf8")):
        bpy.ops.mesh.primitive_cube_add()
        ob=bpy.context.object;ob.name="RNAFixture"
        md=ob.modifiers.new(name="Bevel",type="BEVEL");md.width=.1;md.segments=1
        scene=bpy.context.scene
        scene.frame_set(9,subframe=.25)
        actual={"OBJECT":ob,"BEVEL_MODIFIER":md,"SCENE":scene}[f["target"]["type"]]
        for edit in f["writes"]:setattr(actual,edit["property"],edit["value"])
        values={}
        for edit in f["writes"]:
            p=edit["property"];v=getattr(actual,p)
            values[p]=list(v) if p in ("location","scale","rotation_euler") else v
        result.append(dict(id=f["id"],values=values,frame_float=scene.frame_current+scene.frame_subframe))
        bpy.data.objects.remove(ob,do_unlink=True)
    Path(out).write_text(json.dumps(dict(blender=bpy.app.version_string,hash=bpy.app.build_hash.decode(),cases=result)),encoding="utf8")
def main():
    fs=fixtures()
    with tempfile.TemporaryDirectory(prefix="w2_rna_",dir=ROOT/"tests") as d:
        job=Path(d)/"f.json";out=Path(d)/"r.json"
        job.write_text(json.dumps(fs),encoding="utf8")
        subprocess.run([str(BLENDER),"--background","--factory-startup","--threads","1","--python-exit-code","37","--python",str(Path(__file__).resolve()),"--","probe",str(job),str(out)],check=True,cwd=ROOT)
        ref=json.loads(out.read_text("utf8"))
        if "--reference-only" in sys.argv:print(json.dumps(ref));return 0
        run=subprocess.run(native_cmd(),
            cwd=ROOT,input=json.dumps({"rna_fixtures":fs}),capture_output=True,text=True)
        if run.returncode:raise RuntimeError(run.stderr)
        native=json.loads(run.stdout)
    assert len(fs)==len(ref["cases"])==len(native)
    result=[]
    for f,b,r in zip(fs,ref["cases"],native):
        assert f["id"]==b["id"]==r["id"]
        # Rust serializes the f64 promotion of f32 backing storage, exactly same as bpy.
        match=(r["reply"]["isError"] is False and r["read"]["isError"] is False and
               b["values"]==r["read"]["structuredContent"]["values"] and b["frame_float"]==r["frame_float"] and r["undo"] and r["redo"])
        result.append(dict(id=f["id"],input=f,seed=None,functionality="explicit native RNA bound property assignment",
            comparison="exact values and preserved subframe; MCP native undo/redo independent safety gate",status="EXACT_MATCH" if match else "FAILED",
            blender=b,rust=r,max_abs_error=0 if match else None,tolerance=0,limits="No evaluated dependency-graph geometry or arbitrary RNA paths; positive frame context only"))
    fails=sum(c["status"]=="FAILED" for c in result)
    REPORT.write_text(json.dumps(dict(native_binary_sha256=digest_bin(),blender=ref["blender"],hash=ref["hash"],passed=len(result)-fails,failed=fails,cases=result),indent=2)+"\n",encoding="utf8")
    print("RNA bound MCP",len(result)-fails,"passed",fails,"failed")
    return int(bool(fails))
if __name__=="__main__":
    if "--" in sys.argv and sys.argv[sys.argv.index("--")+1:][:1]==["probe"]:probe(*sys.argv[sys.argv.index("--")+2:])
    else:sys.exit(main())

