"""Blender-only R8 Extrude Mesh reference: mode, field offset, Top and Side domains.
No native R8 support is claimed by this oracle.
"""
import json,copy,tempfile,sys
from pathlib import Path
from codex_common import ROOT,blender
from verify_codex_w2_nodes_r7 import extra,weld_mesh,attr
from verify_codex_w2_nodes import mesh as base_mesh,BODY as shared_body
def cube():
    b= [[-1.,-1.,-1.],[1.,-1.,-1.],[1.,1.,-1.],[-1.,1.,-1.],[-1.,-1.,1.],[1.,-1.,1.],[1.,1.,1.],[-1.,1.,1.]]
    f=[[3,2,1,0],[4,5,6,7],[0,1,5,4],[1,2,6,5],[2,3,7,6],[3,0,4,7]]
    e=sorted({tuple(sorted((p[i],p[(i+1)%len(p)])))for p in f for i in range(len(p))})
    raw=weld_mesh(b,e,f)
    raw['attributes'] += [attr('face_mask','FACE','Bool',[False,True,False,True,False,False]),attr('face_offset','FACE','Vec3',[[0.,0.,.5],[.25,.25,1.],[1.,0.,.25],[0.,1.,.5],[-1.,0.,.75],[0.,-1.,.75]])]
    return raw
def cases():
    out=[]
    base=extra(base_mesh())
    base['attributes'] += [attr('point_scale','POINT','Float',[.25,.5,.75,1.,1.25,1.5,.4]),attr('face_scale','FACE','Float',[.25,.75])]
    def add(name,mode,raw=None,selection=True,offset=None,scale=1.,individual=None,post=None):
        out.append(dict(name=name,node='GeometryNodeExtrudeMesh',mode=mode,mesh=copy.deepcopy(base if raw is None else raw),
            selection=selection,offset=offset,scale=scale,individual=individual,post=post,
            top_domain={'VERTICES':'POINT','EDGES':'EDGE','FACES':'FACE'}[mode],
            side_domain={'VERTICES':'EDGE','EDGES':'FACE','FACES':'FACE'}[mode]))
    for sel in (True,False,'point_mask'):
        add('vertex.constant.'+str(sel),'VERTICES',selection=sel,offset=[.25,-.5,1.],scale=.75)
    add('vertex.normal','VERTICES',selection='point_mask',scale=.5)
    add('vertex.field','VERTICES',selection='point_mask',offset='p_offset',scale='point_scale')
    for sel in (True,False,'edge_mask'):
        add('edge.constant.'+str(sel),'EDGES',selection=sel,offset=[.25,-.5,1.],scale=.75)
    add('edge.field','EDGES',selection='edge_mask',offset='p_offset',scale='edge_val')
    add('edge.normal','EDGES',selection='edge_mask',scale=.3)
    for ind in (True,False):
        for sel in (True,False,'face_mask'):
            add(f'face.constant.{ind}.{sel}','FACES',selection=sel,offset=[.25,-.5,1.],scale=.75,individual=ind)
        add(f'face.normal.{ind}','FACES',selection=True,scale=.35,individual=ind)
        add(f'face.field.{ind}','FACES',selection=True,offset='face_val',scale='face_scale',individual=ind)
    add('vertex.top_offset','VERTICES',selection='point_mask',offset=[.25,-.5,1.],scale=.75,post='top_offset')
    add('face.top_flip','FACES',selection='face_mask',offset=[.25,-.5,1.],scale=.75,individual=False,post='top_flip')
    cub=cube()
    for ind in (True,False):
        for sel in (True,'face_mask'):
            add(f'cube.{ind}.{sel}','FACES',raw=cub,selection=sel,offset=[.25,-.5,1.],scale=.5,individual=ind)
    return out
