"""Reference Blender drop-file handler: bounded synthetic STL subset, no external process or network."""
from pathlib import Path
import tempfile,json,struct,subprocess,sys,os,hashlib
ROOT=Path(__file__).resolve().parents[2];BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
REV="d13f752e3b9c";TARGET="target/codex_w2_operators";BIN=ROOT/TARGET/"debug/examples"/("codex_w2_operators.exe" if sys.platform=="win32" else "codex_w2_operators")
REPORT=ROOT/"mapping/codex_w2_drop_import_parity_report.json"
def stl(path,triangles):
    data=bytes(80)+struct.pack("<I",len(triangles))
    for tri in triangles:data+=struct.pack("<12fH",0.,0.,1.,*(x for v in tri for x in v),0)
    path.write_bytes(data)
TRI=[[0.,0.,0.],[2.,0.,0.],[0.,1.,0.]]
def fixtures(root):
    fs=[]
    def case(name,files,existing=()):
        d=root/name;d.mkdir()
        for filename,tris in files.items():stl(d/filename,tris)
        fs.append(dict(id=name,existing=list(existing),params={"directory":d.relative_to(ROOT).as_posix(),"files":[{"name":n} for n in files]}))
    case("simple",{"Triangle.stl":[TRI]})
    case("weld_duplicate",{"Welded.stl":[TRI,[[2.,0.,0.],[2.,1.,0.],[0.,1.,0.]],list(reversed(TRI)),[[4.,4.,0.],[4.,4.,0.],[0.,0.,0.]]]})
    case("batch",{"Alpha.stl":[TRI],"Beta.stl":[[[0.,0.,2.],[1.,0.,2.],[0.,1.,2.]]]})
    case("existing_name",{"Triangle.stl":[TRI]},["Triangle"])
    return fs
def probe(job,out):
    import bpy
    if tuple(bpy.app.version)!=(5,2,2) or not bpy.app.build_hash.decode().startswith(REV):raise AssertionError(bpy.app.version_string)
    area=next(a for a in bpy.context.screen.areas if a.type=="VIEW_3D")
    region=next(r for r in area.regions if r.type=="WINDOW")
    result=[]
    for f in json.loads(Path(job).read_text("utf8")):
        for o in list(bpy.context.scene.objects):bpy.data.objects.remove(o,do_unlink=True)
        for n in f["existing"]:
            ob=bpy.data.objects.new(n,None);bpy.context.scene.collection.objects.link(ob)
        directory=str(ROOT/f["params"]["directory"])+os.sep
        with bpy.context.temp_override(area=area,region=region):
            status=bpy.ops.wm.drop_import_file(directory=directory,files=f["params"]["files"])
            rows=sorted([dict(name=o.name,vertices=[list(v.co) for v in o.data.vertices],faces=[list(p.vertices) for p in o.data.polygons],
                selected=o.select_get()) for o in bpy.context.scene.objects if o.type=="MESH"],key=lambda x:x["name"])
        result.append(dict(id=f["id"],status=sorted(status),objects=rows))
    Path(out).write_text(json.dumps(dict(blender=bpy.app.version_string,hash=bpy.app.build_hash.decode(),cases=result)),encoding="utf8")
