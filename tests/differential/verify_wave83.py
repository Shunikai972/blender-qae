"""Cross-check Rust scene formats and a Vulkan compute dispatch against Blender."""
import json
import os
import subprocess
import tempfile
from pathlib import Path
from live_blender import ROOT, live, report

os.environ['PATH'] += os.pathsep + r'D:\msys64\ucrt64\bin'
checks = {}
with tempfile.TemporaryDirectory(dir=ROOT/'tests') as tmp:
    cmd = ['cargo','run','--quiet','-p','aether_cli','--example','wave83','--features','vulkan','--',tmp]
    rust = json.loads(subprocess.check_output(cmd,cwd=ROOT))
    result = live(f"base={tmp!r}\n"+"""
import os
import mathutils
def path(name):
    return os.path.join(base,name)
def clear():
    bpy.ops.wm.read_factory_settings(use_empty=True)
def get(kind):
    return next(o for o in bpy.context.scene.objects if o.type==kind)
def evaluated(o,frame):
    bpy.context.scene.frame_set(frame)
    return o.evaluated_get(bpy.context.evaluated_depsgraph_get())

clear()
def sample(obj):
    ev=obj.evaluated_get(bpy.context.evaluated_depsgraph_get())
    me=ev.to_mesh()
    points=[list(v.co) for v in me.vertices]
    ev.to_mesh_clear()
    return points
sc=bpy.context.scene
m=bpy.data.meshes.new("Line")
m.from_pydata([(0,0,0),(1,0,0)],[],[])
o=bpy.data.objects.new("Line",m)
sc.collection.objects.link(o)
ng=bpy.data.node_groups.new("Repeat","GeometryNodeTree")
ng.interface.new_socket(name="Geometry",in_out="INPUT",socket_type="NodeSocketGeometry")
ng.interface.new_socket(name="Geometry",in_out="OUTPUT",socket_type="NodeSocketGeometry")
gi=ng.nodes.new("NodeGroupInput")
go=ng.nodes.new("NodeGroupOutput")
a=ng.nodes.new("GeometryNodeRepeatInput")
b=ng.nodes.new("GeometryNodeRepeatOutput")
a.pair_with_output(b)
if not b.repeat_items:
    b.repeat_items.new("GEOMETRY","Geometry")
a.inputs["Iterations"].default_value=4
tr=ng.nodes.new("GeometryNodeTransform")
v=ng.nodes.new("ShaderNodeCombineXYZ")
ng.links.new(a.outputs["Iteration"],v.inputs["X"])
ng.links.new(v.outputs["Vector"],tr.inputs["Translation"])
for start,end in ((gi,a),(a,tr),(tr,b),(b,go)):
    ng.links.new(start.outputs["Geometry"],end.inputs["Geometry"])
o.modifiers.new("Repeat","NODES").node_group=ng

repeated=sample(o)
clear()
bpy.ops.wm.alembic_import(filepath=path("static.abc"),as_background_job=False)
static=get("MESH")
single=[len(static.data.vertices),len(static.data.polygons),min(v.co.z for v in static.data.vertices)]
clear()
bpy.ops.wm.alembic_import(filepath=path("motion.abc"),as_background_job=False)
abc=[]
for ob in sorted([o for o in bpy.context.scene.objects if o.type=='MESH'],key=lambda x:x.name):
    heights=[]
    for frame in [1,2,3]:
        mesh=evaluated(ob,frame).data
        heights.append(min(v.co.z for v in mesh.vertices))
    abc.append([ob.name,heights,list(mesh.uv_layers.active.data[0].uv) if mesh.uv_layers.active else [],list(mesh.corner_normals[0].vector)])
clear()
matrix=mathutils.Matrix(((0,-2,0,1),(1,0,0,-2),(0,0,3,1),(0,0,0,1)))
points=[list(matrix @ mathutils.Vector((i,2,3))) for i in range(129)]
bpy.ops.wm.usd_import(filepath=path("motion.usdc"))
mesh=get('MESH')
motion=[list(evaluated(mesh,i).matrix_world.translation) for i in (1,7,13,25)]
clear()
bpy.ops.import_scene.fbx(filepath=path("compressed.fbx"))
m=get("MESH").data
compressed=[len(m.vertices),len(m.polygons)]
clear()
bpy.ops.import_scene.fbx(filepath=path("rig.fbx"))
rig=get('ARMATURE')
poses=[]
for i in [1,13,25]:
    bones=evaluated(rig,i).pose.bones
    poses.append([*bones['Root'].location,*[math.degrees(bones[b].matrix_basis.to_euler().z) for b in ['Root','Tip']]])
clear()
bpy.ops.object.volume_import(filepath=path('density.vdb'))
vol=get('VOLUME')
obj=bpy.data.objects.new('V2M',bpy.data.meshes.new('Mesh'))
bpy.context.scene.collection.objects.link(obj)
mod=obj.modifiers.new('V2M','VOLUME_TO_MESH')
mod.object=vol
mod.grid_name='density'
mod.threshold=0.5
ev=evaluated(obj,1)
m=ev.to_mesh()
xs=[v.co.x for v in m.vertices]
vdb=[len(xs),len(m.polygons),min(xs,default=0),max(xs,default=0)]
ev.to_mesh_clear()
clear()
samples=[v for y in range(40) for x in range(64) for v in (x/64,y/64,0.25,1)]
im=bpy.data.images.new("Reference",width=64,height=40,float_buffer=True,alpha=True)
im.pixels=samples
scene=bpy.context.scene
settings=scene.render.image_settings
settings.file_format='OPEN_EXR'
settings.color_mode='RGBA'
settings.color_depth='16'
errors=[]
for codec in ('PIZ','DWAA','DWAB'):
    settings.exr_codec=codec
    im.save_render(path("bl"+codec+".exr"),scene=scene)
    img=bpy.data.images.load(path("rs"+codec+".exr"),check_existing=False)
    assert list(img.size)==[64,40]
    errors.append(max(abs(x-y) for x,y in zip(img.pixels,samples)))
print("RESULT:"+json.dumps(dict(compressed=compressed,repeated=repeated,single=single,abc=abc,motion=motion,poses=poses,vdb=vdb,errors=errors,points=points)))
""")
    errors=json.loads(subprocess.check_output(cmd+['read'],cwd=ROOT))
    for i, codec in enumerate(('PIZ','DWAA','DWAB')):
        tol=[0.00001,0.025,0.025][i]
        checks['exr_'+codec]=(max(errors[i],result['errors'][i])<tol,
            dict(blender_read=result['errors'][i],rust_read=errors[i],tolerance=tol))
    original,polys,actual=live("""
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_uv_sphere_add(segments=32,ring_count=16,radius=1.)
o=bpy.context.object
o.data.use_mirror_x=True
positions=[list(v.co) for v in o.data.vertices]
polys=[list(f.vertices) for f in o.data.polygons]
bpy.ops.ed.undo_push()
bpy.ops.object.mode_set(mode='SCULPT')
bpy.ops.brush.asset_activate(asset_library_type='ESSENTIALS',relative_asset_identifier='brushes/essentials_brushes-mesh_sculpt.blend/Brush/Inflate/Deflate')
sc=bpy.context.scene.tool_settings.sculpt
b=sc.brush
b.use_locked_size='SCENE'
b.unprojected_size=0.75
b.strength=0.5
b.use_pressure_strength=False
b.use_pressure_size=False
sc.unified_paint_settings.use_unified_size=False
sc.unified_paint_settings.use_unified_strength=False
b.curve_distance_falloff_preset='LIN'
b.use_frontface=False
area=next(a for a in bpy.context.screen.areas if a.type=='VIEW_3D')
region=next(r for r in area.regions if r.type=='WINDOW')
stroke=[dict(name='stroke',mouse=(300.,300.),mouse_event=(300,300),location=(0.70710678,0.,0.70710678),is_start=True,pressure=1.,time=1.,size=50.,x_tilt=0.,y_tilt=0.)]
with bpy.context.temp_override(area=area,region=region):
 bpy.ops.view3d.view_axis(type='TOP')
 bpy.ops.view3d.view_selected()
 stroke[0]["mouse_event"]=(region.width//2,region.height//2)
 status=bpy.ops.sculpt.brush_stroke(stroke=stroke,override_location=False)
bpy.ops.object.mode_set(mode='OBJECT')
final=[list(v.co) for v in o.data.vertices]

assert "FINISHED" in status
print("RESULT:"+json.dumps([positions,polys,final]))
""")
    (Path(tmp)/"sculpt.json").write_text(json.dumps([original,polys]),encoding='utf8')
    expected=json.loads(subprocess.check_output(cmd+['sculpt'],cwd=ROOT))
    error=max(abs(x-y) for a,b in zip(actual,expected) for x,y in zip(a,b))
    changed=[p for p,q in zip(original,actual) if p!=q]
    checks['sculpt_inflate_sphere_x']=(len(actual)==len(expected)==482 and error<1e-6 and
        any(p[0]<0 for p in changed) and any(p[0]>0 for p in changed),dict(vertices=len(actual),changed=len(changed),max_error=error))
    import struct, zlib
    data=(Path(tmp)/"compressed.fbx").read_bytes()
    pos=data.index(b'Verticesd')+9
    n,enc,length=struct.unpack_from('<III',data,pos)
    checks["fbx_zlib_export"]=(enc==1 and len(zlib.decompress(data[pos+12:pos+12+length]))==n*8 and
        n==3*rust['compressed'][0] and result['compressed']==rust['compressed'] and length<n*8,
        dict(counts=result['compressed'],raw=n*8,compressed=length))
    size=(Path(tmp)/'density.vdb').stat().st_size
    checks['vdb_zip']=(result['vdb']==[772,768,-0.5,135.5] and size<20000,[size,result['vdb']])

