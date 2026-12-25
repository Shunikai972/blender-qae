"""Check two independent image bindings and color links against Cycles emission."""
import json
import subprocess
import tempfile
from pathlib import Path
from live_blender import ROOT,live,report

probe = r"""
bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene
sc.render.engine = 'CYCLES'
sc.cycles.samples = 4
sc.cycles.use_denoising = False
sc.render.resolution_x = sc.render.resolution_y = 64
sc.render.resolution_percentage = 100
sc.view_settings.view_transform = 'Raw'
for i, colors in enumerate([[(1,0,0,1)],[(0,1,0,1),(1,1,0,1)]]):
    bpy.ops.mesh.primitive_plane_add(location=(i-0.5,0,0))
    ob=bpy.context.object
    ob.scale.x=0.5
    mat=bpy.data.materials.new("UV")
    mat.use_nodes=True
    ob.data.materials.append(mat)
    tree=mat.node_tree
    tree.nodes.clear()
    tex=tree.nodes.new("ShaderNodeTexImage")
    tex.image=bpy.data.images.new("Color",len(colors),1,alpha=True)
    tex.image.colorspace_settings.name='Non-Color'
    tex.image.pixels[:]=[c for rgba in colors for c in rgba]
    tex.image.pack()
    tex.interpolation='Closest'
    mix=tree.nodes.new("ShaderNodeMixRGB")
    mix.inputs[0].default_value=0.25
    mix.inputs[2].default_value=(0,0,1,1)
    tree.links.new(tex.outputs["Color"],mix.inputs[1])
    emission=tree.nodes.new("ShaderNodeEmission")
    tree.links.new(mix.outputs[0],emission.inputs["Color"])
    out=tree.nodes.new("ShaderNodeOutputMaterial")
    tree.links.new(emission.outputs[0],out.inputs[0])
bpy.ops.object.camera_add(location=(0,0,3))
sc.camera=bpy.context.object
sc.camera.data.sensor_fit="VERTICAL"
sc.camera.data.angle_y=math.radians(40)
sc.render.image_settings.file_format='OPEN_EXR'
sc.render.image_settings.color_depth='32'
sc.render.filepath=r"{file}"
bpy.ops.render.render(write_still=True)
image=bpy.data.images.load(sc.render.filepath)
px=list(image.pixels)
print("RESULT:"+json.dumps([px[(31*64+x)*4:(31*64+x)*4+3] for x in [16,39,54]]))
"""
with tempfile.TemporaryDirectory(dir=ROOT/'tests') as d:
    expected=live(probe.replace("{file}",str(Path(d)/"materials.exr")))
raw=subprocess.check_output(["cargo","run","-p","aether_render","--quiet","--features","vulkan","--example","wave127_materials"],cwd=ROOT)
actual=json.loads(raw)
checks={}
for i,x in enumerate([16,39,54]):
    error=max(abs(a-b) for a,b in zip(actual[i],expected[i],strict=True))
    checks["atlas_pixel_"+str(x)]=(error<=1/255+1e-6,dict(x=x,native=actual[i],cycles=expected[i],error=error))
report(127,checks)
