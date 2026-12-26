"""Run from the AETHER root after building codex_benchmark in release mode."""
import json, os, subprocess, tempfile, shutil,sys,hashlib
continuation=(sys.argv[1:]==["--continuation"])
if sys.argv[1:] and not continuation:raise SystemExit("use --continuation or no flag")
from pathlib import Path
import psutil

exe = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
shared = exe.parent / "blender.shared"
lib = Path("upstream/blender/lib/windows_x64")
patterns = ["*osl*.dll","*denoise*.dll","*vdb*.dll","*blosc*.dll","*OpenColor*.dll",
            "*avcodec*.dll","*avif*.dll","*webp*.dll","*openjp*.dll","oslc.exe","ffmpeg.exe"]
inventory = {
    "path": {x: shutil.which(x) for x in "cl cmake gcc clang oslc ffmpeg oiiotool".split()},
    "runtime": sorted({str(p) for pattern in patterns for p in exe.parent.rglob(pattern)}),
    "lib_dirs":sorted(p.name for p in lib.iterdir()) if lib.exists() else None,
    "sdk":[str(p) for p in Path("C:/Program Files (x86)/Windows Kits").glob("*/Include/*/um/Windows.h")],
    "msvc":[str(p) for root in ("C:/Program Files","C:/Program Files (x86)") for p in Path(root,"Microsoft Visual Studio").glob("*/*/VC/Tools/MSVC/*/bin/Hostx64/x64/cl.exe")],
}
with tempfile.TemporaryDirectory(dir="tests",prefix="codex_core_") as folder:
    script = Path(folder,"codex_probe.py")
    output = Path(folder,"codex_ref.json").resolve()
    script.write_text("""
import bpy,json,sys
assert bpy.app.version==(5,2,2)
obj=bpy.context.object
obj.location=(.5,-1.,2.)
bpy.context.view_layer.update()
from mathutils import Vector
opts=bpy.app.build_options
result=dict(version=bpy.app.version_string,commit=bpy.app.build_hash.decode(),point=list(obj.matrix_world @ Vector((0,0,0))),
            options={k:getattr(opts,k) for k in dir(opts) if not k.startswith('_') and isinstance(getattr(opts,k),bool)},
            formats=list(bpy.types.ImageFormatSettings.bl_rna.properties['file_format'].enum_items.keys()))
with open(sys.argv[-1],'w') as f:json.dump(result,f)
""", encoding="utf-8")
    subprocess.run([exe,"--background","--factory-startup","--python-exit-code","1","--python",script,"--",output],check=True)
    ref = json.loads(output.read_text())
    assert ref["commit"].startswith("d13f752e3b9c")
    inventory["blender"]=ref
Path("mapping/codex_point_environment_continuation.json" if continuation else "mapping/codex_environment.json").write_text(json.dumps(inventory,indent=2))
rows=[]
for count in (10000,100000,1000000):
    for trial in range(3):
        with subprocess.Popen(["target/codex_core_ui/release/examples/codex_benchmark.exe",str(count)],
                              stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True) as proc:
            try:
                row=json.loads(proc.stdout.readline())
                info=psutil.Process(proc.pid).memory_info()
                row.update(trial=trial,rss=info.rss,peak_rss=info.peak_wset)
            finally:
                proc.stdin.close()
                proc.wait()
        assert proc.returncode==0
        row["error"]=max(abs(a-b) for a,b in zip(row["world_point"],ref["point"],strict=True))
        rows.append(row)
report=dict(reference=ref["version"],workload="10 point meshes, 1 worker, 3 processes per size; RSS bytes",rows=rows,
            tolerance=0,max_error=max(r["error"] for r in rows))
# Preserve the separate faced-surface campaign when rerunning the historical point suite.
if continuation:
    binary=Path("target/codex_core_ui/release/examples/codex_benchmark.exe")
    with binary.open("rb") as f:report["executable_sha256"]=hashlib.file_digest(f,"sha256").hexdigest()
    report["executable_mtime_ns"]=binary.stat().st_mtime_ns
    report["scope_note"]="Re-executed pre-existing release point-cloud benchmark; not the newly compiled world-surface example, not a pre/post optimization comparison."
dest=Path("mapping/codex_point_benchmark_continuation.json" if continuation else "mapping/codex_benchmark_results.json")
if dest.exists():
    previous=json.loads(dest.read_text(encoding="utf-8"))
    if "indexed_surface_benchmark" in previous:
        report["indexed_surface_benchmark"]=previous["indexed_surface_benchmark"]
dest.write_text(json.dumps(report,indent=2),encoding="utf-8")
assert report["max_error"]==0

