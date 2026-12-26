"""R11b native differential curve primitive oracles. True GN evaluated curves are
converted with no profile to meshes; for control positions, capture spline
fields/Bezier handles first then convert spline to POLY. Circle/Arc scalar
outputs are captured on an independent one-point mesh witness.
"""
import json,tempfile,sys,math
from pathlib import Path
from codex_common import ROOT,blender
def cases():
    r=[]
    def I(x):return {'Int':x}
    def F(x):return {'Float':x}
    def V(x):return {'Vec3':x}
    def B(x):return {'Bool':x}
    def add(name,node,mode=None,**s):
        r.append(dict(name=name,node='GeometryNodeCurveArc'if node=='Arc'else'GeometryNodeCurvePrimitive'+node,properties={}if mode is None else{'mode':mode},sockets=s))
    add('line.default','Line')
    add('line.points','Line','POINTS',Start=V([.5,-1.,2.]),End=V([-2.,.25,4.]))
    add('line.equal','Line','POINTS',Start=V([1.,2.,3.]),End=V([1.,2.,3.]))
    add('line.direction','Line','DIRECTION',Start=V([.5,-1.,2.]),Direction=V([2.,-3.,.5]),Length=F(2.5))
    add('line.direction_zero','Line','DIRECTION',Start=V([.5,-1.,2.]),Direction=V([0.,0.,0.]),Length=F(2.5))
    add('line.direction_negative','Line','DIRECTION',Start=V([0.,0.,0.]),Direction=V([0.,0.,4.]),Length=F(-2.))
    add('circle.default','Circle')
    for count,rad,label in [(5,1.25,'five'),(3,0.,'zero'),(2,1.25,'clamp'),(5,-1.25,'negative')]:
        add('circle.radius.'+label,'Circle','RADIUS',Resolution=I(count),Radius=F(rad))
    for label,pts in [('tilted',[[-1.,0.,1.],[0.,2.,1.5],[1.,0.,2.]]),('reverse',[[1.,0.,2.],[0.,2.,1.5],[-1.,0.,1.]]),('collinear',[[0.,0.,0.],[1.,1.,1.],[2.,2.,2.]]),('duplicate',[[1.,1.,1.],[1.,1.,1.],[2.,2.,2.]])]:
        add('circle.points.'+label,'Circle','POINTS',Resolution=I(7),**{f'Point {i+1}':V(q)for i,q in enumerate(pts)})
    add('bezier.default','BezierSegment')
    for mode in ('POSITION','OFFSET'):
        for label,n in [('normal',6),('clamped',0)]:
            add(f'bezier.{mode}.{label}','BezierSegment',mode,Resolution=I(n),Start=V([.5,-1.,2.]),End=V([2.,1.,-.5]),**{'Start Handle':V([.75,2.,-.25]),'End Handle':V([-1.,.5,1.25])})
    add('quad.default','Quadrilateral')
    add('quad.rectangle','Quadrilateral','RECTANGLE',Width=F(3.),Height=F(1.25))
    add('quad.rectangle_clamp','Quadrilateral','RECTANGLE',Width=F(-2.),Height=F(1.25))
    add('quad.parallelogram','Quadrilateral','PARALLELOGRAM',Width=F(3.),Height=F(1.25),Offset=F(-.5))
    add('quad.trapezoid','Quadrilateral','TRAPEZOID',Height=F(2.),Offset=F(.75),**{'Bottom Width':F(4.),'Top Width':F(1.)})
    add('quad.kite','Quadrilateral','KITE',Width=F(2.5),**{'Bottom Height':F(2.5),'Top Height':F(-.75)})
    add('quad.points','Quadrilateral','POINTS',**{f'Point {i+1}':V(q)for i,q in enumerate([[.5,0.,0.],[2.,.5,1.],[0.,3.,1.25],[-1.,2.,4.]])})
    add('arc.default','Arc')
    for label,count,rad,start,sweep,connect,invert in [('normal',7,1.25,.25,2.4,False,False),('connect',7,1.25,.25,2.4,True,False),
        ('invert',7,1.25,.25,2.4,False,True),('negative',6,1.25,.5,-2.4,True,False),('zero',5,0.,0.,2.4,False,False),('clamp',0,1.25,0.,2.4,False,False)]:
        add('arc.radius.'+label,'Arc','RADIUS',Resolution=I(count),Radius=F(rad),**{'Start Angle':F(start),'Sweep Angle':F(sweep),'Connect Center':B(connect),'Invert Arc':B(invert)})
    for label,pts,count,offset,connect,invert in [('tilted',[[-1.,0.,1.],[0.,2.,1.5],[1.,0.,2.]],7,0.,False,False),
        ('offset',[[-1.,0.,1.],[0.,2.,1.5],[1.,0.,2.]],7,.5,True,False),('invert',[[-1.,0.,1.],[0.,2.,1.5],[1.,0.,2.]],7,0.,False,True),
        ('collinear',[[0.,0.,0.],[1.,1.,1.],[2.,2.,2.]],7,0.,False,False),('duplicate',[[1.,2.,3.],[1.,2.,3.],[3.,1.,0.]],7,0.,True,False),
        ('two',[[-1.,0.,1.],[0.,2.,1.5],[1.,0.,2.]],2,0.,False,False)]:
        add('arc.points.'+label,'Arc','POINTS',Resolution=I(count),Start=V(pts[0]),Middle=V(pts[1]),End=V(pts[2]),**{'Offset Angle':F(offset),'Connect Center':B(connect),'Invert Arc':B(invert)})
    add('quad.kite_clamp','Quadrilateral','KITE',**{'Bottom Height':F(-1.)})
    add('quad.trapezoid_default','Quadrilateral','TRAPEZOID')
    add('quad.points_default','Quadrilateral','POINTS')
    add('quad.parallelogram_default','Quadrilateral','PARALLELOGRAM')
    add('circle.points_default','Circle','POINTS')
    add('arc.points_default','Arc','POINTS')
    add('line.direction_default','Line','DIRECTION')
    add('bezier.offset_default','BezierSegment','OFFSET')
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
        if ty=='Int':p=g.nodes.new('FunctionNodeInputInt');p.integer=x;l=g.links.new(p.outputs[0],s)
        elif ty=='Float':p=g.nodes.new('ShaderNodeValue');p.outputs[0].default_value=x;l=g.links.new(p.outputs[0],s)
        elif ty=='Vec3':p=g.nodes.new('FunctionNodeInputVector');p.vector_dimensions=3;p.vector=x;l=g.links.new(p.outputs[0],s)
        elif ty=='Bool':s.default_value=x;continue
        else:raise RuntimeError('invalid fixture type')
        assert l.is_valid,(c['name'],k)
    last=n.outputs['Curve']
    fields=[('GeometryNodeInputSplineCyclic','Cyclic','BOOLEAN','check_cyclic'),('GeometryNodeInputSplineResolution','Resolution','INT','check_resolution'),
        ('GeometryNodeSplineLength','Point Count','INT','check_count'),('GeometryNodeSplineLength','Length','FLOAT','check_length')]
    if c['node']=='GeometryNodeCurvePrimitiveBezierSegment':fields.extend([('GeometryNodeInputCurveHandlePositions','Left','FLOAT_VECTOR','check_left'),('GeometryNodeInputCurveHandlePositions','Right','FLOAT_VECTOR','check_right')])
    names=[]
    def capture(geometry,socket,name,ty):
        st=g.nodes.new('GeometryNodeStoreNamedAttribute');st.data_type=ty;st.domain='POINT';st.inputs['Name'].default_value=name
        assert g.links.new(geometry,st.inputs['Geometry']).is_valid
        assert g.links.new(socket,st.inputs['Value']).is_valid
        return st.outputs[0]
    for node,port,ty,name in fields:
        field=g.nodes.new(node);last=capture(last,field.outputs[port],name,ty);names.append(name)
    fn=g.nodes.new('GeometryNodeCurveToMesh');g.links.new(last,fn.inputs['Curve'])
    ctrl=g.nodes.new('GeometryNodeCurveSplineType');ctrl.spline_type='POLY';g.links.new(last,ctrl.inputs['Curve'])
    cm=g.nodes.new('GeometryNodeCurveToMesh');g.links.new(ctrl.outputs['Curve'],cm.inputs['Curve'])
    def observed(socket,attrs):
        g.links.new(socket,dst)
        ev=obj.evaluated_get(bpy.context.evaluated_depsgraph_get());a=ev.to_mesh()
        values={}
        for name in attrs:
            attr=a.attributes.get(name)
            if attr:
                v=[list(x.vector)for x in attr.data]if attr.data_type=='FLOAT_VECTOR'else[x.value for x in attr.data]
                values[name]=dict(domain=attr.domain,data_type=attr.data_type,values=v)
        result={'verts':[list(q.co)for q in a.vertices],'edges':[list(e.vertices)for e in a.edges],
            'faces':[list(f.vertices)for f in a.polygons],'attributes':values}
        ev.to_mesh_clear();return result
    evaluated=observed(fn.outputs['Mesh'],names);control=observed(cm.outputs['Mesh'],names)
    scalars={}
    if c['properties'].get('mode')=='POINTS'and c['node']in ('GeometryNodeCurvePrimitiveCircle','GeometryNodeCurveArc'):
        witness=g.nodes.new('GeometryNodeMeshLine');witness.inputs['Count'].default_value=1;w=witness.outputs['Mesh'];keys=[]
        for port,ty in [('Center','FLOAT_VECTOR')]+([('Normal','FLOAT_VECTOR'),('Radius','FLOAT')]if c['node']=='GeometryNodeCurveArc'else[]):
            key='check_'+port.lower();w=capture(w,n.outputs[port],key,ty);keys.append(key)
        sc=observed(w,keys)
        assert len(sc['verts'])==1 and set(sc['attributes'])==set(keys)
        scalars={k:sc['attributes'][k]['values'][0]for k in keys}
    out[c['name']]=dict(control=control,evaluated=evaluated,scalars=scalars)
    bpy.data.objects.remove(obj,do_unlink=True);bpy.data.node_groups.remove(g);bpy.data.meshes.remove(m)