def close(a,b):
    return len(a)==len(b) and all(len(p)==len(q) and all(abs(x-y)<1e-4 for x,y in zip(p,q)) for p,q in zip(a,b))
checks["repeat_indexed_body"]=(len(rust['repeated'])==2 and close(rust["repeated"],result["repeated"]) and
    close(result['repeated'],[[6,0,0],[7,0,0]]),dict(rust=rust["repeated"],blender=result["repeated"]))
checks["ogawa_static"]=(result["single"]==[8,6,-1],result["single"])
abc=result['abc']
checks["ogawa_standalone"]=(len(abc)==2 and [r[0] for r in abc]==['Left','Right'] and
    close([r[1] for r in abc],[[-1,0,1],[-1,3,7]]) and all(close(r[2:],[[0.25,0.5],[0.6,0,0.8]]) for r in abc),abc)
checks["vulkan_affine"]=(len(rust['points'])==129 and close(rust["points"],result["points"]),
                          dict(device=rust["gpu"],count=len(rust['points'])))
checks["usdc_xform_samples"]=(close(result["motion"],[[0,0,0],[0.5,1,1.5],[1,2,3],[3,4,5]]),result["motion"])
checks["fbx_multibone"]=(close(result["poses"],[[0,0,0,0,0],[1,2,3,30,-15],[3,4,5,60,-30]]),result["poses"])
edits=[["text.new",{}],["text.insert",{"text":"alpha\ncafé"}],["text.select_word",{}],["text.insert",{"text":"béta"}],["text.line_break",{}],["text.insert",{"text":"gamma"}],["text.move_lines",{"direction":"UP"}],["text.select_all",{}],["text.indent",{}],["text.convert_whitespace",{"type":"TABS"}],["text.convert_whitespace",{"type":"SPACES"}],["text.unindent",{}],["text.comment_toggle",{}],["text.comment_toggle",{}]]
states=json.loads(subprocess.check_output(
    ["cargo","run","--quiet","-p","aether_mcp","--example","wave82","--",json.dumps(edits)],cwd=ROOT))
reference=live(f"ops={edits!r}\n"+"""
area=next(a for a in bpy.context.screen.areas if a.type=='VIEW_3D')
area.type='TEXT_EDITOR'
region=next(r for r in area.regions if r.type=='WINDOW')
states=[]
with bpy.context.temp_override(area=area,region=region):
    for name,args in ops:
        result=getattr(bpy.ops.text,name.split('.')[1])(**args)
        assert 'FINISHED' in result, (name,result)
        states.append(area.spaces.active.text.as_string())
print('RESULT:'+json.dumps(states))
""")
checks["text_multiline"]=(states==reference and len(states)==len(edits),dict(rust=states,blender=reference))
report(83,checks)
