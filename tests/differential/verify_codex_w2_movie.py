"""Real Blender RNA movie decoder + actual deinterlace selected operator, silent AVI.
Interactive movie_strip_add crashes headless; never re-run it. Native explicit
movie add is compared to RNA source metadata/pixels, not a UI macro proof."""
from pathlib import Path
import tempfile,json,subprocess,sys,hashlib,os
ROOT=Path(__file__).resolve().parents[2];BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
REV="d13f752e3b9c";BIN=ROOT/"target/codex_w2_operators/debug/examples/codex_w2_operators.exe";REPORT=ROOT/"mapping/codex_w2_movie_parity_report.json"
def fixture(d):
    from probe_codex_w2_movie import avi
    fs=[]
    for name,w,h,n,selection in [("single_selected",8,8,3,"SINGLE"),("all_selected_padded",5,6,2,"ALL"),("none_selected",7,5,3,"NONE")]:
        p=d/(name+".avi");avi(p,w,h,n,24)
        fs.append(dict(id=name,filepath=p.relative_to(ROOT).as_posix(),width=w,height=h,frames=n,fps=24,selection=selection))
    return fs
def probe(job,out):
    import bpy
    assert tuple(bpy.app.version)==(5,2,2) and bpy.app.build_hash.decode().startswith(REV)
    sc=bpy.context.scene
    area=next(a for a in bpy.context.screen.areas if a.type=="VIEW_3D");area.type="SEQUENCE_EDITOR"
    area.spaces.active.view_type="SEQUENCER";region=next(r for r in area.regions if r.type=="WINDOW")
    result=[]
    for f in json.loads(Path(job).read_text("utf8")):
        seq=sc.sequence_editor_create()
        path=str(ROOT/f["filepath"]);n=f["frames"]
        other=seq.strips.new_movie("Second",path,3,1);m=seq.strips.new_movie("Pattern",path,1,1)
        color=seq.strips.new_effect(name="Color",type="COLOR",channel=2,frame_start=1,length=n)
        # Isolate Pattern source pixels in the VSE render. Native MCP is raw
        # source read, not compositing; ignored scene mute flags only for render.
        other.mute=True;color.mute=True
        for s in seq.strips:s.select=f["selection"]=="ALL" or (f["selection"]=="SINGLE" and s.name=="Pattern")
        sc.render.resolution_x=f["width"];sc.render.resolution_y=f["height"];sc.render.resolution_percentage=100
        sc.render.fps=24;sc.render.fps_base=1.;sc.render.use_sequencer=True;sc.render.image_settings.file_format="PNG"
        sc.render.dither_intensity=0.;sc.view_settings.view_transform="Standard";sc.view_settings.look="None"
        def info():
            rows=[]
            for s in seq.strips:
                row=dict(name=s.name,kind=s.type,channel=s.channel,frame_start=s.frame_final_start,frame_end=s.frame_final_end,selected=s.select,use_deinterlace=None)
                if s.type=="MOVIE":
                    row["use_deinterlace"]=s.use_deinterlace
                    row["movie"]=dict(width=s.elements[0].orig_width,height=s.elements[0].orig_height,fps=s.fps,source_frames=s.frame_duration)
                rows.append(row)
            return sorted(rows,key=lambda x:x["name"])
        def frames(tag):
            result=[]
            for frame in range(1,n+1):
                sc.frame_set(frame)
                file=Path(out).with_name(f'{f["id"]}_{tag}_{frame}.png')
                sc.render.filepath=str(file)
                bpy.ops.render.render(write_still=True)
                im=bpy.data.images.load(str(file),check_existing=False)
                pixels=[round(v*255) for v in im.pixels];w,h=tuple(im.size)
                assert w==f["width"] and h==f["height"] and all(v==255 for v in pixels[3::4])
                rgb=bytes(v for i,v in enumerate(pixels) if i%4!=3).hex()
                bpy.data.images.remove(im);result.append(rgb)
            return result
        before=info();orig=frames("original")
        with bpy.context.temp_override(area=area,region=region,sequencer_scene=sc):
            status=sorted(bpy.ops.sequencer.deinterlace_selected_movies())
        after=info();filtered=frames("filtered")
        with bpy.context.temp_override(area=area,region=region,sequencer_scene=sc):
            second=sorted(bpy.ops.sequencer.deinterlace_selected_movies())
        result.append(dict(id=f["id"],initial=before,final=after,original=orig,filtered=filtered,status=status,second_status=second,second_unchanged=after==info()))
        sc.sequence_editor_clear()
    Path(out).write_text(json.dumps(dict(blender=bpy.app.version_string,hash=bpy.app.build_hash.decode(),cases=result)),encoding="utf8")
