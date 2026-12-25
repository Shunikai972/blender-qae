"""Curve-domain fields, n-gon quality, and actual disk Bake lifecycle."""
import json, hashlib, math, sys, os, subprocess, tempfile, time
from pathlib import Path
from codex_common import ROOT, HASH, blender
from verify_codex_w2_nodes import error, ledger

def attribute(name,domain,ty,values):return dict(name=name,domain=domain,values={ty:values})
def curves():
    coords=[[0.,0.,0.],[1.,0.,0.],[1.5,2.,.5],[3.,1.,.25],[5.,0.,0.],[7.,1.,.25],[5.5,2.,1.]]
    return dict(vertices=coords,edges=[[0,1],[1,2],[2,3],[4,5],[5,6],[6,4]],faces=[],
      attributes=[attribute('curve_type','CURVE','Int',[0,0]),attribute('resolution','CURVE','Int',[5,8]),attribute('radius','POINT','Float',[.4,.75,1.25,2.,.25,.875,1.5]),
            attribute('tilt','POINT','Float',[.125,-.25,.5,1.,-.125,.5,1.5]),attribute('pick','POINT','Bool',[True,True,True,False,False,False,False])])
def curve_case(label,node,out='',params=None,query_domain='POINT',set_node=None,set_sockets=None):
    p={'Context Domain':{'Text':query_domain}};p.update(params or {})
    if out:p['Output']={'Text':out}
    return dict(name=label,node='GeometryNode'+node,mesh=curves(),sockets=p,queries=list(range(7 if query_domain=='POINT'else 2)),set_node=('GeometryNode'+set_node if set_node else None),set_sockets=set_sockets or {})
def cases():
    r=[curve_case('radius','InputRadius'),curve_case('tilt','InputCurveTilt'),curve_case('tangent','InputTangent'),
        curve_case('curve_of_point','CurveOfPoint','Curve Index'),curve_case('index_in_curve','CurveOfPoint','Index in Curve'),
        curve_case('points_total','PointsOfCurve','Total',{'Curve Index':{'Int':1}}),
        curve_case('points_weighted_last','PointsOfCurve','Point Index',{'Curve Index':{'Int':1},'Weights':{'Text':'radius'},'Sort Index':{'Int':-1}}),
        curve_case('offset_forward','OffsetPointInCurve','Point Index',{'Offset':{'Int':2}}),
        curve_case('offset_valid','OffsetPointInCurve','Is Valid Offset',{'Offset':{'Int':2}}),
        curve_case('offset_back','OffsetPointInCurve','Point Index',{'Offset':{'Int':-5}}),
        curve_case('spline_length_point','SplineLength','Length'),curve_case('spline_count_curve','SplineLength','Point Count',query_domain='CURVE'),
        curve_case('spline_length_curve','SplineLength','Length',query_domain='CURVE'),
        curve_case('parameter_factor','SplineParameter','Factor'),curve_case('parameter_length','SplineParameter','Length'),curve_case('parameter_index','SplineParameter','Index'),
        curve_case('parameter_curve_factor','SplineParameter','Factor',query_domain='CURVE'),curve_case('parameter_curve_length','SplineParameter','Length',query_domain='CURVE'),
        curve_case('endpoint','CurveEndpointSelection','Selection',{'Start Size':{'Int':2},'End Size':{'Int':0}}),
        curve_case('cyclic','InputSplineCyclic','Cyclic'),curve_case('resolution','InputSplineResolution','Resolution'),
        curve_case('set_radius_mask','InputRadius',set_node='SetCurveRadius',set_sockets={'Selection':{'Text':'pick'},'Radius':{'Float':.3}}),
        curve_case('set_tilt_mask','InputCurveTilt',set_node='SetCurveTilt',set_sockets={'Selection':{'Text':'pick'},'Tilt':{'Float':-.8}}),
        curve_case('set_cyclic','InputSplineCyclic','Cyclic',set_node='SetSplineCyclic',set_sockets={'Cyclic':{'Bool':True}}),
        curve_case('set_resolution','InputSplineResolution','Resolution',set_node='SetSplineResolution',set_sockets={'Resolution':{'Int':11}})]
    r.append(curve_case('points_total_implicit','PointsOfCurve','Total'))
    for node,out in [('SplineLength','Length'),('SplineParameter','Length'),('SplineParameter','Factor'),('InputTangent','Tangent')]:
        c=curve_case('catmull_'+node+'_'+out,node,out);c['mesh']['attributes'][0]['values']['Int']=[3,3];c['catmull']=True
        r.append(c)
    for reverse in (False,True):
        for method in ('Clip','Beauty'):
            v=[[0.,0.,0.],[3.,0.,.3],[3.,1.,.4],[1.2,1.,.22],[1.2,2.4,.36],[0.,2.4,.24]]
            f=list(range(len(v)));f=f[::-1]if reverse else f
            m=dict(vertices=v,edges=[],faces=[f],attributes=[attribute('face_value','FACE','Int',[16777223]),attribute('corner_value','CORNER','Float',[float(i)for i in f])])
            r.append(dict(name=f'ngon.{method}.{reverse}',node='GeometryNodeTriangulate',mesh=m,sockets={'Quad Method':{'Text':'Fixed'},'N-gon Method':{'Text':method}},queries=[]))
    return r
