"""Actual pinned Blender clip open/reopen/reload vs native MCP active AVI clip.

The fixture is silent, deterministic, authored test media. Metadata and tracking
identity are observed on actual Blender operators; raw pixel checks compare
native decoder bytes against authored synthetic RGB, not a Blender clip render.
"""
from pathlib import Path
import tempfile,subprocess,sys,json,hashlib,os
from probe_codex_w2_movie import avi

ROOT=Path(__file__).resolve().parents[2]
BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
REV="d13f752e3b9c"
BIN=ROOT/"target/codex_w2_operators/debug/examples/codex_w2_operators.exe"
REPORT=ROOT/"mapping/codex_w2_clip_media_parity_report.json"

def authored_rgb_bottom_up(rows):
    return [bytes(c for row in reversed(frame) for pixel in row for c in pixel).hex() for frame in rows]

def junction_gate(d,cmd):
    allowed=d/"allowed";allowed.mkdir();outside=d/"outside";outside.mkdir()
    avi(outside/"Clip.avi",8,8,1,24)
    link=allowed/"escape"
    if sys.platform=="win32":
        env={**os.environ,"W2_TEST_LINK":str(link),"W2_TEST_TARGET":str(outside)}
        subprocess.run(["powershell.exe","-NoProfile","-NonInteractive","-Command",
            "$ErrorActionPreference='Stop'; New-Item -ItemType Junction -Path $env:W2_TEST_LINK -Target $env:W2_TEST_TARGET | Out-Null"],
            check=True,env=env,capture_output=True,text=True,creationflags=subprocess.CREATE_NO_WINDOW)
    else:link.symlink_to(outside,target_is_directory=True)
    try:
        assert link.resolve()==outside.resolve()
        f={"fixture_root":str(allowed),"params":{"directory":"escape","files":[{"name":"Clip.avi"}]}}
        proc=subprocess.run(cmd,cwd=ROOT,input=json.dumps({"clip_media_negative":f}),capture_output=True,text=True,check=True)
        r=json.loads(proc.stdout)
        return dict(passed=r["reply"]["isError"] and r["unchanged"] and "escapes workspace" in json.dumps(r["reply"]),
            kind="junction" if sys.platform=="win32" else "symlink",response=r)
    finally:
        if sys.platform=="win32":os.rmdir(link)
        else:link.unlink()

def main():
    with tempfile.TemporaryDirectory(prefix="w2_clip_media_",dir=ROOT/"tests") as d:
        d=Path(d);first=d/"Clip.avi";next_file=d/"Next.avi";out=d/"out.json"
        a=avi(first,8,8,3,24);b=avi(next_file,6,8,5,24)
        request={"clip_media_fixture":{"first":list(first.read_bytes()),"replacement":list(next_file.read_bytes())}}
        res=subprocess.run([str(BLENDER),"--background","--factory-startup","--threads","1","--python-exit-code","37","--python",
            str(ROOT/"tests/differential/probe_codex_w2_clip_avi.py"),"--","probe",str(first),str(next_file),str(out)],
            cwd=ROOT,env={**os.environ,"TEMP":str(d),"TMP":str(d)},check=True,capture_output=True,text=True)
        assert REV in res.stdout,res.stdout
        ref=json.loads(out.read_text("utf8"))
        if "--reference-only" in sys.argv:
            print(json.dumps(ref,indent=2));return 0
        cmd=[str(BIN)] if "--existing-binary" in sys.argv else ["cargo","run","--quiet","--profile","test","--target-dir","target/codex_w2_operators","-p","aether_mcp","--example","codex_w2_operators"]
        prod=subprocess.run(cmd,cwd=ROOT,input=json.dumps(request),capture_output=True,text=True,check=True)
        rust=json.loads(prod.stdout)
        junction=junction_gate(d,cmd)
        assert first.read_bytes()==next_file.read_bytes() # oracle actually changed synthetic source bytes
    old_pixels=rust["first_frames"]==authored_rgb_bottom_up(a)
    new_pixels=rust["reload_frames"]==authored_rgb_bottom_up(b)
    cases=[]
    limits="Native one active silent uncompressed AVI clip, no interactive file browser, multi-datablock library, arbitrary codecs, image tracking, color-management or Blender clip renderer claim"
    def case(cid,op,reply,snapshot,expected,status,description,gate):
        declared=rust[description]["rust_native_available"] is True
        ok=rust[reply]["isError"] is False and rust[reply]["structuredContent"]["status"] in ref[status] and rust[snapshot]==ref[expected] and gate and (declared or "--pre-promotion" in sys.argv)
        return dict(id=cid,functionality=op,status="EXACT_MATCH" if ok else "FAILED",
            comparison="Actual pinned Blender MovieClip metadata and attached marker coordinates after the named operator; authored raw pixel and history gates native only",
            blender=ref[expected],blender_status=ref[status],rust=rust[snapshot],rust_reply=rust[reply],
            declared_route_verified=declared,max_abs_error=0 if ok else None,tolerance=0,limits=limits)
    cases.append(case("fresh_open","clip.open","opened","first","open_state","open_status","open_description",
        rust["undo_open"] and rust["redo_open"] and old_pixels))
    cases.append(case("reopen_existing","clip.open","reopen","reopen_state","reopen_state","reopen_status","open_description",
        rust["tracked"]==ref["tracked"] and rust["reopen_unchanged"]))
    cases.append(case("reload_changed_source","clip.reload","reload","after","after","reload_status","reload_description",
        rust["undo_reload"] and rust["redo_reload"] and rust["reload_invalid_atomic"] and rust["disk_unchanged"] and new_pixels))
    negative=all(rust["negatives"]) and junction["passed"]
    failed=sum(c["status"]=="FAILED" for c in cases)
    sha=hashlib.sha256(BIN.read_bytes()).hexdigest()
    report=dict(blender="5.2.2",hash=REV,native_binary_sha256=sha,passed=len(cases)-failed,failed=failed,
        cases=cases,canonical_path_negative=junction,native_additional_gates=dict(
        raw_original_authored_rgb=old_pixels,raw_reloaded_authored_rgb=new_pixels,
        undo_open=rust["undo_open"],redo_open=rust["redo_open"],reopen_unchanged=rust["reopen_unchanged"],
        reload_invalid_atomic=rust["reload_invalid_atomic"],undo_reload=rust["undo_reload"],redo_reload=rust["redo_reload"],
        disk_unchanged=rust["disk_unchanged"],invalid_path_and_multi_file_cases=rust["negatives"]),
        limitations=limits)
    REPORT.write_text(json.dumps(report,indent=2)+"\n",encoding="utf8")
    print("Clip media",len(cases)-failed,"passed;",failed,"failed:",[c["id"] for c in cases if c["status"]=="FAILED"])
    print("Canonical clip path negative",junction["passed"],"native negative gate",negative)
    return int(bool(failed) or not negative)
if __name__=="__main__":sys.exit(main())