"""
def main():
    from codex_common import HASH, compare
    import hashlib,subprocess
    source=cases()
    with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='codex_r11_curves_')as d:
        d=Path(d);(d/'cases.json').write_text(json.dumps(source),encoding='utf8');o=blender(d,BODY)
    assert o.keys()=={c['name']for c in source}
    if '--oracle-only' not in sys.argv:
        exe=ROOT/'target/codex_w2_nodes/debug/examples/codex_w2_nodes_r11_curves.exe'
        sources=list((ROOT/'crates/aether_nodes/src').rglob('*.rs'))+[ROOT/'crates/aether_nodes/examples/codex_w2_nodes_r11_curves.rs']
        if not exe.exists() or any(p.stat().st_mtime_ns>exe.stat().st_mtime_ns for p in sources):
            raise SystemExit('Rebuild native curve example first')
        actual=json.loads(subprocess.check_output([exe],input=json.dumps(source).encode(),cwd=ROOT))
        assert actual.keys()==o.keys()
        rows={}
        for c in source:
            k=c['name']
            parts={part:compare(actual[k][part],o[k][part]) for part in o[k]}
            err=max(parts.values())
            status='EXACT_MATCH' if err==0 else 'NUMERICAL_MATCH' if err<=3e-6 else 'FAILED'
            rows[k]=dict(parameters=c,status=status,tolerance=3e-6,max_abs_error=err if math.isfinite(err) else None,
                         native=actual[k],blender=o[k])
            if status=='FAILED':print(k,parts)
        failed=sum(v['status']=='FAILED' for v in rows.values())
        report=dict(blender='5.2.2 LTS',hash=HASH,native_sha256=hashlib.sha256(exe.read_bytes()).hexdigest(),
                    cases=rows,failed=failed,passed=len(rows)-failed,
                    scope='CPU primitive catalog and evaluate_spline vs Blender GN. Attribute capture, interpolation and conversion are observations in the driver, not a native full graph test.')
        (ROOT/'mapping/codex_w2_nodes_r11_curves_report.json').write_text(json.dumps(report,indent=2,allow_nan=False))
        print(report['passed'],failed)
        raise SystemExit(int(failed!=0))
    print('Blender real curve primitive graphs',len(o))
    for k,a in o.items():
        ctrl=a['control'];e=a['evaluated'];print(k,'control',len(ctrl['verts']),'eval',len(e['verts']),'edges',len(e['edges']),'scalars',a['scalars'],
            'first_attrs',{n:v['values'][:2]for n,v in ctrl['attributes'].items()},'first_points',ctrl['verts'][:3])
if __name__=='__main__':main()

