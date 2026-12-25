"""W2 operators: real Blender VSE and explicit context gating, without external media."""
from pathlib import Path
import hashlib
import copy, hashlib, json, struct, tempfile, subprocess, sys, time, zlib
ROOT=Path(__file__).resolve().parents[2]
BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
REV="d13f752e3b9c"
REPORT=ROOT/"mapping/codex_w2_operators_parity_report.json"
TARGET="target/codex_w2_operators"
BIN=ROOT/TARGET/"debug/examples"/("codex_w2_operators.exe" if sys.platform=="win32" else "codex_w2_operators")
def native_cmd():
    if "--existing-binary" in sys.argv:
        if not BIN.is_file():raise RuntimeError("Missing linked W2 example")
        return [str(BIN)]
    return ["cargo","run","--quiet","--profile","test","--target-dir",TARGET,"-p","aether_mcp","--example","codex_w2_operators"]
def digest_bin():
    with BIN.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()

def synthetic_png(path,width=256,height=128):
    # Synthetic still-image fixture only; no external media/audio.
    def chunk(tag,body):
        return struct.pack(">I",len(body))+tag+body+struct.pack(">I",zlib.crc32(tag+body)&0xffffffff)
    data=b"".join(b"\0"+bytes(v for x in range(width) for v in (x%256,y%256,(x^y)%256)) for y in range(height))
    path.write_bytes(b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",width,height,8,2,0,0,0))+chunk(b"IDAT",zlib.compress(data))+chunk(b"IEND",b""))
def strip(name,start,duration,ch,opacity=.625,source_ref="color:0.25,0.5,0.75"):
    return dict(name=name,kind="COLOR",frame_start=start,frame_duration=duration,
        channel=ch,opacity=opacity,source_ref=source_ref,muted=False,locked=False)
def fixtures():
    fs=[]
    def case(name,op,ss,selected,delta):
        fs.append(dict(id=name,op=op,timeline=dict(fps=24.0,strips=ss),selected=selected,
                       params=dict(TRANSFORM_OT_seq_slide={"value":delta})))
    base=[strip("Paint",1,10,1),strip("Other",25,5,2,.875)]
    case("simple_duplicate","sequencer.duplicate_move",base,["Paint"],[12,1])
    case("linked_color_duplicate","sequencer.duplicate_move_linked",base,["Paint"],[0,2])
    case("move_backward","sequencer.duplicate_move",[strip("B",50,6,2),strip("C",18,10,1)],["B"],[-15,-1])
    case("selected_pair","sequencer.duplicate_move",[strip("B",1,8,1),strip("C",8,15,2),strip("Stay",30,10,1)],["B","C"],[45,1])
    case("linked_pair","sequencer.duplicate_move_linked",[strip("A",1,6,1),strip("B",20,6,1)],["A","B"],[0,2])
    case("existing_suffix","sequencer.duplicate_move",[strip("Paint",1,4,1),strip("Paint.001",10,8,1)],["Paint"],[35,0])
    case("numeric_suffix_original","sequencer.duplicate_move",[strip("Paint.001",1,5,1)],["Paint.001"],[20,0])
    for side in ["LEFT","RIGHT","BOTH","LEFT_NEIGHBOR","RIGHT_NEIGHBOR","BOTH_NEIGHBORS"]:
        ss=[strip("Left",1,5,1),strip("Center",6,5,1),strip("Right",11,5,1),strip("OtherChannel",6,5,2)]
        fs.append(dict(id="handles_"+side.lower(),op="sequencer.select_handles",timeline=dict(fps=24.0,strips=ss),
            selected=["Center"],left=["Center"],right=[],params={"side":side}))
    for action in ["SELECT","DESELECT","INVERT","TOGGLE"]:
        ss=[strip("A",1,5,1),strip("B",6,5,1),strip("C",11,5,2)]
        fs.append(dict(id="select_all_"+action.lower(),op="sequencer.select_all",timeline=dict(fps=24.0,strips=ss),
            selected=["B"],left=[],right=["B"],params={"action":action}))
    fs.append(dict(id="select_all_toggle_empty",op="sequencer.select_all",timeline=dict(fps=24.0,strips=[strip("A",1,5,1),strip("B",6,5,2)]),
        selected=[],left=[],right=[],params={}))
    return fs
def blender_probe(image,job,out):
    import bpy
    if tuple(bpy.app.version)!=(5,2,2) or not bpy.app.build_hash.decode().startswith(REV):raise AssertionError(bpy.app.version_string)
    area=next(a for a in bpy.context.screen.areas if a.type=="VIEW_3D")
    area.type="CLIP_EDITOR"
    region=next(r for r in area.regions if r.type=="WINDOW")
    space=area.spaces.active
    clip=bpy.data.movieclips.load(str(image));space.clip=clip
    bpy.context.scene.frame_set(1)
    tracks=clip.tracking.tracks
    for name,co in [("A",(.15,.15)),("B",(.5,.4)),("C",(.8,.8))]:
        tr=tracks.new(name=name,frame=1);tr.markers.find_frame(1).co=co;tr.select=False;tr.select_pattern=False;tr.select_search=False
    def projection():
        return dict(origin=region.view2d.view_to_region(0,0,clip=False),extent=region.view2d.view_to_region(1,1,clip=False))
    with bpy.context.temp_override(area=area,region=region):
        initial_proj=projection()
        view_all=list(bpy.ops.clip.view_all(fit_view=True))
        after_proj=projection()
        # Invalid sentinel coordinates are not fed to a Blender gesture.
        clip_gate=dict(before=initial_proj,after=after_proj,view_all=view_all,
            poll={n:getattr(bpy.ops.clip,n).poll() for n in ("select_box","select_circle","select_lasso")},
            projectable=(after_proj["origin"]!=after_proj["extent"] and all(abs(v)<(1<<30) for q in after_proj.values() for v in q)))
    # Sequencer macro accepts explicit frame/channel slide, independent from View2D.
    area.type="SEQUENCE_EDITOR"
    area.spaces.active.view_type="SEQUENCER"
    region=next(r for r in area.regions if r.type=="WINDOW")
    scene=bpy.context.scene
    result=[]
    for f in json.loads(Path(job).read_text("utf8")):
        seq=scene.sequence_editor_create()
        def snap():
            return sorted([dict(name=s.name,start=s.frame_final_start,end=s.frame_final_end,channel=s.channel,
                opacity=round(s.blend_alpha,7),source_ref="color:"+",".join(format(float(v),".9g") for v in s.color),
                muted=s.mute,locked=s.lock,selected=s.select,left=s.select_left_handle,right=s.select_right_handle) for s in seq.strips],key=lambda s:s["name"])
        for ss in f["timeline"]["strips"]:
            s=seq.strips.new_effect(name=ss["name"],type="COLOR",channel=ss["channel"],frame_start=ss["frame_start"],length=ss["frame_duration"])
            s.blend_alpha=ss["opacity"];s.color=[float(v) for v in ss["source_ref"].split(":")[1].split(",")]
            s.mute=ss["muted"];s.lock=ss["locked"]
        for s in seq.strips:
            s.select=s.name in f["selected"]
            s.select_left_handle=s.name in f.get("left",[])
            s.select_right_handle=s.name in f.get("right",[])
        seq.active_strip=seq.strips[f["selected"][0]] if f["selected"] else seq.strips[0]
        initial=snap()
        with bpy.context.temp_override(area=area,region=region,sequencer_scene=scene):
            op=getattr(bpy.ops.sequencer,f["op"].split(".")[1])
            assert op.poll(),("No sequencer context",f["id"])
            start=time.perf_counter();status=op(**f["params"]);dt=(time.perf_counter()-start)*1000
            assert status=={"FINISHED"},(f["id"],status)
        result.append(dict(id=f["id"],initial=initial,final=snap(),status=sorted(status),elapsed_ms=dt))
        scene.sequence_editor_clear()
    Path(out).write_text(json.dumps(dict(blender=bpy.app.version_string,hash=bpy.app.build_hash.decode(),clip_context_probe=clip_gate,cases=result)),encoding="utf8")
def main():
    fs=fixtures()
    if "--first-slice" in sys.argv:
        fs=[f for f in fs if f["op"] in {"sequencer.duplicate_move","sequencer.duplicate_move_linked"}]
    with tempfile.TemporaryDirectory(prefix="w2_clip_ref_",dir=ROOT/"tests") as d:
        path=Path(d)/"frame0001.png";job=Path(d)/"fixtures.json";out=Path(d)/"result.json";synthetic_png(path)
        job.write_text(json.dumps(fs),encoding="utf8")
        subprocess.run([str(BLENDER),"--background","--factory-startup","--threads","1","--python-exit-code","37","--python",str(Path(__file__).resolve()),"--","probe",str(path),str(job),str(out)],check=True,cwd=ROOT)
        reference=json.loads(out.read_text("utf8"))
        if "--reference-only" in sys.argv:
            print(json.dumps(reference));return 0
        cmd=native_cmd()
        run=subprocess.run(cmd,cwd=ROOT,input=json.dumps(fs),capture_output=True,text=True)
        if run.returncode:raise RuntimeError(run.stderr)
        native=json.loads(run.stdout)
    assert len(reference["cases"])==len(native)==len(fs)
    cases=[]
    for f,b,r in zip(fs,reference["cases"],native):
        assert f["id"]==b["id"]==r["id"]
        # Exact integers, source references, selection and binary fractions only.
        same=(b["initial"]==r["initial"] and b["final"]==r["final"] and r["reply"]["isError"] is False)
        route_verified=(r["description"]["rust_native_available"] is True)
        if not route_verified and "--pre-promotion" not in sys.argv:same=False
        no_change=r["initial"]==r["final"]
        if no_change:
            undo=bool(r["undo"] and r["undo"]["response"]["isError"] and r["undo"]["state"]==r["initial"])
            redo=bool(r["redo"] and r["redo"]["response"]["isError"] and r["redo"]["state"]==r["final"])
        else:
            undo=bool(r["undo"] and not r["undo"]["response"]["isError"] and r["undo"]["state"]==r["initial"])
            redo=bool(r["redo"] and not r["redo"]["response"]["isError"] and r["redo"]["state"]==r["final"])
        cases.append(dict(id=f["id"],op=f["op"],input=f,seed=None,comparison="exact timeline strip names/bounds/channels/opacity/source_ref and selection; native undo/redo",
            status="EXACT_MATCH" if same and undo and redo else "FAILED",blender=b,rust=r,
            max_abs_error=0 if same else None,tolerance=0,undo=undo,redo=redo,route_verified=route_verified,limits="Simple ColorStrip, no media/data ownership, collisions refused; Blender UI global undo not compared",
            duration_ms={"blender":b["elapsed_ms"],"rust":r["elapsed_ms"]}))
    failed=sum(c["status"]=="FAILED" for c in cases)
    report=dict(native_binary_sha256=digest_bin(),blender=reference["blender"],hash=reference["hash"],passed=len(cases)-failed,failed=failed,
        cases=cases,context_probe=reference["clip_context_probe"])
    REPORT.write_text(json.dumps(report,indent=2,ensure_ascii=False)+"\n",encoding="utf8")
    print("W2 operators",len(cases)-failed,"passed;",failed,"failed:",[c["id"] for c in cases if c["status"]=="FAILED"])
    return int(bool(failed))
if __name__=="__main__":
    if "--" in sys.argv and sys.argv[sys.argv.index("--")+1:][:1]==["probe"]:blender_probe(*sys.argv[sys.argv.index("--")+2:])
    else:sys.exit(main())

