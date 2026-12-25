"""Blender 5.2.2 LTS live probes for signed VDB, time samples and brush dabs."""
from live_blender import live, ROOT, report
from pathlib import Path
import tempfile
import json
import subprocess

checks = {}
def mcp_scene(tmp):
    # Exercise the actual line-delimited transport and compare state to Blender
    # after a rejected edit. All destination files live inside the temporary dir.
    path=str(Path(tmp)/'rpc.blend')
    calls=[
        ("mesh.create",{"name":"Block","location":[1,2,3]}),
        ("mesh.create",{"name":"Other","location":[-2,0,0]}),
        ("operator.execute",{"idname":"mesh.delete","params":{"object":"Block"}}),
        ("operator.execute",{"idname":"wm.save_as_mainfile","params":{"filepath":path,"compress":True}})]
    req=[dict(jsonrpc="2.0",id=0,method="initialize",params={"protocolVersion":"2025-11-25"})]
    req.extend(dict(jsonrpc="2.0",id=i,method="tools/call",params={"name":name,"arguments":args})
               for i,(name,args) in enumerate(calls,1))
    wire=''.join(json.dumps(r)+'\n' for r in req).encode()
    response=subprocess.check_output(['cargo','run','--quiet','--bin','aether','--','mcp-stdio'],
                                     cwd=ROOT,input=wire)
    records={r['id']:r['result'] for r in map(json.loads,response.splitlines())}
    assert records[0]['protocolVersion']=='2025-11-25'
    assert [records[i]['isError'] for i in range(1,5)]==[False,False,True,False]
    output=records[4]['structuredContent']
    assert output['object_count']==2 and output['compressed_zstd']
    objs=live(f"file={path!r}\n"+"""
bpy.ops.wm.open_mainfile(filepath=file,load_ui=False,use_scripts=False)
print('RESULT:'+json.dumps(sorted([[o.name,list(o.location),len(o.data.vertices)] for o in bpy.context.scene.objects])))
""")
    checks['mcp_saved_scene']=(objs==[['Block',[1,2,3],8],['Other',[-2,0,0],8]],objs)

