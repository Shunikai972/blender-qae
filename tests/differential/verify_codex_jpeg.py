"""Compare the two baseline JPEG decoders on each encoder's output."""
import json, tempfile, subprocess
from pathlib import Path
exe=Path("target/codex_io_dna/codex_jpeg.exe")
blender=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
with tempfile.TemporaryDirectory(dir="tests",prefix="codex_jpeg_") as tmp:
    folder=Path(tmp).resolve()
    subprocess.run([exe,folder],check=True)
    script=folder/"codex_compare.py"
    script.write_text("""
import bpy,sys
from pathlib import Path
assert bpy.app.version==(5,2,2)
folder=Path(sys.argv[-1])
im=bpy.data.images.new("codex_gray",width=23,height=19)
im.colorspace_settings.name="Non-Color"
im.pixels=[v for i in range(23*19) for v in [(i%23+i//23)/40]*3+[1.]]
im.file_format="JPEG"
im.filepath_raw=str(folder/"blender.jpg")
im.save()
for name in ("rust","blender"):
    img=bpy.data.images.load(str(folder/(name+".jpg")),check_existing=False)
    img.colorspace_settings.name="Non-Color"
    assert tuple(img.size)==(23,19)
    p=img.pixels[:]
    (folder/(name+".ref")).write_bytes(bytes(round(255*p[4*(y*23+x)+c]) for y in reversed(range(19)) for x in range(23) for c in range(3)))
""",encoding="utf-8")
    subprocess.run([blender,"--background","--factory-startup","--python-exit-code","1","--python",script,"--",folder],check=True)
    subprocess.run([exe,folder],check=True)
    result=[]
    for name in ("rust","blender"):
        rgb=(folder/(name+".rgb")).read_bytes()
        ref=(folder/(name+".ref")).read_bytes()
        assert len(rgb)==len(ref)==23*19*3
        error=max(abs(a-b) for a,b in zip(rgb,ref))
        # IDCT rounding can differ by one per component, plus YCbCr conversion.
        limit=3 if name=="rust" else 1
        result.append(dict(encoder=name,error=error,tolerance=limit,status="PASS" if error<=limit else "FAIL"))
    print(result)
    Path("mapping/codex_jpeg_parity_report.json").write_text(json.dumps(result,indent=2))
    assert all(r["status"]=="PASS" for r in result)
