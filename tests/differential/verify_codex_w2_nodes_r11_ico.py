"""R11a Blender-only GN Ico Sphere reference on native BMesh output.
Subdivisions is linked (not UI-clamped), UV Map is actually connected.
No native claim; future comparison must distinguish exact ordering from
geometry/UV topology modulo reindex, particularly zero-radius degeneracy.
"""
import json,tempfile,sys,math,collections
from pathlib import Path
from codex_common import ROOT,blender
def cases():
    r=[dict(name='ico.default',node='GeometryNodeMeshIcoSphere',sockets={},uv=True)]
    for label,sub,radius,uv in [('base',1,1.25,True),('sub2',2,1.25,True),('sub3',3,.75,True),('sub4',4,1.3,True),
        ('linked_zero_sub',0,1.25,True),('linked_negative_sub',-2,.75,True),('negative_radius',2,-1.25,True),('zero_radius',1,0.,True),
        ('zero_radius_sub2',2,0.,True),('no_uv',3,1.25,False)]:
        r.append(dict(name='ico.'+label,node='GeometryNodeMeshIcoSphere',sockets={'Subdivisions':{'Int':sub},'Radius':{'Float':radius}},uv=uv))
    return r
BODY="""
for c in json.loads((D/'cases.json').read_text(encoding='utf8')):
    m=bpy.data.meshes.new('source');m.from_pydata([(0,0,0)],[],[])
    obj=bpy.data.objects.new('source',m);bpy.context.scene.collection.objects.link(obj)
    g=bpy.data.node_groups.new('probe','GeometryNodeTree')
    for d in ('INPUT','OUTPUT'):g.interface.new_socket(name='Geometry',in_out=d,socket_type='NodeSocketGeometry')
    obj.modifiers.new('probe','NODES').node_group=g;dst=g.nodes.new('NodeGroupOutput').inputs[0]
    n=g.nodes.new('GeometryNodeMeshIcoSphere')
    for k,v in c['sockets'].items():
        ty,x=next(iter(v.items()))
        if ty=='Int':p=g.nodes.new('FunctionNodeInputInt');p.integer=x
        elif ty=='Float':p=g.nodes.new('ShaderNodeValue');p.outputs[0].default_value=x
        else:raise RuntimeError('invalid fixture type')
        l=g.links.new(p.outputs[0],n.inputs[k]);assert l.is_valid
    last=n.outputs['Mesh']
    if c['uv']:
        st=g.nodes.new('GeometryNodeStoreNamedAttribute');st.data_type='FLOAT_VECTOR';st.domain='CORNER';st.inputs['Name'].default_value='check_uv'
        g.links.new(last,st.inputs['Geometry']);assert g.links.new(n.outputs['UV Map'],st.inputs['Value']).is_valid
        last=st.outputs[0]
    g.links.new(last,dst)
    ev=obj.evaluated_get(bpy.context.evaluated_depsgraph_get());a=ev.to_mesh()
    uv=a.attributes.get('check_uv')
    out[c['name']]={'verts':[list(q.co)for q in a.vertices],'edges':[list(e.vertices)for e in a.edges],
        'faces':[list(f.vertices)for f in a.polygons],'face_normals':[list(f.normal)for f in a.polygons],
        'vertex_normals':[list(v.normal)for v in a.vertices],'materials':[f.material_index for f in a.polygons],
        'smooth':[f.use_smooth for f in a.polygons],'uv_domain':uv.domain if uv is not None else None,
        'uvs':[list(v.vector)for v in uv.data]if uv is not None else[]}
    ev.to_mesh_clear();bpy.data.objects.remove(obj,do_unlink=True);bpy.data.node_groups.remove(g);bpy.data.meshes.remove(m)
"""
def summary(a):
    edges=collections.Counter(tuple(sorted((f[i],f[(i+1)%len(f)]))) for f in a['faces'] for i in range(len(f)))
    radius=[math.sqrt(sum(x*x for x in v))for v in a['verts']]
    return {'vertices':len(a['verts']),'edges':len(a['edges']),'faces':len(a['faces']),
        'euler':len(a['verts'])-len(a['edges'])+len(a['faces']),
        'boundary':sum(x==1 for x in edges.values()),'nonmanifold':sum(x!=2 for x in edges.values()),
        'unique_edges':len(edges),'all_triangles':all(len(f)==3 for f in a['faces']),'uv_domain':a['uv_domain'],
        'uv_corners':len(a['uvs']),'radius_min':min(radius,default=0.),'radius_max':max(radius,default=0.)}
def main():
    if '--oracle-only'not in sys.argv:raise SystemExit('R11a native not implemented.')
    source=cases()
    with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='codex_r11_ico_')as d:
        d=Path(d);(d/'cases.json').write_text(json.dumps(source),encoding='utf8');o=blender(d,BODY)
    assert o.keys()=={c['name']for c in source}
    print('Blender real Ico Sphere graphs',len(o))
    for k,a in o.items():
        print(k,summary(a),'first_pts',a['verts'][:3],'first_tri',a['faces'][:3],'first_uv',a['uvs'][:3])
if __name__=='__main__':main()

