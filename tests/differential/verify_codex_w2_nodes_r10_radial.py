"""R10 source-only GN UV Sphere, Cylinder, Cone fixtures, Blender 5.2.2.
Each real graph captures corner UV, and radial mesh Top/Side/Bottom outputs
in both POINT and FACE domains, including zero-radius line/point behavior.
No native implementation claimed by --oracle-only.
"""
import json,tempfile,sys
from pathlib import Path
from codex_common import ROOT,blender
def cases():
    r=[]
    def I(x):return {'Int':x}
    def F(x):return {'Float':x}
    def add(name,node,fill=None,**s):
        r.append(dict(name=name,node='GeometryNode'+node,properties={}if fill is None else{'fill_type':fill},sockets=s))
    add('sphere.default','MeshUVSphere')
    for label,seg,rings,rad in [('minimum',3,2,.75),('odd',5,3,1.25),('even',8,6,2.1),('zero',5,4,0.),('segments_invalid',2,3,1.),('rings_invalid',6,1,1.)]:
        add('sphere.'+label,'MeshUVSphere',Segments=I(seg),Rings=I(rings),Radius=F(rad))
    add('cylinder.default','MeshCylinder')
    for fill in ('NONE','NGON','TRIANGLE_FAN'):
        add('cylinder.'+fill+'.small','MeshCylinder',fill,Vertices=I(5),Radius=F(.75),Depth=F(1.25))
        s={'Side Segments':I(3)}
        if fill!='NONE':s['Fill Segments']=I(3)
        add('cylinder.'+fill+'.subdiv','MeshCylinder',fill,Vertices=I(7),Radius=F(1.25),Depth=F(3.),**s)
    for label,verts,side,fill_seg,rad,depth in [('flat',5,2,2,1.25,0.),('line',5,3,2,0.,2.),('point',5,3,2,0.,0.),('verts_invalid',2,1,1,1.,2.),('side_invalid',5,0,1,1.,2.),('fill_invalid',5,1,0,1.,2.)]:
        add('cylinder.'+label,'MeshCylinder','NGON',Vertices=I(verts),Radius=F(rad),Depth=F(depth),**{'Side Segments':I(side),'Fill Segments':I(fill_seg)})
    add('cone.default','MeshCone')
    for fill in ('NONE','NGON','TRIANGLE_FAN'):
        for label,rt,rb in [('top_tip',0.,1.25),('bottom_tip',.75,0.),('truncated',.5,1.25)]:
            s={'Side Segments':I(3)}
            if fill!='NONE':s['Fill Segments']=I(2)
            add(f'cone.{fill}.{label}','MeshCone',fill,Vertices=I(5),Depth=F(1.75),**{'Radius Top':F(rt),'Radius Bottom':F(rb),**s})
    for label,verts,side,fill_seg,rt,rb,d in [('fan_single',3,1,1,0.,1.25,2.),('flat',5,2,2,.5,1.25,0.),('flat_tip',5,2,2,0.,1.,0.),('line',5,3,1,0.,0.,2.),('point',5,2,2,0.,0.,0.),('verts_invalid',2,1,1,0.,1.,2.),('side_invalid',5,0,1,0.,1.,2.),('fill_invalid',5,1,0,0.,1.,2.)]:
        add('cone.'+label,'MeshCone','TRIANGLE_FAN'if label=='fan_single'else'NGON',Vertices=I(verts),Depth=F(d),**{'Radius Top':F(rt),'Radius Bottom':F(rb),'Side Segments':I(side),'Fill Segments':I(fill_seg)})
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
        ty,x=next(iter(v.items()));s=next(s for s in n.inputs if s.identifier==k)
        if ty=='Int':
            p=g.nodes.new('FunctionNodeInputInt');p.integer=x;l=g.links.new(p.outputs[0],s);assert l.is_valid
        elif ty=='Float':
            p=g.nodes.new('ShaderNodeValue');p.outputs[0].default_value=x;l=g.links.new(p.outputs[0],s);assert l.is_valid
        else:raise RuntimeError('invalid fixture type')
    last=n.outputs['Mesh'];attrs=['check_uv'];radial=c['node']!='GeometryNodeMeshUVSphere'
    def store(port,name,ty,domain,geometry):
        st=g.nodes.new('GeometryNodeStoreNamedAttribute');st.data_type=ty;st.domain=domain;st.inputs['Name'].default_value=name
        l=g.links.new(geometry,st.inputs['Geometry']);assert l.is_valid
        l=g.links.new(n.outputs[port],st.inputs['Value']);assert l.is_valid
        return st.outputs[0]
    last=store('UV Map','check_uv','FLOAT_VECTOR','CORNER',last)
    if radial:
        for port in ('Top','Side','Bottom'):
            for d in ('POINT','FACE'):
                name='check_'+port.lower()+'_'+d.lower();attrs.append(name)
                last=store(port,name,'BOOLEAN',d,last)
    g.links.new(last,dst)
    ev=obj.evaluated_get(bpy.context.evaluated_depsgraph_get());a=ev.to_mesh()
    observed={}
    for name in attrs:
        attr=a.attributes.get(name)
        if attr is not None:
            v=[list(x.vector)for x in attr.data]if name=='check_uv'else [bool(x.value)for x in attr.data]
            observed[name]=dict(domain=attr.domain,data_type=attr.data_type,values=v)
    out[c['name']]={'verts':[list(q.co)for q in a.vertices],'edges':[list(e.vertices)for e in a.edges],
        'faces':[list(f.vertices)for f in a.polygons],'face_normals':[list(f.normal)for f in a.polygons],
        'vertex_normals':[list(v.normal)for v in a.vertices],'materials':[f.material_index for f in a.polygons],
        'smooth':[f.use_smooth for f in a.polygons],'attributes':observed}
    ev.to_mesh_clear();bpy.data.objects.remove(obj,do_unlink=True);bpy.data.node_groups.remove(g);bpy.data.meshes.remove(m)
"""
def main():
    if '--oracle-only'not in sys.argv:raise SystemExit('R10 native implementation not yet connected.')
    source=cases()
    with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='codex_r10_radial_')as d:
        d=Path(d);(d/'cases.json').write_text(json.dumps(source),encoding='utf8');o=blender(d,BODY)
    assert o.keys()=={c['name']for c in source}
    print('Blender real radial primitive graphs',len(o))
    for k,a in o.items():
        print(k,'verts',len(a['verts']),'edges',len(a['edges']),'faces',len(a['faces']),
            'attrs',[(n,v['domain'],len(v['values']),sum(v['values'])if n!='check_uv'else None)for n,v in a['attributes'].items()])
        if any(x in k for x in ('point','line','minimum','tip','flat')):print('positions',a['verts'][:7], 'first_faces',a['faces'][:4])
if __name__=='__main__':main()

