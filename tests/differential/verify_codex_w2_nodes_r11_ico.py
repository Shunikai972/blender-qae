"""Full ordered CPU Ico Sphere vs Blender GN, including per-corner UV seams."""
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
    import hashlib,subprocess
    from codex_common import HASH,compare
    source=cases()
    with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='codex_r11_ico_')as d:
        d=Path(d);(d/'cases.json').write_text(json.dumps(source),encoding='utf8');o=blender(d,BODY)
    assert o.keys()=={c['name']for c in source}
    if '--oracle-only' not in sys.argv:
        exe=ROOT/'target/codex_w2_nodes/debug/examples/codex_w2_nodes_r11_ico.exe'
        if '--binary' in sys.argv:
            exe=Path(sys.argv[sys.argv.index('--binary')+1]).resolve()
        elif '--probe' in sys.argv:
            exe=ROOT/'target/codex_w2_nodes/ico_probe.exe'
        tracked=list((ROOT/'crates/aether_nodes/src').rglob('*.rs'))+[ROOT/'crates/aether_nodes/examples/codex_w2_nodes_r11_ico.rs']
        if not exe.exists() or any(p.stat().st_mtime_ns>exe.stat().st_mtime_ns for p in tracked):
            raise SystemExit('native binary missing or obsolete')
        a=json.loads(subprocess.check_output([exe],input=json.dumps(source).encode(),cwd=ROOT))
        assert a.keys()==o.keys()
        rows={}
        for c in source:
            k=c['name']
            assert a[k].keys()==o[k].keys()
            parts={key:compare(a[k][key],o[k][key]) for key in o[k]}
            err=max(parts.values())
            status='EXACT_MATCH' if err==0 else 'NUMERICAL_MATCH' if err<=3e-6 else 'FAILED'
            if status=='FAILED':print(k,{key:x for key,x in parts.items() if x>3e-6})
            rows[k]=dict(parameters=c,status=status,tolerance=3e-6,components={key:x if math.isfinite(x) else None for key,x in parts.items()},
                         max_abs_error=err if math.isfinite(err) else None,rust=a[k],blender=o[k])
        failed=sum(row['status']=='FAILED' for row in rows.values())
        report=dict(blender='5.2.2 LTS',hash=HASH,native_sha256=hashlib.sha256(exe.read_bytes()).hexdigest(),
                    scope='Ordered topology with directed edge rows, positions, normals, corner UVs, material and smooth flags. Catalog evaluation, no lazy-field claim.',
                    cases=rows,passed=len(rows)-failed,failed=failed)
        path=ROOT/('target/codex_w2_nodes/ico_probe.json' if '--probe' in sys.argv else 'mapping/codex_w2_nodes_r11_ico_report.json')
        path.write_text(json.dumps(report,indent=2,allow_nan=False))
        print(report['passed'],failed)
        raise SystemExit(int(failed!=0))
    print('Blender real Ico Sphere graphs',len(o))
    for k,a in o.items():
        print(k,summary(a),'first_pts',a['verts'][:3],'first_tri',a['faces'][:3],'first_uv',a['uvs'][:3])
if __name__=='__main__':main()

