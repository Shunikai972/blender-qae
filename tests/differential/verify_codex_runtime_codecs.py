"""Verify installed codecs end-to-end on a generated black/white fixture.
This is native Blender/FFmpeg availability, not Rust implementation or pixel parity.
"""
import json,shutil,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
FORMATS=[("AVIF","avif","av1"),("JPEG2000","jp2","jpeg2000"),("WEBP","webp","webp")]
script='''
import bpy,sys,json
from pathlib import Path
root=Path(sys.argv[-1]);scene=bpy.context.scene
assert bpy.app.version==(5,2,2) and bpy.app.build_hash.decode().startswith('d13f752e3b9c')
r=dict(version=bpy.app.version_string,commit=bpy.app.build_hash.decode(),formats={})
im=bpy.data.images.new("codex synthetic contrast",width=32,height=32,alpha=False)
im.pixels=[v for y in range(32) for x in range(32) for v in ([float(x>=16)]*3+[1.])]
scene.view_settings.view_transform="Raw"
scene.render.image_settings.color_mode="RGB"
for fmt,ext in [('AVIF','avif'),('JPEG2000','jp2'),('WEBP','webp')]:
    record={};r['formats'][fmt]=record
    try:
        scene.render.image_settings.file_format=fmt
        if fmt=='JPEG2000':scene.render.image_settings.jpeg2k_codec='JP2'
        p=root/('codex_strip.'+ext)
        im.save_render(str(p),scene=scene)
        loaded=bpy.data.images.load(str(p),check_existing=False)
        try:
            a=loaded.pixels[(16*32+4)*4];b=loaded.pixels[(16*32+28)*4]
            record.update(bytes=p.stat().st_size,size=list(loaded.size),native_samples_linear=[a,b])
        finally:bpy.data.images.remove(loaded)
    except Exception as e: record['error']=str(e)
(root/'native.json').write_text(json.dumps(r))
'''
def proc(cmd,**kwargs):
    # Regular files instead of PIPE: background native-library workers can inherit
    # standard handles on Windows; their lifetime must not delay parent reads.
    with tempfile.TemporaryFile(dir=ROOT/"tests") as out,tempfile.TemporaryFile(dir=ROOT/"tests") as err:
        c=[str(x) for x in cmd]
        p=subprocess.run(c,check=False,stdout=out,stderr=err,stdin=subprocess.DEVNULL,timeout=90,**kwargs)
        out.seek(0);err.seek(0);p.stdout=out.read();p.stderr=err.read()
        if p.returncode:raise RuntimeError(f"{c[0]} returned {p.returncode}: {p.stderr.decode(errors='replace')[-1000:]}")
        return p
def main():
    report={"scope":"native encode/reopen and independent decode; not pure Rust or pixel parity"}
    with tempfile.TemporaryDirectory(dir=ROOT/"tests",prefix="codex_runtime_codecs_") as d:
        d=Path(d);probe=d/"codex_probe.py";probe.write_text(script,encoding="utf-8")
        args=[str(BLENDER),"--background","--factory-startup","--python-exit-code","1","--python",str(probe),"--",str(d)]
        p=proc(args);report.update(json.loads((d/"native.json").read_text()));report["blender_command"]=args
        ff=shutil.which("ffmpeg");fp=shutil.which("ffprobe");report.update(ffmpeg=ff,ffprobe=fp)
        for fmt,ext,codec in FORMATS:
            row=report["formats"][fmt]
            try:
                file=d/("codex_strip."+ext)
                header=file.read_bytes()
                if fmt=="AVIF":
                    size=int.from_bytes(header[:4],"big");assert header[4:8]==b"ftyp" and 16<=size<=len(header)
                    brands=[header[8:12]]+[header[i:i+4] for i in range(16,size,4)]
                    assert b"avif" in brands
                    row["container_signature"]={"type":"ISO-BMFF ftyp","major":brands[0].decode("ascii"),"compatible":[x.decode("ascii") for x in brands[1:]]}
                elif fmt=="JPEG2000":
                    assert header[:12]==bytes.fromhex("0000000c6a5020200d0a870a")
                    row["container_signature"]={"type":"JP2","hex":header[:12].hex()}
                else:
                    assert header[:4]==b"RIFF" and header[8:12]==b"WEBP" and int.from_bytes(header[4:8],"little")==len(header)-8
                    row["container_signature"]={"type":"RIFF/WEBP","declared_bytes":len(header)-8}

                assert row.get("size")==[32,32] and row.get("bytes",0)>0,"native encode/reopen"
                left,right=row["native_samples_linear"];assert left<right,"reloaded pixel contrast"
                meta=[fp,"-v","error","-show_entries","stream=codec_name,width,height,pix_fmt:format=format_name","-of","json",str(file)]
                dec=[ff,"-nostdin","-v","error","-threads","1","-i",str(file),"-frames:v","1","-pix_fmt","gray","-f","rawvideo","pipe:1"]
                row.update(ffprobe_command=meta,ffmpeg_command=dec,metadata=json.loads(proc(meta).stdout))
                stream=row["metadata"]["streams"][0];assert (codec,32,32)==(stream["codec_name"],stream["width"],stream["height"])
                pixels=proc(dec).stdout;assert len(pixels)==32*32
                row["external_samples_u8"]=[pixels[16*32+4],pixels[16*32+28]]
                assert row["external_samples_u8"][1]>row["external_samples_u8"][0],"independent decode contrast"
                row["status"]="PASS"
            except (Exception,) as exc:row.update(status="FAIL",test_error=str(exc))
    report["pass"]=sum(r["status"]=="PASS" for r in report["formats"].values())
    path=ROOT/"mapping/codex_runtime_codecs_parity_report.json"
    path.write_text(json.dumps(report,indent=2),encoding="utf-8")
    print(json.dumps({k:[v["status"],v.get("bytes"),v.get("external_samples_u8"),v.get("error"),v.get("test_error")] for k,v in report["formats"].items()}))
    return report["pass"]==len(FORMATS)
if __name__=="__main__":raise SystemExit(0 if main() else 1)
