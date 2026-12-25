"""Reference Blender non-GPU object/node selection, visibility, and native undo."""
from pathlib import Path
import tempfile,json,subprocess,sys,os,hashlib
ROOT=Path(__file__).resolve().parents[2];BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
REV="d13f752e3b9c";TARGET="target/codex_w2_operators";BIN=ROOT/TARGET/"debug/examples"/("codex_w2_operators.exe" if sys.platform=="win32" else "codex_w2_operators")
REPORT=ROOT/"mapping/codex_w2_selection_parity_report.json"
def fixtures():
    fs=[]
    def obj(name,op,selected,hidden,params):
        fs.append(dict(id=name,op=op,names=["A","B","C","D"],selected=selected,hidden=hidden,params=params))
    for action in ["SELECT","DESELECT","INVERT","TOGGLE"]:
        obj("object_"+action.lower(),"object.select_all",["B"],["D"],{"action":action})
    obj("object_select_empty","object.select_all",[],["D"],{})
    obj("object_cancel_already_selected","object.select_all",["A","B","C"],["D"],{"action":"SELECT"})
    obj("object_no_visible","object.select_all",[],["A","B","C","D"],{"action":"SELECT"})
    obj("hide_selected","object.hide_view_set",["A","C"],["D"],{})
    obj("hide_unselected","object.hide_view_set",["B"],["D"],{"unselected":True})
    obj("hide_no_selection","object.hide_view_set",[],["D"],{})
    obj("reveal_select","object.hide_view_clear",["B"],["A","D"],{})
    obj("reveal_without_select","object.hide_view_clear",["B"],["A","D"],{"select":False})
    obj("reveal_no_hidden","object.hide_view_clear",["B"],[],{})
    for action in ["SELECT","DESELECT","INVERT","TOGGLE"]:
        fs.append(dict(id="node_"+action.lower(),op="node.select_all",names=["A","B","C","D"],selected=["B"],params={"tree":"FixtureTree","action":action}))
    fs.append(dict(id="node_toggle_empty",op="node.select_all",names=["A","B","C","D"],selected=[],params={"tree":"FixtureTree"}))
    fs.append(dict(id="node_noop",op="node.select_all",names=["A","B","C","D"],selected=["A","B","C","D"],params={"tree":"FixtureTree","action":"SELECT"}))
    return fs
def probe(job,out):
    import bpy
    if tuple(bpy.app.version)!=(5,2,2) or not bpy.app.build_hash.decode().startswith(REV):raise AssertionError(bpy.app.version_string)
    area=next(a for a in bpy.context.screen.areas if a.type=="VIEW_3D");region=next(r for r in area.regions if r.type=="WINDOW")
    scene=bpy.context.scene
    # Deliberately do not call RegionView3D.update: prior reference process
    # hit Blender GPU_matrix_ortho_set access violation without a GPU context.
    result=[]
    for f in json.loads(Path(job).read_text("utf8")):
        name=f["op"].split(".")[1];params=f["params"].copy()
        if f["op"].startswith("object."):
            area.type="VIEW_3D";region=next(r for r in area.regions if r.type=="WINDOW")
            for o in list(scene.objects):bpy.data.objects.remove(o,do_unlink=True)
            for n in f["names"]:
                ob=bpy.data.objects.new(n,None);scene.collection.objects.link(ob)
                ob.hide_set(n in f["hidden"]);ob.select_set(n in f["selected"])
            bpy.context.view_layer.objects.active=bpy.data.objects["A"]
            def snap():
                return dict(objects=sorted(o.name for o in scene.objects),
                    selected=sorted(o.name for o in scene.objects if o.select_get()),
                    hidden=sorted(o.name for o in scene.objects if o.hide_get()))
            initial=snap()
            with bpy.context.temp_override(area=area,region=region):
                op=getattr(bpy.ops.object,name);assert op.poll(),f["id"];status=op(**params)
            final=snap()
        else:
            area.type="NODE_EDITOR";space=area.spaces.active;space.tree_type="ShaderNodeTree";space.pin=True
            region=next(r for r in area.regions if r.type=="WINDOW")
            tree=bpy.data.node_groups.new("FixtureTree","ShaderNodeTree")
            space.node_tree=tree
            for n in f["names"]:
                nd=tree.nodes.new("ShaderNodeValue");nd.name=n;nd.select=n in f["selected"]
            assert space.edit_tree==tree
            params.pop("tree")
            def snap():return dict(nodes=[n.name for n in tree.nodes],selected=sorted(n.name for n in tree.nodes if n.select))
            initial=snap()
            with bpy.context.temp_override(area=area,region=region):
                op=bpy.ops.node.select_all;assert op.poll();status=op(**params)
            final=snap()
            space.node_tree=None
            bpy.data.node_groups.remove(tree)
        result.append(dict(id=f["id"],initial=initial,final=final,status=sorted(status)))
    Path(out).write_text(json.dumps(dict(blender=bpy.app.version_string,hash=bpy.app.build_hash.decode(),cases=result,
        viewport_context_probe={"status":"CONTEXT_REQUIRED","evidence":"Earlier isolated reference run RegionView3D.update hit GPU_matrix_ortho_set 0xc0000005 without context; deliberately not retried"})),encoding="utf8")