def bake_case():
    m=dict(vertices=[[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]],edges=[[0,1],[1,2],[0,2]],faces=[[0,1,2]],attributes=[])
    graph=dict(inputs={'Geometry':'Geometry','Count':'Int','Offset':'Vec3'},nodes=[dict(id='move',operation={'op':'catalog','bl_idname':'GeometryNodeSetPosition','outputs':{'Geometry':{'kind':'Geometry'}}},sockets={k:{'source':'link','value':{'port':k}}for k in ('Geometry','Offset')})],outputs={'Count':{'port':'Count'},'Geometry':{'node':'move','port':'Geometry'}})
    return dict(mesh=m,graph=graph)

BODY="""
for c in json.loads((D/'cases.json').read_text(encoding='utf8')):
    data=c['mesh'];node=c['node'];p={k:next(iter(v.values()))for k,v in c['sockets'].items()}
    if node=='GeometryNodeTriangulate':
        mesh=bpy.data.meshes.new('concave');mesh.from_pydata(data['vertices'],[],data['faces'])
        for a in data['attributes']:
            t,v=next(iter(a['values'].items()));field=mesh.attributes.new(a['name'],'INT'if t=='Int'else 'FLOAT',a['domain'])
            for x,y in zip(field.data,v):x.value=y
    else:
        mesh=bpy.data.curves.new('multi_spline','CURVE');mesh.dimensions='3D'
        attrs={a['name']:next(iter(a['values'].values()))for a in data['attributes']}
        for i,(start,end,cyclic)in enumerate(((0,4,False),(4,7,True))):
            sp=mesh.splines.new('POLY');sp.points.add(end-start-1);sp.use_cyclic_u=cyclic;sp.resolution_u=attrs['resolution'][i]
            for j,pt in enumerate(sp.points,start):pt.co=(*data['vertices'][j],1.);pt.radius=attrs['radius'][j];pt.tilt=attrs['tilt'][j]
    o=bpy.data.objects.new('curve_fixture',mesh);bpy.context.scene.collection.objects.link(o)
    g=bpy.data.node_groups.new('curve_field','GeometryNodeTree')
    for io in ('INPUT','OUTPUT'):g.interface.new_socket('Geometry',in_out=io,socket_type='NodeSocketGeometry')
    o.modifiers.new('probe','NODES').node_group=g;src=g.nodes.new('NodeGroupInput').outputs[0];dst=g.nodes.new('NodeGroupOutput').inputs[0]
    def bind(socket,v,typ=None):
        if isinstance(v,str)and typ:
            n=g.nodes.new('GeometryNodeInputNamedAttribute');n.data_type=typ;n.inputs['Name'].default_value=v;g.links.new(n.outputs['Attribute'],socket)
        else:socket.default_value=v
    if node=='GeometryNodeTriangulate':
        n=g.nodes.new(node);g.links.new(src,n.inputs['Mesh']);g.links.new(n.outputs[0],dst)
        for k,v in p.items():bind(n.inputs[k],v)
        ev=o.evaluated_get(bpy.context.evaluated_depsgraph_get());m=ev.to_mesh()
        a={x['name']:[x['domain'],{t:[v.value for v in m.attributes[x['name']].data]}]for x in data['attributes']for t in x['values']}
        out[c['name']]=dict(verts=[list(q.co)for q in m.vertices],edges=[list(e.vertices)for e in m.edges],faces=[list(f.vertices)for f in m.polygons],attributes=a)
    else:
        # Legacy conversion omits the poly spline's old resolution_u setting.
        # Materialize the exact two initial spline resolution fields with a real GN.
        initial_resolution=g.nodes.new('GeometryNodeSetSplineResolution')
        idx=g.nodes.new('GeometryNodeInputIndex')
        compare=g.nodes.new('FunctionNodeCompare');compare.data_type='INT';compare.operation='EQUAL'
        ports=[s for s in compare.inputs if s.enabled];g.links.new(idx.outputs[0],ports[0]);ports[1].default_value=1
        switch=g.nodes.new('GeometryNodeSwitch');switch.input_type='INT';switch.inputs['False'].default_value=5;switch.inputs['True'].default_value=8
        g.links.new(compare.outputs[0],switch.inputs['Switch']);g.links.new(src,initial_resolution.inputs['Geometry']);g.links.new(switch.outputs[0],initial_resolution.inputs['Resolution']);src=initial_resolution.outputs[0]
        # On poly splines Curve To Mesh without profile exposes control points.
        if c.get('catmull'):
            ct=g.nodes.new('GeometryNodeCurveSplineType');ct.spline_type='CATMULL_ROM';g.links.new(src,ct.inputs['Curve']);src=ct.outputs[0]
        if c.get('set_node'):
            setter=g.nodes.new(c['set_node']);geom_sock='Curve'if setter.inputs.get('Curve')else 'Geometry';g.links.new(src,setter.inputs[geom_sock])
            for k,val in c['set_sockets'].items():
                t,v=next(iter(val.items()))
                if k=='Selection'and v=='pick':
                    compare=g.nodes.new('FunctionNodeCompare');compare.data_type='INT';compare.operation='LESS_THAN'
                    ix=g.nodes.new('GeometryNodeInputIndex');sockets=[s for s in compare.inputs if s.enabled];g.links.new(ix.outputs[0],sockets[0]);sockets[1].default_value=3;g.links.new(compare.outputs[0],setter.inputs[k])
                else:bind(setter.inputs[k],v)
            src=setter.outputs[0]
        n=g.nodes.new(node)
        for k,v in p.items():
            if k in ('Context Domain','Output'):continue
            if k in ('Curve Index','Point Index') and isinstance(v,int):
                literal=g.nodes.new('FunctionNodeInputInt');literal.integer=v;g.links.new(literal.outputs[0],n.inputs[k])
            else:bind(n.inputs[k],v,'FLOAT'if k=='Weights'else None)
        output=n.outputs[p['Output']]if p.get('Output')else n.outputs[0]
        kinds={'NodeSocketInt':'INT','NodeSocketFloat':'FLOAT','NodeSocketBool':'BOOLEAN','NodeSocketVector':'FLOAT_VECTOR'}
        t=kinds[output.bl_idname];st=g.nodes.new('GeometryNodeStoreNamedAttribute');st.data_type=t;st.domain=p['Context Domain'];st.inputs['Name'].default_value='observe'
        g.links.new(src,st.inputs['Geometry']);g.links.new(output,st.inputs['Value'])
        wire=g.nodes.new('GeometryNodeCurveToMesh');g.links.new(st.outputs[0],wire.inputs['Curve']);g.links.new(wire.outputs[0],dst)
        ev=o.evaluated_get(bpy.context.evaluated_depsgraph_get());m=ev.to_mesh()
        observed=m.attributes['observe'].data
        values=[list(q.vector)if t=='FLOAT_VECTOR'else q.value for q in observed]
        if c.get('catmull'):
            # Resolution 5 open: four control points -> 16 evaluated vertices;
            # resolution 8 cyclic: three control points -> 24 evaluated vertices.
            assert len(values)==40
            values=[values[i]for i in [0,5,10,15,16,24,32]]
        out[c['name']]=[values[0],values[4]]if p['Context Domain']=='CURVE'else values
    ev.to_mesh_clear();bpy.data.objects.remove(o,do_unlink=True);bpy.data.node_groups.remove(g)
    if node=='GeometryNodeTriangulate':bpy.data.meshes.remove(mesh)
    else:bpy.data.curves.remove(mesh)
"""
BAKE_BODY="""
raw=json.loads((D/'bake_case.json').read_text(encoding='utf8'))['mesh'];mesh=bpy.data.meshes.new('baked mesh');mesh.from_pydata(raw['vertices'],raw['edges'],raw['faces'])
o=bpy.data.objects.new('BakeFixture',mesh);bpy.context.scene.collection.objects.link(o)
bpy.context.view_layer.objects.active=o;o.select_set(True)
g=bpy.data.node_groups.new('bake_graph','GeometryNodeTree')
for io in ('INPUT','OUTPUT'):g.interface.new_socket('Geometry',in_out=io,socket_type='NodeSocketGeometry')
src=g.nodes.new('NodeGroupInput');dst=g.nodes.new('NodeGroupOutput');n=g.nodes.new('GeometryNodeBake')
n.bake_items.new('GEOMETRY','Geometry');n.bake_items.new('INT','Count')
mv=g.nodes.new('GeometryNodeSetPosition');mv.inputs['Offset'].default_value=[1,0,0];g.links.new(src.outputs['Geometry'],mv.inputs['Geometry'])
g.links.new(mv.outputs[0],n.inputs['Geometry']);n.inputs['Count'].default_value=37
st=g.nodes.new('GeometryNodeStoreNamedAttribute');st.data_type='INT';st.inputs['Name'].default_value='baked_count';g.links.new(n.outputs['Geometry'],st.inputs['Geometry']);g.links.new(n.outputs['Count'],st.inputs['Value']);g.links.new(st.outputs[0],dst.inputs[0])
mod=o.modifiers.new('bake','NODES');mod.node_group=g
def value(o):
    ev=o.evaluated_get(bpy.context.evaluated_depsgraph_get());m=ev.to_mesh()
    a=[v.value for v in m.attributes['baked_count'].data];assert len(set(a))==1
    r=dict(verts=[list(v.co)for v in m.vertices],count=a[0]);ev.to_mesh_clear();return r
def args(o,mod):return dict(session_uid=o.session_uid,modifier_name=mod.name,bake_id=mod.bakes[0].bake_id)
out['before']=value(o)
mod.bake_target='DISK';mod.bake_directory=str(D/'bakes');bpy.ops.wm.save_as_mainfile(filepath=str(D/'bake.blend'))
assert bpy.ops.object.geometry_node_bake_single(**args(o,mod))=={'FINISHED'}
files=[p for p in (D/'bakes').rglob('*')if p.is_file()]
assert any(p.suffix=='.blob'for p in files)and any(p.suffix=='.json'for p in files)
out['baked']=value(o)
mv.inputs['Offset'].default_value=[9,0,0];n.inputs['Count'].default_value=99
out['changed']=value(o);bpy.ops.wm.save_as_mainfile(filepath=str(D/'bake.blend'));bpy.ops.wm.open_mainfile(filepath=str(D/'bake.blend'));o=bpy.data.objects['BakeFixture'];mod=o.modifiers['bake']
out['reopened']=value(o)
assert bpy.ops.object.geometry_node_bake_delete_single(**args(o,mod))=={'FINISHED'}
out['deleted']=value(o)
"""
def poly_metrics(result,case):
    # Test the actual triangles, source perimeter, assigned corners, area and
    # orientation. Interior diagonals may differ under the native Beauty method.
    from collections import Counter
    if 'verts' not in result:return result
    v=result['verts'];fs=result['faces'];base=case['mesh']['faces'][0]
    def area(f):return sum(v[a][0]*v[b][1]-v[b][0]*v[a][1] for a,b in zip(f,f[1:]+f[:1]))/2
    rings=Counter(tuple(sorted((a,b)))for f in fs for a,b in zip(f,f[1:]+f[:1]))
    boundary=sorted(e for e,n in rings.items()if n==1);wanted=sorted(tuple(sorted(e))for e in zip(base,base[1:]+base[:1]))
    corners=result['attributes']['corner_value'][1]['Float'];faceval=result['attributes']['face_value'][1]['Int']
    pos=0;ok=True
    for f in fs:
        ok=ok and len(f)==3 and corners[pos:pos+len(f)]==[float(v)for v in f];pos+=len(f)
    # Interior centroid coverage in the original simple polygon.
    def inside(x,y):
        return sum((v[a][1]>y)!=(v[b][1]>y) and x<(v[b][0]-v[a][0])*(y-v[a][1])/(v[b][1]-v[a][1])+v[a][0] for a,b in zip(base,base[1:]+base[:1]))%2==1
    centroids=all(inside(sum(v[i][0]for i in f)/3,sum(v[i][1]for i in f)/3)for f in fs)
    return dict(vertices=v,triangles=len(fs),boundary_correct=boundary==wanted,
        all_oriented=all(area(f)*area(base)>0 for f in fs),inside=centroids,
        signed_area=sum(area(f)for f in fs),edge_count=len(rings),nonmanifold=sum(n>2 for n in rings.values()),
        corner_values_correct=ok,face_values=faceval)
