"""Round-trip AETHER's standalone files in both installed and locally built Blender."""
from pathlib import Path
import tempfile
import subprocess
import live_blender as probe

local = probe.ROOT / "target/blender522/install/blender.exe"
reference = probe.BLENDER
checks = {}
source = """
bpy.ops.wm.open_mainfile(filepath=file,load_ui=False,use_scripts=False)
result = []
for ob in sorted(bpy.context.scene.objects,key=lambda ob:ob.name):
    me=ob.data
    result.append([ob.name,list(ob.location),list(ob.scale),len(me.vertices),
                   len(me.polygons),len(me.uv_layers),sum(f.use_smooth for f in me.polygons)])
print('RESULT:'+json.dumps(result))
"""
with tempfile.TemporaryDirectory(dir=probe.ROOT/"tests") as tmp:
    subprocess.run(["cargo","run","-p","aether_dna","--example","scene84","--quiet","--",tmp],
                   cwd=probe.ROOT,check=True)
    for name in ("scene.blend","packed.blend"):
        script = "file="+repr(str(Path(tmp)/name))+"\n"+source
        expected = probe.live(script)
        try:
            probe.BLENDER=str(local)
            actual=probe.live(script)
        finally:
            probe.BLENDER=reference
        ok = (expected==actual and len(actual)==2 and actual[0][0]=="Balle" and
              actual[1]==["Bloc",[2,1,0],[2,1,1],8,6,1,1])
        checks["local_build_"+name]=(ok,{"reference":expected,"local":actual})
probe.report(128,checks)
