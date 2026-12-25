"""Blender clip.track_settings_to_track on a synthetic PNG, no external media."""
from pathlib import Path
import tempfile,json,struct,zlib,subprocess,sys,os,hashlib
ROOT=Path(__file__).resolve().parents[2];BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
REV="d13f752e3b9c";TARGET="target/codex_w2_operators";BIN=ROOT/TARGET/"debug/examples"/("codex_w2_operators.exe" if sys.platform=="win32" else "codex_w2_operators")
REPORT=ROOT/"mapping/codex_w2_clip_parity_report.json"
TRACK=["correlation_min","frames_limit","pattern_match","margin","motion_model","use_brute","use_normalization","use_mask","use_red_channel","use_green_channel","use_blue_channel","weight"]
MARKER=["pattern_corners","search_min","search_max"]
def png(path):
    def c(k,b):return struct.pack(">I",len(b))+k+b+struct.pack(">I",zlib.crc32(k+b)&0xffffffff)
    w,h=256,128
    raw=b"".join(b"\0"+bytes(v for x in range(w) for v in (x,y,(x^y)%256)) for y in range(h))
    path.write_bytes(b"\x89PNG\r\n\x1a\n"+c(b"IHDR",struct.pack(">IIBBBBB",w,h,8,2,0,0,0))+c(b"IDAT",zlib.compress(raw))+c(b"IEND",b""))
def settings(i):
    return dict(correlation_min=.5+i*.125,frames_limit=10+i*5,pattern_match=["KEYFRAME","PREV_FRAME","KEYFRAME"][i],
        margin=7+i,motion_model=["Affine","Loc","Perspective"][i],use_brute=i==0,use_normalization=i!=1,
        use_mask=i==0,use_red_channel=True,use_green_channel=i!=0,use_blue_channel=i!=2,weight=.25+i*.25)
def window(i):
    q=.03125*(i+1);r=.25+i*.0625
    return dict(pattern_corners=[[-q,-q],[q,-q],[q,q],[-q,q]],search_min=[-r,-r],search_max=[r,r])
def fixture(name,frame,selected):
    tracks=[]
    for i,n in enumerate(["Source","Dest","Stay"]):
        tracks.append(dict(name=n,selected=n in selected,markers={str(f):[.125+i*.25,.25+f*.0625] for f in [1,5,9]},
            settings=settings(i),marker_windows={str(f):window((i+j)%3) for j,f in enumerate([1,5,9])}))
    return dict(id=name,frame=frame,active_track="Source",tracks=tracks)
def fixtures():
    return [fixture("exact_frame_copy",5,["Source","Dest"]),fixture("nearest_frame_copy",3,["Dest"]),
            fixture("multiple_selected",9,["Dest","Stay"]),fixture("no_selected_targets",1,["Source"])]
def probe(image,job,out):
    import bpy
    if tuple(bpy.app.version)!=(5,2,2) or not bpy.app.build_hash.decode().startswith(REV):raise AssertionError(bpy.app.version_string)
    area=next(a for a in bpy.context.screen.areas if a.type=="VIEW_3D");area.type="CLIP_EDITOR"
    region=next(r for r in area.regions if r.type=="WINDOW")
    space=area.spaces.active
    result=[]
    for f in json.loads(Path(job).read_text("utf8")):
        clip=bpy.data.movieclips.load(image,check_existing=False);space.clip=clip
        ts=clip.tracking.tracks
        for t in f["tracks"]:
            first=int(min(t["markers"],key=int));tr=ts.new(name=t["name"],frame=first)
            for k,co in t["markers"].items():
                fr=int(k);m=tr.markers.find_frame(fr)
                if m is None:m=tr.markers.insert_frame(fr,co=co)
                else:m.co=co
                for attr in MARKER:setattr(m,attr,t["marker_windows"][k][attr])
            for attr in TRACK:setattr(tr,attr,t["settings"][attr])
            tr.select=t["selected"]
        ts.active=ts[f["active_track"]]
        bpy.context.scene.frame_set(f["frame"])
        def snap():
            return [dict(name=t.name,selected=t.select,settings={k:getattr(t,k) for k in TRACK},
                markers={str(m.frame):list(m.co) for m in t.markers},
                marker_windows={str(m.frame):dict(pattern_corners=[list(x) for x in m.pattern_corners],
                    search_min=list(m.search_min),search_max=list(m.search_max)) for m in t.markers}) for t in ts]
        initial=snap()
        with bpy.context.temp_override(area=area,region=region):
            op=bpy.ops.clip.track_settings_to_track
            assert op.poll()
            status=op()
            assert status=={"FINISHED"}
        result.append(dict(id=f["id"],initial=initial,final=snap(),status=sorted(status)))
    Path(out).write_text(json.dumps(dict(blender=bpy.app.version_string,hash=bpy.app.build_hash.decode(),cases=result)),encoding="utf8")
