"""R9 Blender-only GN mesh primitive reference (Line/Grid/Circle/Cube).
Linked constants exercise runtime values outside UI socket minima.
"""
import json,tempfile,sys
from pathlib import Path
from codex_common import ROOT,blender
def cases():
    r=[]
    def add(name,node,props=None,uv=False,**s):
        r.append(dict(name=name,node='GeometryNode'+node,properties=props or{},uv=uv,sockets=s))
    def I(x):return {'Int':x}
    def F(x):return {'Float':x}
    def V(x):return {'Vec3':x}
    add('line.defaults','MeshLine')
    add('line.offset','MeshLine',{'mode':'OFFSET'},Count=I(5),**{'Start Location':V([1.,-2.,.5]),'Offset':V([.25,.5,-.75])})
    add('line.offset.single','MeshLine',{'mode':'OFFSET'},Count=I(1),**{'Start Location':V([1.,-2.,.5]),'Offset':V([.25,.5,-.75])})
    add('line.zero_count','MeshLine',{'mode':'OFFSET'},Count=I(0))
    add('line.end_total','MeshLine',{'mode':'END_POINTS','count_mode':'TOTAL'},Count=I(4),**{'Start Location':V([1.,2.,3.]),'Offset':V([3.,1.,-2.])})
    add('line.end_single','MeshLine',{'mode':'END_POINTS','count_mode':'TOTAL'},Count=I(1),**{'Start Location':V([1.,2.,3.]),'Offset':V([3.,1.,-2.])})
    add('line.end_resolution','MeshLine',{'mode':'END_POINTS','count_mode':'RESOLUTION'},Resolution=F(.6),**{'Start Location':V([.25,1.,2.]),'Offset':V([2.25,1.,2.])})
    add('line.end_zero_length','MeshLine',{'mode':'END_POINTS','count_mode':'RESOLUTION'},Resolution=F(.25),**{'Start Location':V([1.,2.,3.]),'Offset':V([1.,2.,3.])})
    add('line.resolution_clamp','MeshLine',{'mode':'END_POINTS','count_mode':'RESOLUTION'},Resolution=F(0.),**{'Start Location':V([0.,0.,0.]),'Offset':V([.00031,0.,0.])})
    for label,x,y,sx,sy in [('default',3,3,1.,1.),('rect',4,3,2.5,1.25),('line_y',1,5,4.,2.),('line_x',5,1,2.,4.),('point',1,1,2.,4.),('zero_size',3,2,0.,1.5),('zero_count',0,3,1.,1.)]:
        add('grid.'+label,'MeshGrid',uv=True,**{'Vertices X':I(x),'Vertices Y':I(y),'Size X':F(sx),'Size Y':F(sy)})
    for fill in ('NONE','NGON','TRIANGLE_FAN'):
        for label,n,radius in [('five',5,1.25),('tri',3,.5),('zero',4,0.)]:
            add(f'circle.{fill}.{label}','MeshCircle',{'fill_type':fill},Vertices=I(n),Radius=F(radius))
    add('circle.invalid_count','MeshCircle',{'fill_type':'NGON'},Vertices=I(2),Radius=F(1.))
    for label,x,y,z,size in [('default',2,2,2,[1.,1.,1.]),('subdiv',4,3,2,[2.,3.,1.5]),('asymmetric',2,4,3,[4.,1.25,2.]),('xy',4,3,1,[2.,1.25,3.]),('xz',4,1,3,[2.,1.25,3.]),('yz',1,4,3,[2.,1.25,3.]),('line_x',4,1,1,[2.,1.25,3.]),('line_y',1,4,1,[2.,1.25,3.]),('line_z',1,1,4,[2.,1.25,3.]),('point',1,1,1,[2.,1.25,3.]),('zero_size',3,3,2,[2.,0.,1.]),('zero_count',0,2,2,[2.,1.,3.])]:
        add('cube.'+label,'MeshCube',uv=True,Size=V(size),**{'Vertices X':I(x),'Vertices Y':I(y),'Vertices Z':I(z)})
    return r
