"""Numerical GPU comparisons, 25 independent emission materials against Cycles."""
import json
import subprocess
from live_blender import ROOT, live

PROBE = r"""
bpy.ops.wm.read_factory_settings(use_empty=True)
sc=bpy.context.scene
sc.render.engine="CYCLES"
sc.cycles.samples=4
sc.cycles.use_denoising=False
sc.render.resolution_x=sc.render.resolution_y=100
sc.render.resolution_percentage=100
sc.view_settings.view_transform="Raw"
cases=[
 ("ADD",.37,.2),("SUBTRACT",.37,.2),("MULTIPLY",.37,.2),("DIVIDE",.37,.7),("POWER",.37,2.),
 ("MINIMUM",.37,.2),("MAXIMUM",.37,.7),("ARCTAN2",.37,.7),("MODULO",.37,.2),("SNAP",.37,.2),
 ("PINGPONG",.37,.25),("SINE",.37,0),("COSINE",.37,0),("TANGENT",.37,0),("SQRT",.37,0),
 ("ABSOLUTE",-.37,0),("FRACT",1.37,0),("RADIANS",37.,0),("DEGREES",.01,0),("EXPONENT",-1.,0),
 ("DIVIDE",.37,0),("ShaderNodeInvert",),("ShaderNodeGamma",),("ShaderNodeRGBToBW",),("ShaderNodeBrightContrast",)]
out=[]
for i,case in enumerate(cases):
    bpy.ops.mesh.primitive_plane_add(size=.39,location=((i%5-2)*.4,(2-i//5)*.4,0))
    mat=bpy.data.materials.new(str(i))
    mat.use_nodes=True
    bpy.context.object.data.materials.append(mat)
    t=mat.node_tree
    t.nodes.clear()
    if len(case)==3:
        n=t.nodes.new("ShaderNodeMath")
        n.operation=case[0]
        n.inputs[0].default_value=case[1]
        n.inputs[1].default_value=case[2]
    else:
        n=t.nodes.new(case[0])
        n.inputs["Color"].default_value=(.2,.4,.7,1.)
        if i==22:n.inputs["Gamma"].default_value=2.
        if i==24:
            n.inputs["Bright"].default_value=.1
            n.inputs["Contrast"].default_value=.2
    em=t.nodes.new("ShaderNodeEmission")
    sink=t.nodes.new("ShaderNodeOutputMaterial")
    t.links.new(n.outputs[0],em.inputs["Color"])
    t.links.new(em.outputs[0],sink.inputs["Surface"])
bpy.ops.object.camera_add(location=(0,0,3))
sc.camera=bpy.context.object
sc.camera.data.sensor_fit="VERTICAL"
sc.camera.data.angle_y=2*math.atan(1/3)
sc.render.image_settings.file_format='OPEN_EXR'
sc.render.image_settings.color_depth='32'
sc.render.filepath=path
bpy.ops.render.render(write_still=True)
px=list(bpy.data.images.load(path).pixels)
for i,case in enumerate(cases):
    p=4*((89-(i//5)*20)*100+10+(i%5)*20)
    out.append([str(i)+"_"+case[0],px[p:p+3]])
print("RESULT:"+json.dumps(out))
"""


def shader_checks(folder):
    expected=live(f"path={str(folder/'cycles.exr')!r}\n"+PROBE)
    actual=json.loads(subprocess.check_output(
        ["cargo","run","--quiet","-p","aether_render","--features","vulkan","--example","shader129"],cwd=ROOT))
    assert len(actual)==len(expected)==25
    checks={}
    for (name,ref),pixel in zip(expected,actual,strict=True):
        err=max(abs(c/255.-v) for c,v in zip(pixel,ref,strict=True))
        checks["shader_"+name]=(err<=1/255+1e-6,dict(rgb8=pixel,cycles=ref,max_error=err))
    return checks
