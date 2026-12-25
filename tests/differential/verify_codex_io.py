"""Native archives opened in factory Blender, OpenVDB produced in Blender."""
from codex_common import ROOT, blender, native, check, finish
from pathlib import Path
import tempfile
VDB="""
import openvdb as v
for grid in v.readAll(str(D.parent/'ref_smoke_522.vdb'))[0]:
    if grid.name in ('density','velocity'):
        acc=grid.getAccessor()
        out['smoke_'+grid.name]=[acc.getValue((x,y,z)) for z in range(8) for y in range(8) for x in range(8)]
a=v.FloatGrid(0.125)
a.name="density"
b=v.Vec3SGrid((1.,2.,3.))
b.name="velocity"
for g,x in [(a,2.5),(b,(3.,-4.,5.))]:
    for p in [(1,2,3),(-1,-1,-1),(1000000,2,3)]:g.getAccessor().setValueOn(p,x)
    g.fill((16,16,16),(23,23,23),x,True)
    g.fill((4096,4096,4096),(8191,8191,8191),x,True)
    g.prune(0. if g is a else (0.,0.,0.))
v.write(str(D/'grid.vdb'),grids=[a,b])
for g in v.readAll(str(D/'grid.vdb'))[0]:
    out[g.name]=[g.getAccessor().probeValue(p) for p in [(0,0,0),(1,2,3),(-1,-1,-1),(1000000,2,3),(16,18,18),(4096,4096,4096)]]
"""
IMPORT="""
def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)
def evaluated(o,i):
    bpy.context.scene.frame_set(i)
    return o.evaluated_get(bpy.context.evaluated_depsgraph_get())
for name in ['panel','curves','points']:
    reset()
    bpy.ops.wm.alembic_import(filepath=str(D/(name+'.abc')),as_background_job=False)
    obj=next(o for o in bpy.context.scene.objects if o.type!='EMPTY')
    if name=='panel':
        m=evaluated(obj,1).data
        out['abc_uv']={u.name:[list(e.uv) for e in u.data] for u in m.uv_layers}
        color=m.color_attributes.get('Tint')
        out['abc_color']=[list(e.color) for e in color.data] if color else None
    else:
        samples=[]
        for i in [1,2]:
            m=evaluated(obj,i).data
            if obj.type=='CURVE':
                samples.append([[list(p.co[:3]) for s in m.splines for p in s.points],[len(s.points) for s in m.splines]])
            elif obj.type=='CURVES':
                samples.append([[list(p.position) for p in m.points],[len(c.points) for c in m.curves]])
            elif obj.type=='POINTCLOUD':
                samples.append([list(p.co) for p in m.points])
            else:
                samples.append([list(p.co) for p in m.vertices])
        out[name]=samples
for fmt in ['fbx','usd','axes','offset']:
    reset()
    if fmt=='usd':
        bpy.ops.wm.usd_import(filepath=str(D/'rig.usda'))
    else:
        bpy.ops.wm.fbx_import(filepath=str(D/('rig.fbx' if fmt=='fbx' else fmt+'.fbx')))
    obj=next(o for o in bpy.context.scene.objects if o.type=='MESH')
    rig=next(o for o in bpy.context.scene.objects if o.type=='ARMATURE')
    if fmt=='axes':
        r=evaluated(rig,1)
        out['fbx_axes']=list(r.pose.bones['Root'].matrix.to_3x3().col[0])
        continue
    if fmt=='offset':
        assert not rig.data.bones['Tip'].use_connect
        tr=[]
        for frame in [1,3]:
            r=evaluated(rig,frame)
            root,tip=[r.pose.bones[k].matrix for k in ('Root','Tip')]
            tr.append([list(root.translation),list((root.inverted()@tip).translation)])
        out['fbx_animation']=tr
        continue
    out[fmt+'_hierarchy']={b.name:b.parent.name if b.parent else None for b in rig.data.bones}
    out[fmt+'_materials']=[obj.data.materials[f.material_index].name for f in obj.data.polygons] if obj.data.materials else None
    out[fmt+'_skin']=[[(obj.vertex_groups[i.group].name,i.weight) for i in v.groups if i.weight>0] for v in obj.data.vertices]
    out[fmt+'_skin']=[x[0] if len(x)==1 else x for x in out[fmt+'_skin']]
    keys=obj.data.shape_keys
    shape=keys.key_blocks.get('Lift') if keys else None
    out[fmt+'_shape']=[list(p.co-q.co) for p,q in zip(shape.data,keys.key_blocks[0].data)] if shape else None
    tr=[]
    channels=[]
    for frame in [1,3]:
        r=evaluated(rig,frame)
        root,tip=[r.pose.bones[k].matrix for k in ('Root','Tip')]
        if fmt=='fbx':
            assert rig.data.bones['Tip'].use_connect
            local=r.data.bones['Root'].matrix_local.inverted()@r.data.bones['Tip'].matrix_local
            channels.append([list(root.translation),list(local@r.pose.bones['Tip'].location)])
        tr.append([list(root.translation),list((root.inverted()@tip).translation)])
    if fmt=='fbx':
        out['fbx_connected_pose']=tr
        out['fbx_connected_channels']=channels
    else: out['usd_animation']=tr
"""
with tempfile.TemporaryDirectory(dir=ROOT/'tests') as tmp:
    d=Path(tmp)
    ref=blender(d,VDB)
    ref['density']=[[[x],active] for x,active in ref['density']]
    rust=native("io","io",d)
    ref.update(blender(d,IMPORT))
    assert rust.keys()==ref.keys()
    finish("io",{k:check(rust[k],v) for k,v in ref.items()})