BODY=shared_body.split("for c in json.loads((D/'cases.json').read_text(encoding='utf8')):")[0]+"""
for c in json.loads((D/'cases.json').read_text(encoding='utf8')):
    obj,m=create(c['mesh'],'source')
    raw=c['mesh']
    if raw.get('faces'):
        uv=m.uv_layers.new(name='ProbeUV')
        for p,row in zip(m.polygons,raw['uvs']):
            for i,v in zip(p.loop_indices,row):uv.data[i].uv=v
        for name in raw['materials']:m.materials.append(bpy.data.materials.new(name))
        for p,i,smooth in zip(m.polygons,raw['face_material'],raw['smooth']):p.material_index=i;p.use_smooth=smooth
    g=bpy.data.node_groups.new('w2_r8_case','GeometryNodeTree')
    for d in ('INPUT','OUTPUT'):g.interface.new_socket(name='Geometry',in_out=d,socket_type='NodeSocketGeometry')
    obj.modifiers.new('probe','NODES').node_group=g
    src=g.nodes.new('NodeGroupInput').outputs[0];dst=g.nodes.new('NodeGroupOutput').inputs[0]
    n=g.nodes.new('GeometryNodeExtrudeMesh');n.mode=c['mode'];g.links.new(src,n.inputs['Mesh'])
    if c['mode']=='FACES':n.inputs['Individual'].default_value=c['individual']
    def field_or_constant(key,v,ty):
        if isinstance(v,str):
            q=g.nodes.new('GeometryNodeInputNamedAttribute');q.data_type=ty;q.inputs['Name'].default_value=v
            l=g.links.new(q.outputs['Attribute'],n.inputs[key]);assert l.is_valid
        elif key=='Offset':
            q=g.nodes.new('FunctionNodeInputVector');q.vector_dimensions=3;q.vector=v
            l=g.links.new(q.outputs[0],n.inputs[key]);assert l.is_valid
        else:n.inputs[key].default_value=v
    field_or_constant('Selection',c['selection'],'BOOLEAN')
    if c['offset']is not None:field_or_constant('Offset',c['offset'],'FLOAT_VECTOR')
    field_or_constant('Offset Scale',c['scale'],'FLOAT')
    last=n.outputs['Mesh']
    if c['post']=='top_offset':
        m2=g.nodes.new('GeometryNodeSetPosition');m2.inputs['Offset'].default_value=[.5,.25,-.125]
        g.links.new(last,m2.inputs['Geometry']);g.links.new(n.outputs['Top'],m2.inputs['Selection']);last=m2.outputs[0]
    elif c['post']=='top_flip':
        m2=g.nodes.new('GeometryNodeFlipFaces')
        g.links.new(last,m2.inputs['Mesh']);g.links.new(n.outputs['Top'],m2.inputs['Selection']);last=m2.outputs[0]
    for label,domain in [('Top',c['top_domain']),('Side',c['side_domain'])]:
        store=g.nodes.new('GeometryNodeStoreNamedAttribute');store.data_type='BOOLEAN';store.domain=domain;store.inputs['Name'].default_value='check_'+label.lower()
        g.links.new(last,store.inputs['Geometry']);g.links.new(n.outputs[label],store.inputs['Value']);last=store.outputs[0]
    g.links.new(last,dst)
    ev=obj.evaluated_get(bpy.context.evaluated_depsgraph_get());a=ev.to_mesh()
    observed=result(a,{x['name']for x in raw['attributes']}|{'check_top','check_side'})
    uv=a.uv_layers.get('ProbeUV')
    observed['uvs']=[[list(uv.data[j].uv)for j in p.loop_indices]for p in a.polygons]if uv is not None else []
    observed['materials']=[p.material_index for p in a.polygons];observed['smooth']=[p.use_smooth for p in a.polygons]
    observed['face_normals']=[list(p.normal)for p in a.polygons]
    out[c['name']]={'source_edges':[list(x.vertices)for x in m.edges],'output':observed}
    ev.to_mesh_clear();bpy.data.objects.remove(obj,do_unlink=True);bpy.data.node_groups.remove(g);bpy.data.meshes.remove(m)
"""
def align_source(c,actual):
    c=copy.deepcopy(c);raw=c['mesh']
    old={tuple(sorted(e)):i for i,e in enumerate(raw['edges'])}
    assert len(old)==len(raw['edges'])==len(actual)
    assert set(old)=={tuple(sorted(e))for e in actual}
    order=[old[tuple(sorted(e))]for e in actual]
    raw['edges']=actual
    for a in raw['attributes']:
        if a['domain']=='EDGE':
            ty,v=next(iter(a['values'].items()));a['values'][ty]=[v[i]for i in order]
    return c
