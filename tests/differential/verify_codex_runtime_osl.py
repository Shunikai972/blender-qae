"""Native OSL shader execution (not a Rust shader engine)."""
from pathlib import Path
import tempfile,subprocess,os,json
ROOT=Path(__file__).resolve().parents[2]
BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
ORACLE="""
import sys,json,bpy,numpy as np
from pathlib import Path
from cycles import osl
root=Path(sys.argv[-1]);s=bpy.context.scene
assert bpy.app.version==(5,2,2) and bpy.app.build_hash.decode()=='d13f752e3b9c'
s.render.engine='CYCLES';s.cycles.device='CPU';s.cycles.shading_system=True
s.cycles.samples=1;s.cycles.use_denoising=False;s.render.threads_mode='FIXED';s.render.threads=1
s.render.film_transparent=False;s.render.resolution_x=s.render.resolution_y=8;s.render.resolution_percentage=100
s.render.image_settings.file_format='OPEN_EXR';s.render.image_settings.color_depth='32';s.view_settings.view_transform='Raw'
for obj in s.objects:
    if obj!=s.camera:obj.hide_render=True
world=s.world;nt=world.node_tree;nt.nodes.clear()
out=nt.nodes.new('ShaderNodeOutputWorld');bg=nt.nodes.new('ShaderNodeBackground');node=nt.nodes.new('ShaderNodeScript')
src=bpy.data.texts.new('codex_shading.osl')
src.write('shader codex_shading(float gain=1, output color result_color=0) { result_color=color(gain,gain*0.5,gain*0.25); }')
node.mode='INTERNAL';node.script=src;msgs=[];osl.update_script_node(node,lambda level,text:msgs.append([sorted(level),text]))
assert node.bytecode and node.outputs.get('result_color') is not None, msgs
nt.links.new(node.outputs['result_color'],bg.inputs['Color']);nt.links.new(bg.outputs['Background'],out.inputs['Surface'])
bg.inputs['Strength'].default_value=1
samples=[]
for i,gain in enumerate([.25,.5]):
    node.inputs['gain'].default_value=gain
    evidence=root/('gain_%d.exr'%i);s.render.filepath=str(evidence);bpy.ops.render.render(write_still=True)
    im=bpy.data.images.load(str(evidence),check_existing=False)
    try:
        v=np.empty(8*8*4,dtype=np.float32);im.pixels.foreach_get(v)
        ref=np.array([gain,gain/2,gain/4]);rgb=v.reshape(8,8,4)[:,:,:3]
        err=float(np.abs(rgb-ref).max()); samples.append(dict(gain=gain,expected=ref.tolist(),observed=rgb[4,4].tolist(),max_error=err))
    finally:bpy.data.images.remove(im)
(root/'result.json').write_text(json.dumps({'version':bpy.app.version_string,'build_hash':bpy.app.build_hash.decode(),'device':'CPU','shading_system':s.cycles.shading_system,'bytecode_characters':len(node.bytecode),'compiler_messages':msgs,'samples':samples}))
"""
report={"scope":"actual Blender Cycles ShaderNodeScript world shader, CPU, all 64 RGB pixels at each of two gains, not a pure Rust OSL host","max_tolerance":1e-6}
out=ROOT/"mapping/codex_runtime_osl_parity_report.json"
try:
    with tempfile.TemporaryDirectory(dir=ROOT/"tests",prefix="codex_runtime_osl_") as folder:
        d=Path(folder);source=d/"codex_reference.py";source.write_text(ORACLE,encoding="utf-8")
        cmd=[str(BLENDER),"--background","--factory-startup","--python-exit-code","1","--python",str(source),"--",str(d)]
        env=os.environ.copy();env.update(OMP_NUM_THREADS="1",OPENBLAS_NUM_THREADS="1",TMP=folder,TEMP=folder)
        run=subprocess.run(cmd,cwd=ROOT,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,errors="replace",timeout=240)
        report.update(command=cmd,exit_code=run.returncode,output_tail=run.stdout[-4500:])
        if run.returncode:raise RuntimeError("Blender render failed")
        report.update(json.loads((d/"result.json").read_text()))
        if not all(s["max_error"]<=report["max_tolerance"] for s in report["samples"]):raise AssertionError("RGB mismatch")
        report["status"]="PASS"
except Exception as exc:
    report.update(status="FAIL",error=str(exc));raise
finally:
    out.write_text(json.dumps(report,indent=2),encoding="utf-8")
    print(json.dumps(report,ensure_ascii=True),flush=True)
