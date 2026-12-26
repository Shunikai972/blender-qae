"""Inventory of optional local development libraries. No installation or PATH persistence."""
import json, tempfile, subprocess, os
from pathlib import Path
base=Path('upstream/blender/lib/windows_x64').resolve()
env=dict(os.environ)
env['PATH']=os.pathsep.join([r'C:\Program Files\Blender Foundation\Blender 5.2\blender.shared',str(base/'osl/bin'),env['PATH']])
result={}
for lib in ['osl/bin/oslc.exe','osl/lib/oslexec.lib','openimagedenoise/lib/openimagedenoise.lib','openvdb/lib/openvdb.lib','opencolorio/lib/OpenColorIO.lib','webp/lib/libwebp.lib','openjpeg/lib/openjp2.lib','ffmpeg/lib/avcodec.lib']:
    path=base/lib
    result[lib]=path.stat().st_size if path.is_file() else None
with tempfile.TemporaryDirectory(dir="tests",prefix="codex_osl_") as d:
    src=Path(d)/'codex_check.osl'
    out=src.with_suffix('.oso')
    src.write_text('shader codex_check(output float value_out=0){value_out=1;}')
    run=subprocess.run([base/'osl/bin/oslc.exe','-o',out,src],env=env,timeout=120,capture_output=True,text=True)
    result['oslc']=dict(code=run.returncode,output=run.stdout,errors=run.stderr,bytes=out.stat().st_size if out.exists() else None)
result['ffmpeg']=subprocess.check_output(['ffmpeg','-version'],text=True).splitlines()[0]
result['decoders']=[l for l in subprocess.check_output(['ffmpeg','-hide_banner','-decoders'],text=True).splitlines() if any(k in l for k in ('webp','jpeg2000','libdav1d'))]
Path('mapping/codex_devlibs.json').write_text(json.dumps(result,indent=2))
print(result)
