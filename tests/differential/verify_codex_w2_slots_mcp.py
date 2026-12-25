"""MCP slotted action versioning using actual Blender 5.2 operator."""
from pathlib import Path
import tempfile,json,subprocess,sys,hashlib,copy
ROOT=Path(__file__).resolve().parents[2];BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
REV="d13f752e3b9c";BIN=ROOT/"target/codex_w2_operators/debug/examples/codex_w2_operators.exe";REPORT=ROOT/"mapping/codex_w2_slots_mcp_parity_report.json"
HIDE='bones["Bone"].hide';DEST='pose.'+HIDE
def curve(path,index=0,base=0.):
    return dict(data_path=path,array_index=index,keyframes=[
        dict(frame=f,value=v+base,interpolation=ip,handle_left=[f-.5,v+base-.125],handle_right=[f+.75,v+base+.25])
        for f,v,ip in [(1.,0.,"CONSTANT"),(4.,1.,"LINEAR"),(9.,0.,"CONSTANT")]])
def slot(h,k,n,curves):return dict(handle=h,kind=k,name=n,curves=curves)
def action(n,slots,layer=True):return dict(name=n,layer_name="Layer" if layer else None,keyframe_strip=layer,slots=slots)
def fixtures():
    src=action("DataAction",[slot(1,"ARMATURE","Data",[curve(HIDE),curve("bones[\"Bone\"].envelope_distance",base=2.)])])
    dst=action("ObjectAction",[slot(1,"OBJECT","Rig",[])],False)
    b=dict(data_action={"action":"DataAction","slot":1},object_action={"action":"ObjectAction","slot":1})
    same=action("Shared",[slot(1,"ARMATURE","Data",[curve(HIDE)]),slot(2,"OBJECT","Rig",[])])
    existing=action("ObjectAction",[slot(1,"OBJECT","Rig",[curve(DEST,base=.5)])])
    nohide=action("DataAction",[slot(1,"ARMATURE","Data",[curve("bones[\"Bone\"].envelope_distance",base=2.)])])
    return [
      dict(id="separate_empty_destination",actions=[src,dst],binding=b),
      dict(id="existing_preserved",actions=[src,existing],binding=b),
      dict(id="shared_action_distinct_slots",actions=[same],binding={"data_action":{"action":"Shared","slot":1},"object_action":{"action":"Shared","slot":2}}),
      dict(id="no_hide_curves",actions=[nohide,dst],binding=b)]
def probe(job,out):
    import bpy
    assert tuple(bpy.app.version)==(5,2,2) and bpy.app.build_hash.decode().startswith(REV)
    rows=[]
    for f in json.loads(Path(job).read_text("utf8")):
        bpy.ops.wm.read_factory_settings(use_empty=True)
        bpy.ops.object.armature_add()
        o=bpy.context.object;o.name="Rig";o.data.name="Rig";assert o.data.bones[0].name=="Bone"
        acts={};slots={}
        for d in f["actions"]:
            a=bpy.data.actions.new(d["name"]);acts[a.name]=a
            st=None
            if d["layer_name"] is not None:
                l=a.layers.new(d["layer_name"])
                if d["keyframe_strip"]:st=l.strips.new(type="KEYFRAME")
            for s in d["slots"]:
                sl=a.slots.new(s["kind"],s["name"]);slots[(a.name,s["handle"])]=sl
                if s["curves"]:
                    bag=st.channelbag(sl,ensure=True)
                    for cc in s["curves"]:
                        c=bag.fcurves.new(data_path=cc["data_path"],index=cc["array_index"])
                        for kk in cc["keyframes"]:
                            k=c.keyframe_points.insert(kk["frame"],kk["value"]);k.interpolation=kk["interpolation"]
                            k.handle_left_type=k.handle_right_type="FREE";k.handle_left=kk["handle_left"];k.handle_right=kk["handle_right"]
                        c.update()
        for target,k in [(o.data,"data_action"),(o,"object_action")]:
            bind=f["binding"][k];adt=target.animation_data_create()
            adt.action=acts[bind["action"]];adt.action_slot=slots[(bind["action"],bind["slot"])]
        def snap():
            result=[]
            def curveview(c):
                return dict(data_path=c.data_path,array_index=c.array_index,keyframes=[dict(frame=k.co[0],value=k.co[1],
                    interpolation=k.interpolation,handle_left=list(k.handle_left),handle_right=list(k.handle_right)) for k in c.keyframe_points])
            for name,a in sorted(acts.items()):
                st=a.layers[0].strips[0] if a.layers and a.layers[0].strips else None
                ss=[]
                for sl in sorted(a.slots,key=lambda x:x.handle):
                    bag=st.channelbag(sl) if st is not None else None
                    ss.append(dict(handle=sl.handle,kind=sl.target_id_type,name=sl.name_display,identifier=sl.identifier,
                        curves=[] if bag is None else [curveview(c) for c in bag.fcurves],has_channelbag=bag is not None))
                result.append(dict(name=a.name,layer_name=a.layers[0].name if a.layers else None,keyframe_strip=st is not None,slots=ss))
            return result
        initial=snap()
        def execute():
            try:return sorted(bpy.ops.anim.version_bone_hide_property())
            except RuntimeError as e:return ["CANCELLED"]
        status=execute();after=snap();second_status=execute();second=snap()
        rows.append(dict(id=f["id"],initial=initial,final=after,second=second,status=status,second_status=second_status,
            handle_map=[dict(action=an,logical=h,actual=sl.handle) for (an,h),sl in slots.items()]))
    Path(out).write_text(json.dumps(dict(blender=bpy.app.version_string,hash=bpy.app.build_hash.decode(),cases=rows)),encoding="utf8")