def main():
    fs=fixtures()
    with tempfile.TemporaryDirectory(prefix="w2_selection_",dir=ROOT/"tests") as d:
        job=Path(d)/"f.json";out=Path(d)/"reference.json";job.write_text(json.dumps(fs),encoding="utf8")
        subprocess.run([str(BLENDER),"--background","--factory-startup","--threads","1","--python-exit-code","37","--python",str(Path(__file__).resolve()),"--","probe",str(job),str(out)],check=True,cwd=ROOT,env={**os.environ,"TEMP":d,"TMP":d})
        ref=json.loads(out.read_text("utf8"))
        if "--reference-only" in sys.argv:
            for c in ref["cases"]:print(c["id"],c["status"],c["final"]["selected"],c["final"].get("hidden"))
            return 0
        cmd=[str(BIN)] if "--existing-binary" in sys.argv else ["cargo","run","--quiet","--profile","test","--target-dir",TARGET,"-p","aether_mcp","--example","codex_w2_operators"]
        r=subprocess.run(cmd,cwd=ROOT,input=json.dumps({"selection_fixtures":fs}),capture_output=True,text=True)
        if r.returncode:raise RuntimeError(r.stderr)
        native=json.loads(r.stdout)
    assert len(fs)==len(ref["cases"])==len(native)
    result=[]
    for f,b,r in zip(fs,ref["cases"],native):
        assert f["id"]==b["id"]==r["id"]
        # PASS_THROUGH/CANCELLED describe an actual no-op, not an invented success.
        same=(r["reply"]["isError"] is False and r["initial"]==b["initial"] and r["final"]==b["final"] and
              r["reply"]["structuredContent"]["status"] in b["status"] and r["undo"] and r["redo"])
        result.append(dict(id=f["id"],functionality=f["op"],input=f,seed=None,comparison="exact selected object/node IDs, hidden flags and status; native guarded undo/redo",
            status="EXACT_MATCH" if same else "FAILED",blender=b,rust=r,max_abs_error=0 if same else None,tolerance=0,
            limits="Single visible layer and top-level NodeTree only; no viewport draw order/socket sub-selection or UI sync claim"))
    failed=sum(c["status"]=="FAILED" for c in result)
    with BIN.open("rb") as f:sha=hashlib.file_digest(f,"sha256").hexdigest()
    REPORT.write_text(json.dumps(dict(blender=ref["blender"],hash=ref["hash"],passed=len(result)-failed,failed=failed,
        cases=result,native_binary_sha256=sha,viewport_context_probe=ref["viewport_context_probe"]),indent=2)+"\n",encoding="utf8")
    print("W2 selection",len(result)-failed,"passed;",failed,"failed:",[c["id"] for c in result if c["status"]=="FAILED"])
    return int(bool(failed))
if __name__=="__main__":
    if "--" in sys.argv and sys.argv[sys.argv.index("--")+1:][:1]==["probe"]:probe(*sys.argv[sys.argv.index("--")+2:])
    else:sys.exit(main())