cases, expected = live("""
cases=[]
expected=[]
for brush,c,sym,masked in [
    ('Inflate/Deflate',[0.,0.70710678,0.70710678],[False,True,False],False),
    ('Inflate/Deflate',[0.70710678,0.,0.70710678],[False,False,True],True),
    ('Draw',[0.,0.,0.],[False]*3,True),
    ('Mask',[0.,0.,0.],[False]*3,True)]:
    bpy.ops.wm.read_factory_settings(use_empty=True)
    if brush=='Inflate/Deflate':
        bpy.ops.mesh.primitive_uv_sphere_add(segments=32,ring_count=16,radius=1.)
    else:
        bpy.ops.mesh.primitive_grid_add(x_subdivisions=16,y_subdivisions=16,size=2)
    o=bpy.context.object
    m=o.data
    m.use_mirror_x,m.use_mirror_y,m.use_mirror_z=sym
    positions=[list(v.co) for v in m.vertices]
    polys=[list(f.vertices) for f in m.polygons]
    mask=[(i%5)*0.25 if masked else 0. for i in range(len(positions))]
    attr=m.attributes.new('.sculpt_mask','FLOAT','POINT')
    attr.data.foreach_set("value",mask)
    cases.append([positions,polys,brush,c,sym,mask])
    bpy.ops.ed.undo_push()
    bpy.ops.object.mode_set(mode='SCULPT')
    bpy.ops.brush.asset_activate(asset_library_type='ESSENTIALS',relative_asset_identifier='brushes/essentials_brushes-mesh_sculpt.blend/Brush/'+brush)
    sc=bpy.context.scene.tool_settings.sculpt
    b=sc.brush
    assert b.name==brush, b.name
    b.use_locked_size='SCENE'
    b.unprojected_size=0.75
    b.strength=0.5
    b.use_pressure_strength=False
    b.use_pressure_size=False
    sc.unified_paint_settings.use_unified_size=False
    sc.unified_paint_settings.use_unified_strength=False
    b.curve_distance_falloff_preset='LIN'
    b.use_frontface=False
    cases[-1].append(b.hardness)
    area=next(a for a in bpy.context.screen.areas if a.type=='VIEW_3D')
    region=next(r for r in area.regions if r.type=='WINDOW')
    stroke=[dict(name='stroke',mouse=(300.,300.),mouse_event=(region.width//2,region.height//2),location=c,is_start=True,pressure=1.,time=1.,size=50.,x_tilt=0.,y_tilt=0.)]
    with bpy.context.temp_override(area=area,region=region):
        bpy.ops.view3d.view_axis(type='TOP')
        bpy.ops.view3d.view_selected()
        status=bpy.ops.sculpt.brush_stroke(stroke=stroke,override_location=False)
    assert 'FINISHED' in status
    bpy.ops.object.mode_set(mode='OBJECT')
    expected.append([[list(v.co) for v in o.data.vertices],[d.value for d in o.data.attributes['.sculpt_mask'].data]])
print('RESULT:'+json.dumps([cases,expected]))
""")
with tempfile.TemporaryDirectory(dir=ROOT/'tests') as tmp:
    mcp_scene(tmp)
    (Path(tmp)/'cases.json').write_text(json.dumps(cases),encoding='utf8')
    data=json.loads(subprocess.check_output(['cargo','run','--quiet','-p','aether_cli','--example','wave84','--',tmp],cwd=ROOT))
    for k,name in enumerate(('inflate_y','inflate_z_masked','draw_masked','mask_partial')):
        ref,ms=expected[k]
        pts,mask=data['sculpt'][k]
        assert len(ref)==len(ms)==len(pts)==len(mask)==len(cases[k][0])
        delta=max(abs(x-y) for a,b in zip(ref,pts) for x,y in zip(a,b))
        md=max(abs(x-y) for x,y in zip(ms,mask))
        changed=[p for p,q,a,b in zip(cases[k][0],ref,cases[k][5],ms) if p!=q or a!=b]
        mirrored=k>1 or (any(p[k+1]<0 for p in changed) and any(p[k+1]>0 for p in changed))
        checks[name]=(mirrored and len(changed)>0 and max(md,delta)<1e-6,
                      dict(vertices=len(pts),changed=len(changed),max_position_error=delta,max_mask_error=md))
    trs,abc,vdb,surface=live(f"base={tmp!r}\n"+"""
import os,mathutils
def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)
def obj(t):
    return next(o for o in bpy.context.scene.objects if o.type==t)
def ev(o,f):
    bpy.context.scene.frame_set(f)
    return o.evaluated_get(bpy.context.evaluated_depsgraph_get())
reset()
bpy.ops.wm.usd_import(filepath=os.path.join(base,'trs.usdc'))
o=obj('MESH')
errors=[]
for frame in (1,7,13,19,25):
    x=(frame-1)/24
    euler=mathutils.Euler(tuple(math.radians(a*x) for a in (30,20,90)),'XYZ')
    target=mathutils.Matrix.LocRotScale((2*x,4*x,6*x),euler,(1+x,1+2*x,1+3*x))
    matrix=ev(o,frame).matrix_world
    errors.append(max(abs(a-b) for r,s in zip(matrix,target) for a,b in zip(r,s)))
reset()
bpy.ops.wm.alembic_import(filepath=os.path.join(base,'vary.abc'),as_background_job=False)
o=obj('MESH')
abc=[]
for f in (1,2,3,2,1):
    m=ev(o,f).data
    abc.append([len(m.vertices),len(m.polygons),[list(d.uv) for d in m.uv_layers.active.data] if m.uv_layers.active else []])
reset()
bpy.ops.object.volume_import(filepath=os.path.join(base,'signed.vdb'))
vol=obj('VOLUME')
o=bpy.data.objects.new('V2M',bpy.data.meshes.new('Mesh'))
bpy.context.scene.collection.objects.link(o)
mod=o.modifiers.new('V2M','VOLUME_TO_MESH')
mod.object=vol
mod.grid_name='density'
mod.threshold=0.5
m=ev(o,1).data
vdb=[[min(v.co[k] for v in m.vertices),max(v.co[k] for v in m.vertices)] for k in range(3)]
import bmesh
bm=bmesh.new()
bm.from_mesh(m)
stats=[[len(m.vertices),len(m.polygons)],[v[0] for v in vdb],[v[1] for v in vdb],sum(p.area for p in m.polygons),bm.calc_volume(signed=True)]
bm.free()
print('RESULT:'+json.dumps([errors,abc,vdb,stats]))
""")
    checks['usdc_trs']=(max(trs)<1e-5,dict(matrix_errors=trs))
    checks['ogawa_topology']=([v[:2] for v in abc]==[[8,6],[3,1],[8,6],[3,1],[8,6]], [v[:2] for v in abc])
    checks['ogawa_uv']=(all(uv==[[x/4,j/4] for _ in range(n) for j in range(3 if n==1 else 4)]
                              for (_,n,uv),x in zip(abc,[0,1,2,1,0])),[row[2][:4] for row in abc])
    rust=data['surface']
    checks['volume_surface']=(surface[:3]==rust[:3] and max(abs(x-y) for x,y in zip(surface[3:],rust[3:]))<0.001,
                              dict(blender=surface,rust=rust))
    bounds=[[o,o+n] for o,n in zip(data['origin'],data['size'])]
    checks['openvdb_signed_roots']=(vdb==bounds==[[-8.5,7.5],[-0.5,7.5],[-0.5,7.5]],vdb)
    subprocess.run(['cargo','run','--quiet','-p','aether_dna','--example','scene84','--',tmp],cwd=ROOT,check=True)
    for name in ('scene','packed'):
        file=str(Path(tmp)/(name+'.blend'))
        opened=live(f"file={file!r}\n"+"""
assert 'FINISHED' in bpy.ops.wm.open_mainfile(filepath=file,load_ui=False,use_scripts=False)
def inspect():
    scene=bpy.context.scene
    bpy.context.view_layer.update()
    assert scene.render.fps==30 and len(scene.objects)==2
    cube=scene.objects['Bloc']
    assert list(cube.matrix_world.translation)==[2,1,0]
    assert [list(u.uv) for u in cube.data.uv_layers["UVMap"].data]==[[i/8,j/4] for i in range(6) for j in range(4)]
    assert [f.use_smooth for f in cube.data.polygons]==[False,False,True,False,False,False]
    assert list(cube.scale)==[2,1,1] and cube.rotation_euler.z==0.5
    assert list(scene.objects['Balle'].matrix_world.translation)==[-2,0,1]
    result=[]
    for o in sorted(scene.objects,key=lambda o:o.name):
        assert not o.data.validate()
        result.append([o.name,len(o.data.vertices),len(o.data.polygons)])
    return result
before=inspect()
bpy.context.scene.objects['Bloc'].location.x=3
bpy.context.view_layer.update()
assert bpy.context.scene.objects['Bloc'].matrix_world.translation.x==3
print('RESULT:'+json.dumps(before))
""")
        checks['blend_'+name]=(opened==[['Balle',114,128],['Bloc',8,6]],opened)
edits=[["text.new",{}],["text.insert",{"text":"été\nMonde"}],["text.move",{"type":"FILE_TOP"}],
       ["text.move",{"type":"LINE_END"}],["text.move_select",{"type":"PREVIOUS_CHARACTER"}],
       ["text.move_select",{"type":"PREVIOUS_CHARACTER"}],["text.insert",{"text":"toile"}],
       ["text.move",{"type":"FILE_BOTTOM"}],["text.move",{"type":"LINE_BEGIN"}],
       ["text.move_select",{"type":"NEXT_CHARACTER"}],["text.insert",{"text":"R"}]]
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
checks["text_navigation"]=(states==reference and states[-1]=='étoile\nRonde',dict(rust=states,blender=reference))
report(84,checks)
