"""Native environment probe only: force a CPU OIDN render and compare raw buffers.
No Rust denoiser claim, quality threshold, downloads, or permanent Blender scene.
"""
from pathlib import Path
import tempfile,subprocess,os,json
ROOT=Path(__file__).resolve().parents[2]
BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
ORACLE="""
import bpy,sys,json
from pathlib import Path
import numpy as np
root=Path(sys.argv[-1]);s=bpy.context.scene
assert bpy.app.version==(5,2,2) and bpy.app.build_hash.decode()=='d13f752e3b9c'
s.render.engine='CYCLES';s.cycles.device='CPU';s.cycles.samples=2;s.cycles.seed=23
s.cycles.use_adaptive_sampling=False
s.cycles.denoiser='OPENIMAGEDENOISE'
s.cycles.denoising_use_gpu=False
s.render.threads_mode='FIXED';s.render.threads=1
s.render.resolution_x=s.render.resolution_y=64;s.render.resolution_percentage=100
s.render.image_settings.file_format='OPEN_EXR';s.render.image_settings.color_depth='32'
s.view_settings.view_transform='Raw'
bpy.ops.mesh.primitive_plane_add(size=200,location=(0,0,-1.01))
a=[]
for enabled in (False,True):
    s.cycles.use_denoising=enabled
    path=root/('denoised.exr' if enabled else 'raw.exr');s.render.filepath=str(path)
    bpy.ops.render.render(write_still=True)
    im=bpy.data.images.load(str(path),check_existing=False)
    try:
        assert list(im.size)==[64,64]
        v=np.empty(64*64*4,dtype=np.float32);im.pixels.foreach_get(v)
        a.append(v.reshape(64,64,4)[:,:,:3].copy())
    finally:bpy.data.images.remove(im)
m=float(np.abs(a[0]-a[1]).max())
changed=int(np.any(a[0]!=a[1],axis=2).sum())
assert np.isfinite(a[0]).all() and np.isfinite(a[1]).all() and changed>0 and m>0
result={'version':bpy.app.version_string,'build_hash':bpy.app.build_hash.decode(),'engine':s.render.engine,'device':s.cycles.device,
    'denoiser':s.cycles.denoiser,'gpu_denoising':s.cycles.denoising_use_gpu,'samples':s.cycles.samples,'width':64,'height':64,
    'changed_pixels':changed,'max_raw_difference':m,'finite_rgb':True}
(root/'result.json').write_text(json.dumps(result))
"""
report={"scope":"Blender Cycles CPU runtime, explicit OPENIMAGEDENOISE filter vs the same unfiltered render; no pure Rust or quality-equivalence claim"}
out=ROOT/"mapping/codex_runtime_oidn_parity_report.json"
try:
    with tempfile.TemporaryDirectory(dir=ROOT/"tests",prefix="codex_runtime_oidn_") as folder:
        d=Path(folder);source=d/"codex_reference.py";source.write_text(ORACLE,encoding="utf-8")
        cmd=[str(BLENDER),"--background","--factory-startup","--python-exit-code","1","--python",str(source),"--",str(d)]
        env=os.environ.copy();env.update(OMP_NUM_THREADS="1",OPENBLAS_NUM_THREADS="1",TMP=folder,TEMP=folder)
        run=subprocess.run(cmd,cwd=ROOT,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,errors="replace",timeout=240)
        report.update(command=cmd,exit_code=run.returncode,output_tail=run.stdout[-4500:])
        if run.returncode:raise RuntimeError("Blender render failed")
        report.update(json.loads((d/"result.json").read_text()),status="PASS")
except Exception as exc:
    report.update(status="FAIL",error=str(exc));raise
finally:
    out.write_text(json.dumps(report,indent=2),encoding="utf-8")
    print(json.dumps(report,ensure_ascii=True),flush=True)