BODY="""
for c in json.loads((D/'cases.json').read_text(encoding='utf8')):
    m=bpy.data.meshes.new('source');m.from_pydata([(0,0,0)],[],[])
    obj=bpy.data.objects.new('source',m);bpy.context.scene.collection.objects.link(obj)
    g=bpy.data.node_groups.new('probe','GeometryNodeTree')
    for d in ('INPUT','OUTPUT'):g.interface.new_socket(name='Geometry',in_out=d,socket_type='NodeSocketGeometry')
    obj.modifiers.new('probe','NODES').node_group=g;dst=g.nodes.new('NodeGroupOutput').inputs[0]
    n=g.nodes.new(c['node'])
    for k,v in c['properties'].items():setattr(n,k,v)
    for k,v in c['sockets'].items():
        ty,x=next(iter(v.items()))
        s=next(s for s in n.inputs if s.identifier==k)
        if ty=='Int':
            p=g.nodes.new('FunctionNodeInputInt');p.integer=x;link=g.links.new(p.outputs[0],s);assert link.is_valid
        elif ty=='Float':
            if x==0. and k=='Resolution':
                p=g.nodes.new('ShaderNodeValue');p.outputs[0].default_value=x;g.links.new(p.outputs[0],s)
            else:s.default_value=x
        else:s.default_value=x
    last=n.outputs['Mesh']
    if c['uv']:
        st=g.nodes.new('GeometryNodeStoreNamedAttribute');st.data_type='FLOAT_VECTOR';st.domain='CORNER';st.inputs['Name'].default_value='check_uv'
        g.links.new(last,st.inputs['Geometry']);g.links.new(n.outputs['UV Map'],st.inputs['Value']);last=st.outputs[0]
    g.links.new(last,dst)
    ev=obj.evaluated_get(bpy.context.evaluated_depsgraph_get());a=ev.to_mesh()
    uv=a.attributes.get('check_uv')
    out[c['name']]={'verts':[list(q.co)for q in a.vertices],'edges':[list(e.vertices)for e in a.edges],'faces':[list(f.vertices)for f in a.polygons],
        'face_normals':[list(f.normal)for f in a.polygons],'materials':[f.material_index for f in a.polygons],'smooth':[f.use_smooth for f in a.polygons],
        'uv_domain':uv.domain if uv is not None else None,'uvs':[list(v.vector)for v in uv.data]if uv is not None else []}
    ev.to_mesh_clear();bpy.data.objects.remove(obj,do_unlink=True);bpy.data.node_groups.remove(g);bpy.data.meshes.remove(m)
"""
def main():
    import math,hashlib,subprocess
    from verify_codex_w2_nodes import error
    from codex_common import HASH
    source=cases()
    with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='codex_r9_primitives_')as d:
        d=Path(d);(d/'cases.json').write_text(json.dumps(source),encoding='utf8');o=blender(d,BODY)
    assert o.keys()=={c['name']for c in source}
    if '--oracle-only'in sys.argv:
        print('Blender real primitive graphs',len(o))
        for k,a in o.items():
            print(k,'verts',len(a['verts']),'edges',len(a['edges']),'faces',len(a['faces']),'uv',a['uv_domain'],len(a['uvs']))
            if k.startswith(('line.','grid.line','grid.point','cube.xy','cube.xz','cube.yz')):print('positions',a['verts'][:15])
        return
    if '--built'not in sys.argv:raise SystemExit('R9 build under token then run --built')
    exe=ROOT/'target/codex_w2_nodes/debug/examples/codex_w2_nodes_r9_primitives.exe'
    tracked=list((ROOT/'crates/aether_nodes/src').rglob('*.rs'))+[ROOT/'crates/aether_nodes/examples/codex_w2_nodes_r9_primitives.rs']
    if not exe.exists()or any(p.stat().st_mtime_ns>exe.stat().st_mtime_ns for p in tracked):raise SystemExit('native binary missing or obsolete')
    a=json.loads(subprocess.check_output([exe],input=json.dumps(source),encoding='utf8',text=True,cwd=ROOT))
    assert a.keys()==o.keys()
    def normalize(v,cube):
        if 'edges'not in v:return v
        es=[sorted(e)for e in v['edges']]
        return dict(v,edges=sorted(es)if cube else es)
    rows={}
    for c in source:
        k=c['name'];cube=c['node']=='GeometryNodeMeshCube';av=normalize(a[k],cube);bv=normalize(o[k],cube)
        e=error(av,bv)
        parts={key:error(av.get(key),bv.get(key))for key in bv}if isinstance(av,dict)else{}
        classes=[c['node']]+(['GeometryNodeStoreNamedAttribute']if c['uv']else[])
        rows[k]=dict(bl_idname=c['node'],observed_classes=classes,parameters=c,rust=av,blender=bv,
            components={k:x if math.isfinite(x)else None for k,x in parts.items()},
            max_abs_error=e if math.isfinite(e)else None,tolerance=3e-6,status='EXACT_MATCH'if e==0 else'NUMERICAL_MATCH'if e<=3e-6 else'FAILED',passed=e<=3e-6,
            limits='Actual Geometry Nodes primitive mesh, positions, edge topology, exact face vertex order/winding, corner UV Map captured by Store Named Attribute via true Blender anonymous field and explicit native typed graph list. Undirected endpoints canonicalized, only Cube edge row order normalized (derived edges), other primitives edge order directly compared. Default empty material slot identity and arbitrary field adaptation excluded.')
    report=dict(blender='5.2.2 LTS',hash=HASH,native_sha256=hashlib.sha256(exe.read_bytes()).hexdigest(),cases=rows,passed=sum(c['passed']for c in rows.values()),failed=sum(not c['passed']for c in rows.values()))
    (ROOT/'mapping/codex_w2_nodes_r9_primitives_parity_report.json').write_text(json.dumps(report,indent=2,allow_nan=False)+'\n',encoding='utf8')
    print(report['passed'],report['failed'],[(k,v['components'])for k,v in rows.items()if not v['passed']]);sys.exit(bool(report['failed']))
if __name__=='__main__':main()

