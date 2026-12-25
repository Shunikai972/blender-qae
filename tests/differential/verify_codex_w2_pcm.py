"""Silent WAV decoding against Blender's actual aud/FFmpeg backend."""
from pathlib import Path
import hashlib
import tempfile, json, struct, subprocess, sys
ROOT=Path(__file__).resolve().parents[2]
BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
REV="d13f752e3b9c"
TARGET="target/codex_w2_operators"
BIN=ROOT/TARGET/"debug/examples"/("codex_w2_operators.exe" if sys.platform=="win32" else "codex_w2_operators")
def native_cmd():
    if "--existing-binary" in sys.argv:
        if not BIN.is_file():raise RuntimeError("Missing linked W2 example")
        return [str(BIN)]
    return ["cargo","run","--quiet","--profile","test","--target-dir",TARGET,"-p","aether_mcp","--example","codex_w2_operators"]
def digest_bin():
    with BIN.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()

REPORT=ROOT/"mapping/codex_w2_pcm_parity_report.json"
def wav(bits,encoding,channels,frames):
    rate=48000;align=channels*bits//8;n=frames*align
    data=bytes([128 if bits==8 else 0])*n
    fmt=struct.pack("<HHIIHH",encoding,channels,rate,rate*align,align,bits)
    # Strictly silence, no protected/original music or generated sound effects.
    body=b"WAVEfmt "+struct.pack("<I",len(fmt))+fmt+b"data"+struct.pack("<I",n)+data+bytes(n&1)
    return b"RIFF"+struct.pack("<I",len(body))+body
def probe(job,out):
    import bpy,aud
    if tuple(bpy.app.version)!=(5,2,2) or not bpy.app.build_hash.decode().startswith(REV):raise AssertionError(bpy.app.version_string)
    result=[]
    for f in json.loads(Path(job).read_text("utf8")):
        s=aud.Sound.file(f["path"])
        data=s.data()
        result.append(dict(id=f["id"],specs=list(s.specs),shape=list(data.shape),sample_count=int(data.size),max_abs=float(abs(data).max()) if data.size else 0.))
    Path(out).write_text(json.dumps(dict(blender=bpy.app.version_string,hash=bpy.app.build_hash.decode(),cases=result)),encoding="utf8")
def main():
    fs=[]
    with tempfile.TemporaryDirectory(prefix="w2_pcm_",dir=ROOT/"tests") as d:
        for enc,bits in [(1,8),(1,16),(1,24),(1,32),(3,32)]:
            for ch in [1,2]:
                path=Path(d)/f"silence_{enc}_{bits}_{ch}.wav";raw=wav(bits,enc,ch,17)
                path.write_bytes(raw)
                fs.append(dict(id=path.stem,path=str(path),data=raw.hex(),bits=bits,encoding=enc,channels=ch,frames=17))
        job=Path(d)/"f.json";out=Path(d)/"r.json"
        job.write_text(json.dumps(fs),encoding="utf8")
        subprocess.run([str(BLENDER),"--background","--factory-startup","--threads","1","--python-exit-code","37","--python",str(Path(__file__).resolve()),"--","probe",str(job),str(out)],check=True,cwd=ROOT)
        ref=json.loads(out.read_text("utf8"))
        if "--reference-only" in sys.argv:print(json.dumps(ref));return 0
        # Inputs go as explicit hex bytes; runner has no general filesystem access.
        native_inputs=[{k:v for k,v in f.items() if k!="path"} for f in fs]
        r=subprocess.run(native_cmd(),
            cwd=ROOT,input=json.dumps({"pcm_fixtures":native_inputs}),capture_output=True,text=True)
        if r.returncode:raise RuntimeError(r.stderr)
        native=json.loads(r.stdout)
    assert len(fs)==len(ref["cases"])==len(native)
    result=[]
    for f,b,r in zip(native_inputs,ref["cases"],native):
        assert f["id"]==b["id"]==r["id"]
        # aud.Specs is (sample rate,channels). Check actual array extent, not only header.
        same=(b["specs"]==r["specs"] and b["sample_count"]==r["sample_count"] and b["max_abs"]==r["max_abs"]==0 and r["frames"]==f["frames"])
        result.append(dict(id=f["id"],input=f,seed=None,functionality="authorized/synthetic silent PCM decode",
            comparison="exact sample count, rate, channel count, silence amplitude",status="EXACT_MATCH" if same else "FAILED",
            blender=b,rust=r,max_abs_error=0 if same else None,tolerance=0,limits="Silent test content; no nonzero audio waveform or device latency parity"))
    failed=sum(c["status"]=="FAILED" for c in result)
    REPORT.write_text(json.dumps(dict(native_binary_sha256=digest_bin(),blender=ref["blender"],hash=ref["hash"],passed=len(result)-failed,failed=failed,cases=result),indent=2)+"\n",encoding="utf8")
    print("PCM",len(result)-failed,"passed;",failed,"failed")
    return int(bool(failed))
if __name__=="__main__":
    if "--" in sys.argv and sys.argv[sys.argv.index("--")+1:][:1]==["probe"]:probe(*sys.argv[sys.argv.index("--")+2:])
    else:sys.exit(main())

