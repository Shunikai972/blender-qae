"""Pinned actual image Editor PNG lifecycle. Synthetic authored RGB/RGBA.
Compare native file images against the actual Blender editor."""
from pathlib import Path
import tempfile,json,subprocess,sys,hashlib,os,zlib,struct,binascii,math
ROOT=Path(__file__).resolve().parents[2];BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
REV="d13f752e3b9c";BIN=ROOT/"target/codex_w2_operators/debug/examples/codex_w2_operators.exe";REPORT=ROOT/"mapping/codex_w2_r11_image_media_parity_report.json"
def png(path,w,h,channels,seed,level=6):
    top=[];prev=[0]*(w*channels);raw=b""
    def paeth(a,b,c):
        p=a+b-c;pa,pb,pc=abs(p-a),abs(p-b),abs(p-c)
        return a if pa<=pb and pa<=pc else b if pb<=pc else c
    for y in range(h):
        row=[]
        for x in range(w):
            colors=[(x*33+y*65+seed)%256,(x*77+y*17+2*seed)%256,(x*11+y*83+3*seed)%256]
            if channels==4:colors.append((73+x*19+y*23+seed)%256)
            row.extend(colors)
        mode=y%5;vals=[]
        for j,v in enumerate(row):
            a=row[j-channels] if j>=channels else 0;b=prev[j];c=prev[j-channels] if j>=channels else 0
            pred=[0,a,b,(a+b)//2,paeth(a,b,c)][mode]
            vals.append((v-pred)%256)
        raw+=bytes([mode,*vals]);top.append(row);prev=row
    def chunk(t,v):return struct.pack(">I",len(v))+t+v+struct.pack(">I",binascii.crc32(t+v)&0xffffffff)
    z=zlib.compress(raw,level);i=max(1,len(z)//2)
    path.write_bytes(b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",w,h,8,2 if channels==3 else 6,0,0,0))+
        chunk(b"IDAT",z[:i])+chunk(b"IDAT",z[i:])+chunk(b"IEND",b""))
    bottom=[]
    for row in reversed(top):
        for i in range(0,len(row),channels):bottom.extend(row[i:i+channels]+([255] if channels==3 else []))
    return bottom

def fixtures(d):
    (d/"sub").mkdir()
    specs=[("Alpha.png",3,5,4,11,6),("Beta.png",4,5,3,7,9),("Reload.png",5,5,4,99,0),("Replace.png",2,5,4,63,6),
        ("Gamma.png",3,5,3,44,1),("sub/Alpha.png",4,5,4,33,6)]
    raw={}
    for name,w,h,c,seed,level in specs:raw[name]=png(d/name,w,h,c,seed,level)
    return raw

def probe(d,out):
    import bpy
    bpy.context.scene.cycles.use_adaptive_sampling=False
    d=Path(d);assert tuple(bpy.app.version)==(5,2,2) and bpy.app.build_hash.decode().startswith(REV)
    area=next(a for a in bpy.context.screen.areas if a.type=="VIEW_3D");area.type="IMAGE_EDITOR"
    region=next(r for r in area.regions if r.type=="WINDOW");space=area.spaces.active
    def snap():
        rows=[]
        for i in bpy.data.images:
            if i.source!="FILE":continue
            pixels=[round(v*255) for v in i.pixels]
            rows.append(dict(name=i.name,basename=Path(i.filepath).name,size=list(i.size),source=i.source,
                open_references=i.users,pixels=pixels))
        return dict(active=space.image.name if space.image else None,images=sorted(rows,key=lambda a:a["name"]))
    def identities():return {i.name:i.as_pointer() for i in bpy.data.images if i.source=="FILE"}
    rows=[]
    def step(cid,op,fn):
        before=snap();ids=identities();r=fn();after=snap();ids2=identities()
        retained=all(ids[n]==ids2[n] for n in ids.keys()&ids2.keys())
        rows.append(dict(id=cid,functionality=op,status=sorted(r),before=before,after=after,retained_identity=retained))
    with bpy.context.temp_override(area=area,region=region):
        p=dict(directory=str(d)+os.sep,files=[{"name":"Alpha.png"},{"name":"Beta.png"}],relative_path=False,use_sequence_detection=False,use_udim_detection=False)
        step("multi_open","image.open_images",lambda:bpy.ops.image.open_images(**p))
        step("multi_reopen","image.open_images",lambda:bpy.ops.image.open_images(**p))
        assert space.image.name=="Beta.png"
        (d/"Beta.png").write_bytes((d/"Reload.png").read_bytes()) # own isolated fixture
        step("reload","image.reload",lambda:bpy.ops.image.reload())
        step("replace","image.replace",lambda:bpy.ops.image.replace(filepath=str(d/"Replace.png"),relative_path=False))
        step("single_open","image.open",lambda:bpy.ops.image.open(filepath=str(d/"Gamma.png"),relative_path=False,use_sequence_detection=False,use_udim_detecting=False))
        step("duplicate_basename","image.open_images",lambda:bpy.ops.image.open_images(directory=str(d/"sub")+os.sep,files=[{"name":"Alpha.png"}],
            relative_path=False,use_sequence_detection=False,use_udim_detection=False))
        step("empty_batch","image.open_images",lambda:bpy.ops.image.open_images(directory=str(d)+os.sep,files=[],
            relative_path=False,use_sequence_detection=False,use_udim_detection=False))
    Path(out).write_text(json.dumps(dict(blender=bpy.app.version_string,hash=bpy.app.build_hash.decode(),cases=rows)),encoding="utf8")

def main():
    with tempfile.TemporaryDirectory(prefix="w2_png_image_oracle_",dir=ROOT/"tests") as d:
        d=Path(d);raw=fixtures(d);out=d/"out.json";files={n:list((d/n).read_bytes()) for n in raw}
        probe_file=Path(d)/"oracle.py";probe_file.write_bytes(Path(__file__).read_bytes())
        subprocess.run([str(BLENDER),"--background","--factory-startup","--threads","1","--python-exit-code","1","--python",
            str(probe_file),"--","probe",str(d),str(out)],cwd=ROOT,env={**os.environ,"TEMP":str(d),"TMP":str(d)},check=True)
        ref=json.loads(out.read_text("utf8"))
        # Verify full authored pixels against reference actual Image.pixels.
        for c in ref["cases"]:
            for row in c["after"]["images"]:
                k="sub/Alpha.png" if row["name"]=="Alpha.png.001" else ("Reload.png" if row["name"]=="Beta.png" and row["size"]==[5,5] else row["basename"])
                assert row["pixels"]==raw[k],(c["id"],row["name"])
        if "--reference-only" in sys.argv:
            for c in ref["cases"]:print(c["id"],c["status"],c["after"]["active"],[(v["name"],v["open_references"],v["size"]) for v in c["after"]["images"]])
            return 0
        cmd=[str(BIN)] if "--existing-binary" in sys.argv else ["cargo","run","--locked","--offline","--quiet","--profile","test","--target-dir","target/codex_w2_operators","-p","aether_mcp","--example","codex_w2_operators"]
        prod=subprocess.run(cmd,cwd=ROOT,input=json.dumps({"image_media_fixture":files}),capture_output=True,text=True,check=True)
        native=json.loads(prod.stdout)
    assert len(ref["cases"])==len(native["cases"]);result=[]
    for b,r in zip(ref["cases"],native["cases"]):
        assert b["id"]==r["id"]
        ok=b["before"]==r["before"] and b["after"]==r["after"] and r["status"] in b["status"] and b["retained_identity"] and r["retained_identity"] and r["undo"] and r["redo"]
        result.append(dict(id=b["id"],functionality=b["functionality"],status="EXACT_MATCH" if ok else "FAILED",
            blender=b,rust=r,max_abs_error=0 if ok else None,tolerance=0,
            limits="Actual PNG file image lifecycle, RGB/RGBA8 uncompressed float-normalized byte pixels, noninterlaced, independent standalone files; session file open references not whole Blender ID users; no disk writes or color-managed renderer"))
    failed=sum(c["status"]=="FAILED" for c in result)
    sha=hashlib.sha256(BIN.read_bytes()).hexdigest()
    REPORT.write_text(json.dumps(dict(blender=ref["blender"],hash=ref["hash"],passed=len(result)-failed,failed=failed,native_binary_sha256=sha,cases=result,native_gates=native["gates"]),indent=2)+"\n",encoding="utf8")
    print("Image lifecycle",len(result)-failed,"pass",failed,"fail");return int(bool(failed) or not all(native["gates"].values()))
if __name__=="__main__":
    if "--" in sys.argv and sys.argv[sys.argv.index("--")+1:][:1]==["probe"]:probe(*sys.argv[sys.argv.index("--")+2:])
    else:sys.exit(main())
