"""Synthetic BGR24 AVI reference fixture; no private media, no audio stream."""
from pathlib import Path
import struct,json,tempfile,subprocess,sys,os
ROOT=Path(__file__).resolve().parents[2];BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
REV="d13f752e3b9c"
def chunk(tag,b):
    return tag+struct.pack("<I",len(b))+b+(bytes(1) if len(b)%2 else b"")
def listchunk(tag,b):return chunk(b"LIST",tag+b)
def avi(path,width,height,frames=3,rate=24):
    stride=(width*3+3)//4*4;size=stride*height
    chunks=[];rgb=[]
    for f in range(frames):
        top=[[[((x*32+f*20+31*y)%256),((y*63+f*11)%256),((x*19+37*y+f*33)%256)] for x in range(width)] for y in range(height)]
        rgb.append(top);bottom=b"".join(bytes(v for c in row for v in reversed(c))+bytes(stride-width*3) for row in reversed(top))
        chunks.append(chunk(b"00db",bottom))
    avih=struct.pack("<14I",round(1e6/rate),size*rate,0,0,frames,0,1,size,width,height,0,0,0,0)
    strh=struct.pack("<4s4sIHH8I4h",b"vids",b"DIB ",0,0,0,0,1,rate,0,frames,size,0xffffffff,0,0,0,width,height)
    strf=struct.pack("<IiiHHIIiiII",40,width,height,1,24,0,size,0,0,0,0)
    hdrl=listchunk(b"hdrl",chunk(b"avih",avih)+listchunk(b"strl",chunk(b"strh",strh)+chunk(b"strf",strf)))
    path.write_bytes(chunk(b"RIFF",b"AVI "+hdrl+listchunk(b"movi",b"".join(chunks))))
    return rgb
def probe(path,out):
    import bpy
    assert tuple(bpy.app.version)==(5,2,2) and bpy.app.build_hash.decode().startswith(REV)
    sc=bpy.context.scene
    area=next(a for a in bpy.context.screen.areas if a.type=="VIEW_3D");area.type="SEQUENCE_EDITOR"
    area.spaces.active.view_type="SEQUENCER";region=next(r for r in area.regions if r.type=="WINDOW")
    seq=sc.sequence_editor_create()
    # The interactive movie_strip_add operator crashes headless in
    # sequencer_add_generic_exec. Do not repeat that unsafe context. RNA new_movie
    # below is a real decoder/datablock reference, not a proof of macro UI parity.
    m=seq.strips.new_movie("Pattern",str(path),1,1)
    print("MOVIE_INITIAL",m.name,m.type,m.frame_duration,m.fps,m.elements[0].orig_width,m.elements[0].orig_height,m.use_deinterlace)
    sc.render.resolution_x=m.elements[0].orig_width;sc.render.resolution_y=m.elements[0].orig_height;sc.render.resolution_percentage=100
    sc.render.use_sequencer=True;sc.render.image_settings.file_format="PNG"
    sc.view_settings.view_transform="Standard";sc.view_settings.look="None"
    sc.render.fps=24;sc.render.fps_base=1.0;sc.frame_set(1)
    c=seq.strips.new_effect(name="Color",type="COLOR",channel=2,frame_start=1,length=3);c.mute=True;c.select=True;m.select=True
    v=seq.strips.new_movie("Second",str(path),3,1);v.mute=True;v.select=False
    def snap():
        return [(s.name,s.type,s.select,s.use_deinterlace if s.type=="MOVIE" else None) for s in seq.strips]
    before=snap()
    # Pure VSE render bypasses the 3D scene renderer; explicitly no audio.
    def render(tag):
        file=Path(out).with_name(tag+".png")
        sc.render.filepath=str(file)
        bpy.ops.render.render(write_still=True)
        im=bpy.data.images.load(str(file),check_existing=False)
        # Blender readback is float image-space, raw PNG bytes compared externally.
        pixels=list(im.pixels);shape=list(im.size);bpy.data.images.remove(im)
        return dict(file=str(file),shape=shape,pixels=pixels)
    orig=render("original")
    with bpy.context.temp_override(area=area,region=region,sequencer_scene=sc):
        status=bpy.ops.sequencer.deinterlace_selected_movies()
    after=snap();filtered=render("deinterlaced")
    Path(out).write_text(json.dumps(dict(before=before,after=after,status=sorted(status),original=orig,filtered=filtered,
        movie=dict(name=m.name,fps=m.fps,frames=m.frame_duration,width=m.elements[0].orig_width,height=m.elements[0].orig_height))),encoding="utf8")
def main():
    with tempfile.TemporaryDirectory(prefix="w2_movie_probe_",dir=ROOT/"tests") as d:
        d=Path(d);path=d/"Pattern.avi";out=d/"out.json";expected=avi(path,8,8)
        subprocess.run([str(BLENDER),"--background","--factory-startup","--threads","1","--python-exit-code","37","--python",str(Path(__file__).resolve()),"--","probe",str(path),str(out)],check=True,cwd=ROOT,env={**os.environ,"TEMP":str(d),"TMP":str(d)})
        result=json.loads(out.read_text("utf8"))
        print(result["movie"],result["before"],result["after"],result["status"])
        print("Original pixel row bottom",result["original"]["pixels"][:32])
        print("Filtered pixel row bottom",result["filtered"]["pixels"][:32])
        print("Original expected bottom bytes",expected[0][-1])
if __name__=="__main__":
    if "--" in sys.argv and sys.argv[sys.argv.index("--")+1:][:1]==["probe"]:probe(*sys.argv[sys.argv.index("--")+2:])
    else:main()