def main():
    fs=[copy.deepcopy(f) for f in fixtures()]
    with tempfile.TemporaryDirectory(prefix="w2_slots_mcp_",dir=ROOT/"tests") as d:
        d=Path(d);job=d/"job.json";out=d/"out.json";job.write_text(json.dumps(fs),encoding="utf8")
        subprocess.run([str(BLENDER),"--background","--factory-startup","--threads","1","--python-exit-code","37","--python",str(Path(__file__).resolve()),"--","probe",str(job),str(out)],check=True,cwd=ROOT)
        ref=json.loads(out.read_text("utf8"))
        if "--reference-only" in sys.argv:
            for c in ref["cases"]:print(c["id"],c["status"],c["initial"]==c["final"],c["final"]==c["second"])
            return 0
        # Blender assigns opaque handles nondeterministically. Preserve the actual
        # oracle's handles in the native imported action, not assumed counters.
        for f,r in zip(fs,ref["cases"]):
            assert f["id"]==r["id"]
            handles={(x["action"],x["logical"]):x["actual"] for x in r["handle_map"]}
            for a in f["actions"]:
                for s in a["slots"]:s["handle"]=handles[(a["name"],s["handle"])]
            for b in f["binding"].values():b["slot"]=handles[(b["action"],b["slot"])]
        cmd=[str(BIN)] if "--existing-binary" in sys.argv else ["cargo","run","--quiet","--profile","test","--target-dir","target/codex_w2_operators","-p","aether_mcp","--example","codex_w2_operators"]
        run=subprocess.run(cmd,cwd=ROOT,input=json.dumps({"slot_fixtures":fs}),capture_output=True,text=True,check=True)
        native=json.loads(run.stdout)
    assert len(fs)==len(ref["cases"])==len(native)
    result=[]
    for f,b,r in zip(fs,ref["cases"],native):
        assert f["id"]==b["id"]==r["id"]
        declared=r["description"]["rust_native_available"] is True
        status=(r["reply"]["isError"]==("CANCELLED" in b["status"])) and (r["second"]["isError"]==("CANCELLED" in b["second_status"]))
        same=status and b["initial"]==r["initial"] and b["final"]==r["final"] and b["second"]==r["second_store"] and r["second_unchanged"] and r["undo"] and r["redo"] and (declared or "--pre-promotion" in sys.argv)
        result.append(dict(id=f["id"],functionality="anim.version_bone_hide_property",input=f,seed=None,
            comparison="Exact slot handles, identifiers, concrete channelbags, FCurve paths/keys/handles/interpolation, statuses, source retention and native guarded undo/replay",
            status="EXACT_MATCH" if same else "FAILED",blender=b,rust=r,route_verified=declared,max_abs_error=0 if same else None,tolerance=0,
            limits="Native explicit isolated registry bound to actual ARMATURE object and its data, first layer/strip scalar channels; no general playback or .blend persistence"))
    failed=sum(c["status"]=="FAILED" for c in result)
    with BIN.open("rb") as f:sha=hashlib.file_digest(f,"sha256").hexdigest()
    REPORT.write_text(json.dumps(dict(blender=ref["blender"],hash=ref["hash"],passed=len(result)-failed,failed=failed,cases=result,native_binary_sha256=sha),indent=2)+"\n",encoding="utf8")
    print("Slotted MCP",len(result)-failed,"passed;",failed,"failed:",[c["id"] for c in result if c["status"]=="FAILED"])
    return int(bool(failed))
if __name__=="__main__":
    if "--" in sys.argv and sys.argv[sys.argv.index("--")+1:][:1]==["probe"]:probe(*sys.argv[sys.argv.index("--")+2:])
    else:sys.exit(main())