def main():
    fs=fixtures()
    with tempfile.TemporaryDirectory(prefix="w2_clip_track_",dir=ROOT/"tests") as d:
        path=Path(d)/"frame0001.png";job=Path(d)/"fixtures.json";out=Path(d)/"reference.json";png(path)
        job.write_text(json.dumps(fs),encoding="utf8")
        subprocess.run([str(BLENDER),"--background","--factory-startup","--threads","1","--python-exit-code","37","--python",str(Path(__file__).resolve()),"--","probe",str(path),str(job),str(out)],check=True,cwd=ROOT,env={**os.environ,"TEMP":d,"TMP":d})
        r=json.loads(out.read_text("utf8"))
        if "--reference-only" in sys.argv:
            for f,c in zip(fs,r["cases"]):
                print("initial_exact",f["id"],f["tracks"]==c["initial"])
                print(c["id"],[(t["name"],t["settings"]["motion_model"]) for t in c["final"]],[(t["name"],t["marker_windows"]!=c["initial"][i]["marker_windows"]) for i,t in enumerate(c["final"])])
            return 0
        cmd=[str(BIN)] if "--existing-binary" in sys.argv else ["cargo","run","--quiet","--profile","test","--target-dir",TARGET,"-p","aether_mcp","--example","codex_w2_operators"]
        run=subprocess.run(cmd,cwd=ROOT,input=json.dumps({"clip_fixtures":fs}),capture_output=True,text=True)
        if run.returncode:raise RuntimeError(run.stderr)
        native=json.loads(run.stdout)
    assert len(fs)==len(r["cases"])==len(native)
    result=[]
    for f,b,x in zip(fs,r["cases"],native):
        assert f["id"]==b["id"]==x["id"]
        routed=x["description"]["rust_native_available"] is True
        same=(x["reply"]["isError"] is False and x["initial"]==b["initial"] and x["final"]==b["final"] and
              x["reply"]["structuredContent"]["status"] in b["status"] and x["undo"] and x["redo"]
              and (routed or "--pre-promotion" in sys.argv))
        result.append(dict(id=f["id"],functionality="clip.track_settings_to_track",input=f,seed=None,
            comparison="exact 12 tracking settings, pattern/search window per frame, marker positions and track selection; native undo/redo",
            status="EXACT_MATCH" if same else "FAILED",blender=b,rust=x,route_verified=routed,max_abs_error=0 if same else None,tolerance=0,
            limits="Point-marker tracks and explicit active track; does not execute actual image feature tracking"))
    failed=sum(c["status"]=="FAILED" for c in result)
    with BIN.open("rb") as f:sha=hashlib.file_digest(f,"sha256").hexdigest()
    REPORT.write_text(json.dumps(dict(blender=r["blender"],hash=r["hash"],passed=len(result)-failed,failed=failed,
        cases=result,native_binary_sha256=sha),indent=2)+"\n",encoding="utf8")
    print("W2 clip settings",len(result)-failed,"passed;",failed,"failed:",[c["id"] for c in result if c["status"]=="FAILED"])
    return int(bool(failed))
if __name__=="__main__":
    if "--" in sys.argv and sys.argv[sys.argv.index("--")+1:][:1]==["probe"]:probe(*sys.argv[sys.argv.index("--")+2:])
    else:sys.exit(main())