def main():
    exe=ROOT/'target/codex_w2_nodes/debug/examples/codex_w2_nodes_r3.exe'
    if '--built'not in sys.argv:subprocess.run(['cargo','build','--offline','--profile','test','--jobs','2','--target-dir','target/codex_w2_nodes','-p','aether_nodes','--example','codex_w2_nodes_r3'],cwd=ROOT,check=True)
    else:
        files=list((ROOT/'crates/aether_nodes/src').rglob('*.rs'))+[ROOT/'crates/aether_nodes/examples/codex_w2_nodes_r3.rs']
        if not exe.exists()or any(p.stat().st_mtime_ns>exe.stat().st_mtime_ns for p in files):raise SystemExit('native binary missing or obsolete')
    def native(x,*args):return json.loads(subprocess.check_output([exe,*args],input=json.dumps(x),encoding='utf8',text=True,cwd=ROOT))
    fixture=cases();bake=bake_case()
    with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='codex_w2_r3_')as d:
        d=Path(d);(d/'cases.json').write_text(json.dumps(fixture),encoding='utf8');(d/'bake_case.json').write_text(json.dumps(bake),encoding='utf8')
        oracle=blender(d,BODY);bo=blender(d,BAKE_BODY);actual=native(fixture)
        initial=native(bake,'bake-create');snapshot=initial.pop('snapshot');file=d/'native_bake.json';file.write_text(json.dumps(snapshot,allow_nan=False),encoding='utf8')
        ar={**initial,**native(dict(case=bake,snapshot=json.loads(file.read_bytes())),'bake-reopen')}
        snapshot_sha=hashlib.sha256(file.read_bytes()).hexdigest()
    rows={}
    for c in fixture:
        k=c['name'];b=oracle[k];a=actual[k];ng=c['node']=='GeometryNodeTriangulate'
        if ng:
            qa,qb=poly_metrics(a,c),poly_metrics(b,c);err=error(qa,qb)
            if not all(qa.get(x,False)and qb.get(x,False)for x in ('boundary_correct','all_oriented','inside','corner_values_correct')):err=math.inf
        else:err=error(a,b)
        rows[k]=dict(bl_idname=c['node'],parameters=c,rust=a,blender=b,max_abs_error=err if math.isfinite(err)else None,tolerance=2e-6,
            status=('QUALITY_COMPARISON'if ng else'EXACT_MATCH'if err==0 else'NUMERICAL_MATCH')if err<=2e-6 else'FAILED',passed=err<=2e-6,
            limits='Projected triangulation quality, preserved winding and attributes; not identical internal diagonals.'if ng else'Legacy poly splines exposed as real curve component; field observed on control point (or first point of each spline).')
    for k in bo:
        e=error(ar[k],bo[k]);rows['bake.'+k]=dict(bl_idname='GeometryNodeBake',parameters={'phase':k,'snapshot_sha256':snapshot_sha},rust=ar[k],blender=bo[k],
            max_abs_error=e if math.isfinite(e)else None,tolerance=1e-6,status='EXACT_MATCH'if e==0 else'NUMERICAL_MATCH'if e<=1e-6 else'FAILED',passed=e<=1e-6,
            limits='Actual reference disk bake/delete and blend reopen; native snapshot via serde interchange and fresh Rust process. No claim Blender .blob binary compatibility.')
    report=dict(blender='5.2.2 LTS',hash=HASH,native_sha256=hashlib.sha256(exe.read_bytes()).hexdigest(),passed=sum(c['passed']for c in rows.values()),failed=sum(not c['passed']for c in rows.values()),cases=rows)
    (ROOT/'mapping/codex_w2_nodes_r3_parity_report.json').write_text(json.dumps(report,indent=2,allow_nan=False)+'\n',encoding='utf8')
    print(report['passed'],report['failed'],[(k,c['max_abs_error'])for k,c in rows.items()if not c['passed']]);sys.exit(bool(report['failed']))
if __name__=='__main__':main()