def junction_gate(root,cmd):
    # Synthetic regular file inside the test directory but outside this Engine's
    # authorized fixture root. A junction tests canonicalization, not traversal.
    allowed=root/"allowed";allowed.mkdir()
    # The fixture Engine still needs the operator catalog for its describe call.
    (allowed/"mapping").mkdir()
    (allowed/"mapping/operators.json").write_bytes((ROOT/"mapping/operators.json").read_bytes())
    denied=root/"outside";denied.mkdir();stl(denied/"Triangle.stl",[TRI])
    link=allowed/"escape"
    if sys.platform=="win32":
        env={**os.environ,"W2_TEST_LINK":str(link),"W2_TEST_TARGET":str(denied)}
        run=subprocess.run(["powershell.exe","-NoProfile","-NonInteractive","-Command",
            "$ErrorActionPreference='Stop'; New-Item -ItemType Junction -Path $env:W2_TEST_LINK -Target $env:W2_TEST_TARGET | Out-Null"],
            check=True,env=env,capture_output=True,text=True,creationflags=subprocess.CREATE_NO_WINDOW)
    else:
        link.symlink_to(denied,target_is_directory=True)
    try:
        assert link.resolve()==denied.resolve()
        f=dict(id="canonical_escape",existing=[],fixture_root=str(allowed),params={"directory":"escape","files":[{"name":"Triangle.stl"}]})
        run=subprocess.run(cmd,cwd=ROOT,input=json.dumps({"drop_fixtures":[f]}),capture_output=True,text=True,check=True)
        response=json.loads(run.stdout)[0]
        safe=(response["reply"]["isError"] and response["unchanged"] and not response["objects"] and
              not response["undo"] and not response["redo"] and "escapes workspace" in json.dumps(response["reply"]))
        return dict(passed=safe,kind="junction" if sys.platform=="win32" else "symlink",response=response)
    finally:
        if sys.platform=="win32":os.rmdir(link)
        else:link.unlink()
def main():
    with tempfile.TemporaryDirectory(prefix="w2_drop_",dir=ROOT/"tests") as d:
        root=Path(d);fs=fixtures(root);job=root/"f.json";out=root/"r.json";job.write_text(json.dumps(fs),encoding="utf8")
        subprocess.run([str(BLENDER),"--background","--factory-startup","--threads","1","--python-exit-code","37","--python",str(Path(__file__).resolve()),"--","probe",str(job),str(out)],check=True,cwd=ROOT,env={**os.environ,"TEMP":d,"TMP":d})
        ref=json.loads(out.read_text("utf8"))
        if "--reference-only" in sys.argv:
            for c in ref["cases"]:print(c["id"],c["status"],[(o["name"],len(o["vertices"]),len(o["faces"]),o["selected"]) for o in c["objects"]])
            return 0
        cmd=[str(BIN)] if "--existing-binary" in sys.argv else ["cargo","run","--quiet","--profile","test","--target-dir",TARGET,"-p","aether_mcp","--example","codex_w2_operators"]
        run=subprocess.run(cmd,cwd=ROOT,input=json.dumps({"drop_fixtures":fs}),capture_output=True,text=True)
        if run.returncode:raise RuntimeError(run.stderr)
        native=json.loads(run.stdout)
        canonical_gate=junction_gate(root,cmd)
    assert len(fs)==len(ref["cases"])==len(native)
    result=[]
    for f,b,r in zip(fs,ref["cases"],native):
        assert f["id"]==b["id"]==r["id"]
        declared=r["description"]["rust_native_available"] is True
        same=(r["reply"]["isError"] is False and r["reply"]["structuredContent"]["status"] in b["status"] and
              b["objects"]==r["objects"] and r["undo"] and r["redo"] and (declared or "--pre-promotion" in sys.argv))
        result.append(dict(id=f["id"],functionality="wm.drop_import_file",input=f,seed=None,
            comparison="exact imported vertices/faces/names/selection and native guarded undo/redo",
            status="EXACT_MATCH" if same else "FAILED",blender=b,rust=r,route_verified=declared,
            max_abs_error=0 if same else None,tolerance=0,limits="Binary STL only; no external handlers, no arbitrary file access or mixed formats"))
    failed=sum(c["status"]=="FAILED" for c in result)
    with BIN.open("rb") as f:sha=hashlib.file_digest(f,"sha256").hexdigest()
    REPORT.write_text(json.dumps(dict(blender=ref["blender"],hash=ref["hash"],passed=len(result)-failed,failed=failed,
        cases=result,canonical_path_negative=canonical_gate,native_binary_sha256=sha),indent=2)+"\n",encoding="utf8")
    print("Drop import",len(result)-failed,"passed;",failed,"failed:",[c["id"] for c in result if c["status"]=="FAILED"])
    print("Canonical path escape:",canonical_gate["passed"])
    return int(bool(failed) or not canonical_gate["passed"])
if __name__=="__main__":
    if "--" in sys.argv and sys.argv[sys.argv.index("--")+1:][:1]==["probe"]:probe(*sys.argv[sys.argv.index("--")+2:])
    else:sys.exit(main())