def junction_gate(d,cmd):
    from probe_codex_w2_movie import avi
    allowed=d/"allowed";allowed.mkdir();outside=d/"outside";outside.mkdir();avi(outside/"Pattern.avi",8,8,1,24)
    link=allowed/"escape"
    if sys.platform=="win32":
        env={**os.environ,"W2_TEST_LINK":str(link),"W2_TEST_TARGET":str(outside)}
        subprocess.run(["powershell.exe","-NoProfile","-NonInteractive","-Command",
            "$ErrorActionPreference='Stop'; New-Item -ItemType Junction -Path $env:W2_TEST_LINK -Target $env:W2_TEST_TARGET | Out-Null"],
            check=True,env=env,capture_output=True,text=True,creationflags=subprocess.CREATE_NO_WINDOW)
    else:link.symlink_to(outside,target_is_directory=True)
    try:
        assert link.resolve()==outside.resolve()
        f={"fixture_root":str(allowed),"params":{"filepath":"escape/Pattern.avi","frame_start":1,"channel":1,"sound":False}}
        run=subprocess.run(cmd,cwd=ROOT,input=json.dumps({"movie_negative":f}),capture_output=True,text=True,check=True)
        r=json.loads(run.stdout);ok=r["reply"]["isError"] and r["unchanged"] and "escapes workspace" in json.dumps(r["reply"])
        return dict(passed=ok,kind="junction" if sys.platform=="win32" else "symlink",response=r)
    finally:
        if sys.platform=="win32":os.rmdir(link)
        else:link.unlink()
def main():
    with tempfile.TemporaryDirectory(prefix="w2_movie_native_",dir=ROOT/"tests") as d:
        d=Path(d);fs=fixture(d);job=d/"job.json";out=d/"out.json";job.write_text(json.dumps(fs),encoding="utf8")
        subprocess.run([str(BLENDER),"--background","--factory-startup","--threads","1","--python-exit-code","37","--python",str(Path(__file__).resolve()),"--","probe",str(job),str(out)],check=True,cwd=ROOT,env={**os.environ,"TEMP":str(d),"TMP":str(d)})
        ref=json.loads(out.read_text("utf8"))
        if "--reference-only" in sys.argv:
            for c in ref["cases"]:
                print(c["id"],c["status"],len(c["original"]),c["original"]!=c["filtered"],c["second_unchanged"])
            return 0
        cmd=[str(BIN)] if "--existing-binary" in sys.argv else ["cargo","run","--quiet","--profile","test","--target-dir","target/codex_w2_operators","-p","aether_mcp","--example","codex_w2_operators"]
        run=subprocess.run(cmd,cwd=ROOT,input=json.dumps({"movie_fixtures":fs}),capture_output=True,text=True,check=True)
        native=json.loads(run.stdout)
        negative=junction_gate(d,cmd)
    assert len(fs)==len(ref["cases"])==len(native)
    result=[]
    for f,b,r in zip(fs,ref["cases"],native):
        assert f["id"]==b["id"]==r["id"]
        declared=r["description"]["rust_native_available"] is True
        status=r["reply"]["isError"]==False and r["reply"]["structuredContent"]["status"] in b["status"] and r["second"]["isError"]==False and r["second"]["structuredContent"]["status"] in b["second_status"]
        same=status and b["initial"]==r["initial"] and b["final"]==r["final"] and b["original"]==r["original"] and b["filtered"]==r["filtered"] and r["undo"] and r["redo"] and r["second_unchanged"] and b["second_unchanged"] and (declared or "--pre-promotion" in sys.argv)
        result.append(dict(id=f["id"],functionality="sequencer.deinterlace_selected_movies and native AVI decoder",
            input=f,seed=None,comparison="Exact movie metadata from actual RNA new_movie; Blender rendered PNG RGB bytes (silent raw source); actual selected deinterlace op, native MCP undo/redo",
            status="EXACT_MATCH" if same else "FAILED",blender=b,rust=r,route_verified=declared,max_abs_error=0 if same else None,tolerance=0,
            limits="Uncompressed silent BGR24 bottom-up AVI only; interactive movie_strip_add crashed headless (not retried) so add equivalence not tested; no compositing/color-management/retiming/codec claims"))
    failed=sum(c["status"]=="FAILED" for c in result)
    with BIN.open("rb") as f:sha=hashlib.file_digest(f,"sha256").hexdigest()
    REPORT.write_text(json.dumps(dict(blender=ref["blender"],hash=ref["hash"],passed=len(result)-failed,failed=failed,cases=result,canonical_path_negative=negative,native_binary_sha256=sha),indent=2)+"\n",encoding="utf8")
    print("Movie",len(result)-failed,"passed;",failed,"failed:",[c["id"] for c in result if c["status"]=="FAILED"])
    print("Canonical movie path negative:",negative["passed"])
    return int(bool(failed) or not negative["passed"])
if __name__=="__main__":
    if "--" in sys.argv and sys.argv[sys.argv.index("--")+1:][:1]==["probe"]:probe(*sys.argv[sys.argv.index("--")+2:])
    else:sys.exit(main())

