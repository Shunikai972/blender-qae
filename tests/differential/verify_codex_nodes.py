"""One graph per experiment. Compare topology independently of vertex numbering."""
from codex_common import ROOT, native, blender, tempfile, json, check, finish
from pathlib import Path
BODY = """
P=[(0,0,0),(2,0,0),(2,1,0),(0,1,0)]
scene=bpy.context.scene
def start(kind='Plane'):
    global o,g,src,dst
    scene.frame_set(1)
    if kind in ('Bezier','NURBS'):
        c=bpy.data.curves.new('curve','CURVE')
        c.dimensions='3D'
        s=c.splines.new(kind.upper())
        s.resolution_u=c.resolution_u=6
        points=[(0,0,0),(1,2,0),(3,0,0)]
        if kind=='Bezier':
            s.bezier_points.add(2)
            for p,x,l,r in zip(s.bezier_points,points,[(-1,0,0),(.5,2,0),(2,1,0)],[(1,0,0),(1.5,2,0),(4,0,0)]):
                p.handle_left_type=p.handle_right_type='FREE'
                p.co=x
                p.handle_left=l
                p.handle_right=r
        else:
            s.points.add(2)
            for p,x,w in zip(s.points,points,[1,2,1]): p.co=(*x,w)
            s.order_u=3
            s.use_endpoint_u=True
    else:
        c=bpy.data.meshes.new('base')
        c.from_pydata(P,[],[(0,1,2,3)])
        c.attributes.new('mask','BOOLEAN','POINT').data.foreach_set('value',[True,False,False,True])
        c.attributes.new('weight','FLOAT','POINT').data.foreach_set('value',[1,-2,4,8])
    o=bpy.data.objects.new('case',c)
    scene.collection.objects.link(o)
    g=bpy.data.node_groups.new('probe','GeometryNodeTree')
    for d in ['INPUT','OUTPUT']: g.interface.new_socket(name='Geometry',in_out=d,socket_type='NodeSocketGeometry')
    o.modifiers.new('probe','NODES').node_group=g
    src=g.nodes.new('NodeGroupInput').outputs[0]
    dst=g.nodes.new('NodeGroupOutput').inputs[0]
def node(t,**args):
    n=g.nodes.new('GeometryNode'+t)
    for k,v in args.items():
        if isinstance(v,bpy.types.NodeSocket): g.links.new(v,n.inputs[k])
        else: n.inputs[k].default_value=v
    return n
def mesh(sock,frames=1):
    g.links.new(sock,dst)
    for i in range(1,frames+1):
        scene.frame_set(i)
        obj=o.evaluated_get(bpy.context.evaluated_depsgraph_get())
    return obj.to_mesh()
def geom(sock,frames=1):
    m=mesh(sock,frames)
    assert len(m.vertices)
    return dict(p=[list(v.co) for v in m.vertices],edges=[list(e.vertices) for e in m.edges],faces=[list(f.vertices) for f in m.polygons])
def store(base,sock,name,t):
    n=node('StoreNamedAttribute')
    n.data_type=t
    n.inputs['Name'].default_value=name
    g.links.new(base,n.inputs['Geometry'])
    g.links.new(sock,n.inputs['Value'])
    return n.outputs[0]
q=(.75,.25,2)
for t in ['Proximity','SampleNearestSurface','Raycast','AttributeStatistic','CaptureAttribute']:
    start()
    base=src
    xyz=g.nodes.new("ShaderNodeCombineXYZ")
    for i,v in enumerate((.75,.25,2)):xyz.inputs[i].default_value=v
    q=xyz.outputs[0]
    if t=='Proximity':
        n=node(t,Geometry=src,**{'Sample Position':q})
    if t=='SampleNearestSurface':
        n=node(t,Mesh=src,**{'Sample Position':q})
        n.data_type='FLOAT_VECTOR'
        g.links.new(node('InputPosition').outputs[0],n.inputs['Value'])
    if t=='Raycast':
        n=node(t,**{'Target Geometry':src,'Source Position':q,'Ray Direction':(0,0,-1)})
    if t=='AttributeStatistic':
        attr=node('InputNamedAttribute',Name='weight')
        attr.data_type='FLOAT'
        n=node(t,Geometry=src,Attribute=attr.outputs[0])
    if t=='CaptureAttribute':
        n=node(t,Geometry=src)
        n.capture_items.new('INT','index_value')
        g.links.new(node('InputIndex').outputs[0],n.inputs['index_value'])
        m=mesh(store(n.outputs[0],n.outputs['index_value'],'saved','INT'))
        out[t]=[x.value for x in m.attributes['saved'].data]
        continue
    types={}
    for s in n.outputs:
        if s.name=='Attribute' or (t=='SampleNearestSurface' and s.name=='Is Valid'): continue
        types[s.name]={'VECTOR':'FLOAT_VECTOR','VALUE':'FLOAT','BOOLEAN':'BOOLEAN'}[s.type]
        base=store(base,s,'result_'+s.name,types[s.name])
    m=mesh(base)
    out[t]={}
    for key,typ in types.items():
        v=m.attributes['result_'+key].data[0]
        out[t][key]=list(v.vector) if typ=='FLOAT_VECTOR' else v.value
start()
sel=node('InputNamedAttribute',Name='mask')
sel.data_type='BOOLEAN'
out['SeparateGeometry']=geom(node('SeparateGeometry',Geometry=src,Selection=sel.outputs[0]).outputs['Inverted'])
start()
a=node('JoinGeometry',Geometry=src)
g.links.new(node('Transform',Geometry=src,Translation=(0,0,3)).outputs[0],a.inputs[0])
out['JoinGeometry']=geom(a.outputs[0])
start()
out['Triangulate']=geom(node('Triangulate',Mesh=src,**{'Quad Method':'Fixed'}).outputs[0])
start()
cube=node('MeshCube',Size=(2,2,2)).outputs[0]
out['SubdivisionSurface']=geom(node('SubdivisionSurface',Mesh=cube,**{'Limit Surface':False}).outputs[0])
start()
cube=node('MeshCube',Size=(2,2,2)).outputs[0]
n=node('MeshBoolean')
n.operation='INTERSECT'
n.solver='EXACT'
for a in [cube,node('Transform',Geometry=cube,Translation=(1,0,0)).outputs[0]]: g.links.new(a,n.inputs['Mesh 2'])
out['MeshBoolean']=geom(n.outputs[0])
def vertices(points):return node('PointsToVertices',Points=points).outputs[0]
for t in ['MeshToCurve','CurveToMesh','CurveToPoints','Bezier','NURBS']:
    start(t)
    c=src if t in ('Bezier','NURBS') else node('MeshToCurve',Mesh=node('MeshLine',Count=3,Offset=(0,0,1)).outputs[0]).outputs[0]
    if t=='CurveToMesh':
        profile=node('CurvePrimitiveCircle',Resolution=4,Radius=.25).outputs[0]
        out[t]=geom(node(t,Curve=c,**{'Profile Curve':profile}).outputs[0])
    elif t=='MeshToCurve':
        count=node('AttributeDomainSize',Geometry=c)
        count.component='CURVE'
        m=node('CurveToMesh',Curve=c).outputs[0]
        out[t]=geom(store(m,count.outputs['Spline Count'],'num','INT'))
        out[t]['curves']=o.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh().attributes['num'].data[0].value
    else:
        n=node('CurveToPoints',Curve=c)
        n.mode='EVALUATED'
        out[t]=geom(vertices(n.outputs[0]))
start()
out['DistributePointsOnFaces']=geom(vertices(node('DistributePointsOnFaces',Mesh=src,Density=4.5,Seed=7).outputs[0]))
start()
volume=node('VolumeCube',Density=1.,Min=(-1,-1,-1),Max=(1,1,1),**{'Resolution '+k:3 for k in 'XYZ'})
out['DistributePointsInVolume']=geom(vertices(node('DistributePointsInVolume',Volume=volume.outputs[0],Mode='Grid',Spacing=(1,1,1)).outputs[0]))
for t in ['Repeat','Simulation','ForeachGeometryElement']:
    start()
    a=node(t+'Input')
    b=node(t+'Output')
    a.pair_with_output(b)
    g.links.new(src,a.inputs['Geometry'])
    if t=='Repeat': a.inputs['Iterations'].default_value=3
    each=t.startswith('Foreach')
    x=node('SetPosition',Geometry=a.outputs['Element' if each else 'Geometry'],Offset=(0,0,.25))
    g.links.new(x.outputs[0],b.inputs['Geometry'])
    out[t+('Output' if each else '')]=geom(b.outputs[2 if each else 0],3 if t=='Simulation' else 1)
"""
def canonical(m):
    if 'p' not in m:
        return m
    ids=sorted(range(len(m['p'])),key=lambda i:[round(x,5) for x in m['p'][i]])
    remap={v:i for i,v in enumerate(ids)}
    m['p']=[m['p'][i] for i in ids]
    for k in ['edges','faces']:
        m[k]=sorted(sorted(remap[j] for j in f) for f in m[k])
    m['counts']=list(map(len,[m['p'],m['edges'],m['faces']]))
    return m

with tempfile.TemporaryDirectory(dir=ROOT/'tests') as tmp:
    ref=blender(Path(tmp),BODY)
    rust=native("nodes","nodes")
    assert ref.keys()==rust.keys()
    finish("nodes",{k:check(canonical(rust[k]),canonical(v)) for k,v in ref.items()})
