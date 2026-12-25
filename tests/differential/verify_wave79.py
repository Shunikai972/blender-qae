"""Blender import probes for four Rust writers and a Blender-generated EXR."""
import json
import subprocess
import tempfile
from live_blender import ROOT, live, report

with tempfile.TemporaryDirectory(dir=ROOT/'tests') as tmp:
    cmd = ['cargo','run','--quiet','-p','aether_io','--example','wave79','--',tmp]
    subprocess.run(cmd, check=True, cwd=ROOT)
    res = live(f"base={tmp!r}\nexr={str(ROOT/'tests/ref_f16_zip_522.exr')!r}\n"+"""
import os
def path(name):
    return os.path.join(base, name)
def clear():
    bpy.ops.wm.read_factory_settings(use_empty=True)
def meshes():
    return sorted((o for o in bpy.context.scene.objects if o.type=='MESH'), key=lambda o:o.name)
clear()
bpy.ops.wm.usd_import(filepath=path('scene.usdc'))
usd=[[o.name,len(o.data.vertices),[sum((o.matrix_world @ v.co)[k] for v in o.data.vertices)/len(o.data.vertices) for k in range(3)],list(o.dimensions)] for o in meshes()]
clear()
bpy.ops.import_scene.fbx(filepath=path('bone.fbx'))
rig=next(o for o in bpy.context.scene.objects if o.type=='ARMATURE')
poses=[]
for frame in (1,13,25):
    bpy.context.scene.frame_set(frame)
    bone=rig.evaluated_get(bpy.context.evaluated_depsgraph_get()).pose.bones['Root']
    poses.append([*bone.location,*map(math.degrees,bone.matrix_basis.to_euler())])
clear()
bpy.ops.wm.alembic_import(filepath=path('pair.abc'),as_background_job=False)
abc=[]
for o in meshes():
    m=o.data
    abc.append([o.name,len(m.vertices),len(m.polygons),min(v.co.z for v in m.vertices),
                list(m.uv_layers.active.data[0].uv), list(m.corner_normals[0].vector),m.has_custom_normals])
clear()
bpy.ops.object.volume_import(filepath=path('tiles.vdb'))
vol=bpy.context.selected_objects[0]
obj=bpy.data.objects.new('surface',bpy.data.meshes.new('surface'))
bpy.context.scene.collection.objects.link(obj)
mod=obj.modifiers.new('Surface','VOLUME_TO_MESH')
mod.object=vol
mod.grid_name='density'
mod.threshold=0.5
ev=obj.evaluated_get(bpy.context.evaluated_depsgraph_get())
m=ev.to_mesh()
xs=[v.co.x for v in m.vertices]
vdb=[len(xs),len(m.polygons),min(xs),max(xs),sum(x>64 for x in xs)]
ev.to_mesh_clear()
im=bpy.data.images.new('zip',width=32,height=19,alpha=True,float_buffer=True)
im.alpha_mode='PREMUL'
im.pixels=[v for y in range(19) for x in range(32) for v in (x/32,y/32,1.5,0.5)]
sc=bpy.context.scene
s=sc.render.image_settings
s.file_format='OPEN_EXR'
s.color_mode='RGBA'
s.color_depth='16'
s.exr_codec='ZIP'
im.save_render(exr,scene=sc)
print('RESULT:'+json.dumps([usd,poses,abc,vdb]))
""")
    w,h,pixels=json.loads(subprocess.check_output(cmd+['read'],cwd=ROOT))

usd,poses,abc,vdb=res
def close(a,b,tol=0.001):
    return len(a)==len(b) and all(abs(x-y)<tol for x,y in zip(a,b))
err=max(abs(v-u) for i,p in enumerate(pixels) for v,u in zip(p,[i%32/32,i//32/32,1.5,0.5]))
raw=(ROOT/'tests/ref_f16_zip_522.exr').read_bytes()
report(79,{
    'usdc_lz4_scene':(len(usd)==2 and all(r[1]==8 and close(r[2],loc) and close(r[3],dims)
        for r,loc,dims in zip(usd,[[-2,0,0],[3,1,0]],[[2,2,2],[4,2,1]])),usd),
    'fbx_limb_pose':(all(close(p,[i,0,0,0,0,30*i]) for i,p in enumerate(poses)),poses),
    'ogawa_static_uv_normals':(len(abc)==2 and all(r[1:3]==[8,6] and abs(r[3]-z)<1e-5 and
        close(r[4],[0.125+i*0.25,0.75]) and close(r[5],[0.6,0,0.8]) and r[6]
        for i,(r,z) in enumerate(zip(abc,[2,3.5]))),abc),
    'openvdb_two_tiles':(vdb[1]>0 and vdb[0]==2*vdb[4] and abs(vdb[2])<2 and abs(vdb[3]-136)<2,vdb),
    'exr_rgba_half_zip':([w,h]==[32,19] and len(pixels)==608 and err<0.001 and
        b'compression\x00compression\x00\x01\x00\x00\x00\x03' in raw and len(raw)<608*8,[w,h,err,len(raw)])
})