def main():
    import math,hashlib,subprocess
    from verify_codex_w2_nodes import normalize,error
    from codex_common import HASH
    source=cases()
    with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='codex_r8_extrude_')as d:
        d=Path(d);(d/'cases.json').write_text(json.dumps(source),encoding='utf8');o=blender(d,BODY)
    assert o.keys()=={c['name']for c in source}
    if '--oracle-only'in sys.argv:
        print('Blender real ExtrudeMesh graphs',len(o))
        for k,v in o.items():
            a=v['output'];print(k,len(a['verts']),len(a['edges']),len(a['faces']),a['attributes']['check_top'],a['attributes']['check_side'])
        return
    if '--built'not in sys.argv:raise SystemExit('R8 build under token then run --built')
    exe=ROOT/'target/codex_w2_nodes/debug/examples/codex_w2_nodes_r8_extrude.exe'
    tracked=list((ROOT/'crates/aether_nodes/src').rglob('*.rs'))+[ROOT/'crates/aether_nodes/examples/codex_w2_nodes_r8_extrude.rs']
    if not exe.exists()or any(p.stat().st_mtime_ns>exe.stat().st_mtime_ns for p in tracked):raise SystemExit('native binary missing or obsolete')
    aligned=[align_source(c,o[c['name']]['source_edges'])for c in source]
    a=json.loads(subprocess.check_output([exe],input=json.dumps(aligned),encoding='utf8',text=True,cwd=ROOT))
    assert a.keys()==o.keys()
    rows={}
    for c in aligned:
        k=c['name'];bv=normalize(o[k]['output']);av=normalize(a[k]);err=error(av,bv)
        parts={key:error(av.get(key),bv.get(key))for key in bv}if isinstance(av,dict)else{}
        classes=[c['node']]
        if c['post']=='top_offset':classes.append('GeometryNodeSetPosition')
        elif c['post']=='top_flip':classes.append('GeometryNodeFlipFaces')
        rows[k]=dict(bl_idname=c['node'],observed_classes=classes,parameters=c,rust=av,blender=bv,
            components={k:x if math.isfinite(x)else None for k,x in parts.items()},
            max_abs_error=err if math.isfinite(err)else None,tolerance=3e-6,status='EXACT_MATCH'if err==0 else'NUMERICAL_MATCH'if err<=3e-6 else'FAILED',passed=err<=3e-6,
            limits='Actual Geometry Nodes output with captured Top/Side domains and masks, full positions/faces/corner UV/attributes/materials/smooth/face normals. Source edge order aligned before native execution; only undirected edge output rows canonicalized. Post examples use real imported native graph with explicit Top mask list and Blender anonymous Top field; no generic anonymous field identity claim.')
    report=dict(blender='5.2.2 LTS',hash=HASH,native_sha256=hashlib.sha256(exe.read_bytes()).hexdigest(),cases=rows,passed=sum(c['passed']for c in rows.values()),failed=sum(not c['passed']for c in rows.values()))
    (ROOT/'mapping/codex_w2_nodes_r8_extrude_parity_report.json').write_text(json.dumps(report,indent=2,allow_nan=False)+'\n',encoding='utf8')
    print(report['passed'],report['failed'],[(k,v['components'])for k,v in rows.items()if not v['passed']]);sys.exit(bool(report['failed']))
if __name__=='__main__':main()

