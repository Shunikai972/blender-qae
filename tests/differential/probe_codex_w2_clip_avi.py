"""Reference-only clip.open / reload on bounded synthetic silent AVI; no private media."""
from pathlib import Path
import tempfile,subprocess,sys,json,os
ROOT=Path(__file__).resolve().parents[2];BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
REV="d13f752e3b9c"
def probe(first,next_file,out):
    import bpy
    assert tuple(bpy.app.version)==(5,2,2) and bpy.app.build_hash.decode().startswith(REV)
    area=next(a for a in bpy.context.screen.areas if a.type=="VIEW_3D");area.type="CLIP_EDITOR"
    region=next(r for r in area.regions if r.type=="WINDOW");space=area.spaces.active
    def snap():
        c=space.clip
        if c is None:return None
        return dict(name=c.name,size=list(c.size),frame_duration=c.frame_duration,fps=c.fps,frame_start=c.frame_start,
            tracks=[dict(name=t.name,markers=[(m.frame,list(m.co)) for m in t.markers]) for t in c.tracking.tracks])
    with bpy.context.temp_override(area=area,region=region):
        op=bpy.ops.clip.open;assert op.poll();r=op(directory=str(Path(first).parent)+os.sep,files=[{"name":Path(first).name}],relative_path=False)
        before=snap()
        print("OPEN",r,before,flush=True)
        if space.clip is None:raise AssertionError("Actual open did not assign clip")
        t=space.clip.tracking.tracks.new(name="Tracking",frame=1);t.markers.find_frame(1).co=(.25,.5)
        tracked=snap()
        reopened=op(directory=str(Path(first).parent)+os.sep,files=[{"name":Path(first).name}],relative_path=False)
        reopen_state=snap()
        print("REOPEN",reopened,reopen_state,flush=True)
        # The file belongs only to this temp fixture. Replace its bytes in place.
        Path(first).write_bytes(Path(next_file).read_bytes())
        q=bpy.ops.clip.reload()
        after=snap()
        print("RELOAD",q,after,flush=True)
    Path(out).write_text(json.dumps(dict(open_status=sorted(r),open_state=before,tracked=tracked,reopen_status=sorted(reopened),reopen_state=reopen_state,reload_status=sorted(q),after=after)),encoding="utf8")
def main():
    from probe_codex_w2_movie import avi
    with tempfile.TemporaryDirectory(prefix="w2_clip_avi_",dir=ROOT/"tests") as d:
        d=Path(d);first=d/"Clip.avi";next_file=d/"Next.avi";out=d/"out.json";avi(first,8,8,3,24);avi(next_file,6,8,5,24)
        r=subprocess.run([str(BLENDER),"--background","--factory-startup","--threads","1","--python-exit-code","37","--python",str(Path(__file__).resolve()),"--","probe",str(first),str(next_file),str(out)],cwd=ROOT,env={**os.environ,"TEMP":str(d),"TMP":str(d)},capture_output=True,text=True)
        result={"reference_only":True,"blender":REV,"exit":r.returncode,"log":(r.stdout+r.stderr)[-3000:]}
        print(r.stdout);print(r.stderr)
        if out.exists():result.update(json.loads(out.read_text("utf8")))
        elif (d/"blender.crash.txt").exists():result["crash"]=(d/"blender.crash.txt").read_text("utf8",errors="replace")[:2000]
        (ROOT/"mapping/codex_w2_clip_avi_reference.json").write_text(json.dumps(result,indent=2),encoding="utf8")
        return int(r.returncode!=0)
if __name__=="__main__":
    if "--" in sys.argv and sys.argv[sys.argv.index("--")+1:][:1]==["probe"]:probe(*sys.argv[sys.argv.index("--")+2:])
    else:sys.exit(main())

