"""Blender matrix, rotation and color FunctionNode probes (actual GN field evaluation)."""
import hashlib,json,math,sys,subprocess,tempfile
from pathlib import Path
from codex_common import ROOT,HASH,blender
from verify_codex_w2_nodes import error
EXE=ROOT/'target/codex_w2_nodes/debug/examples/codex_w2_nodes_r4.exe'
def typed(x):
    if isinstance(x,dict):return x
    if isinstance(x,bool):return {'Bool':x}
    if isinstance(x,str):return {'Text':x}
    if isinstance(x,int):return {'Float':float(x)}
    if isinstance(x,float):return {'Float':x}
    return {'Vec3':x}
def make(label,node,sockets=None,props=None,out=None,metric='direct',candidate=None):
    sockets=sockets or{};props=props or{}
    aliases={'mode':'Mode','axis':'Axis','pivot_axis':'Pivot Axis','primary_axis':'Primary Axis Mode','secondary_axis':'Secondary Axis Mode','rotation_type':'Rotation Type','space':'Space','rotation_space':'Rotation Space'}
    p={aliases[k]:typed(v)for k,v in props.items() if k in aliases}
    p.update({k:typed(v)for k,v in sockets.items()})
    if out:p['Output']=typed(out)
    c=dict(name=label,node='FunctionNode'+node,properties=props,sockets=sockets,output=out,metric=metric,native=p)
    if candidate is not None:c['candidate']=candidate
    return c
def mat(values):return {'Matrix4':values}
def quat(values):return {'Quat':values}
def color(values):return {'Color':values}
def cases():
    cases=[]
    add=cases.append
    ident=[1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.]
    affine=[1.5,.25,-.5,2.,-.75,2.,.25,-3.,.5,.75,1.25,4.,0.,0.,0.,1.]
    perspective=[1.5,.25,-.5,2.,-.75,2.,.25,-3.,.5,.75,1.25,4.,.125,-.25,.375,2.]
    singular=[1.,2.,3.,1.,2.,4.,6.,2.,0.,2.,1.,3.,0.,0.,0.,1.]
    rank2=[1.,2.,3.,.5,0.,0.,0.,2.,.25,-1.,2.,3.,0.,0.,0.,1.]
    zero=[0.]*16
    other=[-1.,.5,2.,0.,2.,3.,4.,1.,-2.,.5,1.,2.,.25,.5,-.75,1.]
    matrix_cases=[('identity',ident),('affine',affine),('perspective',perspective),('singular',singular)]
    for name,m in matrix_cases:
        add(make('matrix.combine.'+name,'CombineMatrix',{f'Column {c+1} Row {r+1}':m[4*r+c]for c in range(4)for r in range(4)}))
        add(make('matrix.det.'+name,'MatrixDeterminant',{'Matrix':mat(m)}))
        add(make('matrix.inverse.'+name,'InvertMatrix',{'Matrix':mat(m)},out='Matrix'))
        add(make('matrix.invertible.'+name,'InvertMatrix',{'Matrix':mat(m)},out='Invertible'))
        add(make('matrix.multiply.'+name,'MatrixMultiply',{'Matrix':mat(m),'Matrix_001':mat(other)}))
        add(make('matrix.transpose.'+name,'TransposeMatrix',{'Matrix':mat(m)}))
    for c in range(4):
        for r in range(4):
            out=f'Column {c+1} Row {r+1}'
            add(make(f'matrix.separate.{c}.{r}','SeparateMatrix',{'Matrix':mat(perspective)},out=out))
    for name,m in [('affine',affine),('perspective',perspective),('negative_w',perspective[:12]+[-.125,.25,-.375,-2.])]:
        for node,vec in [('ProjectPoint','Vector'),('TransformPoint','Vector'),('TransformDirection','Direction')]:
            add(make('matrix.'+node+'.'+name,node,{vec:[.5,-1.25,2.], 'Transform':mat(m)}))
    q1=[.75,.25,-.25,.25]
    q2=[-.25,.25,.5,-.75]
    for name,s in [('positive',[2.,.5,3.]),('negative',[-2.,.5,3.]),('zero',[0.,2.,1.])]:
        add(make('matrix.transform.combine.'+name,'CombineTransform',{'Translation':[1.,2.,-3.],'Rotation':quat(q1),'Scale':s}))
    pos=[0.,-2.,0.,3.,.5,0.,0.,-1.,0.,0.,3.,2.,0.,0.,0.,1.]
    neg=[0.,-2.,0.,3.,-.5,0.,0.,-1.,0.,0.,3.,2.,0.,0.,0.,1.]
    for name,m in [('positive',pos),('negative',neg),('shear',affine)]:
        for out in ('Translation','Rotation','Scale'):
            add(make('matrix.transform.separate.'+name+'.'+out,'SeparateTransform',{'Transform':mat(m)},out=out,metric='quat'if out=='Rotation'else'direct'))
    for name,m in [('affine',affine),('rank2',rank2),('zero',zero),('repeated',ident)]:
        for out in ('U','S','V'):
            add(make('matrix.svd.'+name+'.'+out,'MatrixSVD',{'Matrix':mat(m)},out=out,metric='svd'))
    for i,angle in enumerate([0.,.75,-1.5,3.25]):
        axis=[.2,1.5,-.4]if i else [0.,0.,0.]
        add(make(f'rotation.axis_angle.{i}','AxisAngleToRotation',{'Axis':axis,'Angle':angle},metric='quat'))
    for name,e in [('zero',[0.,0.,0.]),('general',[.4,-.8,1.2]),('gimbal',[.4,math.pi/2,-.8])]:
        add(make('rotation.euler.'+name,'EulerToRotation',{'Euler':e},metric='quat'))
    for name,q in [('general',q1),('negative',q2),('zero',[0.,0.,0.,0.]),('identity',[1.,0.,0.,0.]),('negative_identity',[-1.,0.,0.,0.])]:
        add(make('rotation.quaternion.'+name,'QuaternionToRotation',{k:v for k,v in zip('WXYZ',q)},metric='quat'))
        add(make('rotation.invert.'+name,'InvertRotation',{'Rotation':quat(q)},metric='quat'))
        add(make('rotation.vector.'+name,'RotateVector',{'Rotation':quat(q),'Vector':[.5,-1.25,2.]}))
        for out in ('Axis','Angle'):
            add(make('rotation.axis_angle_from.'+name+'.'+out,'RotationToAxisAngle',{'Rotation':quat(q)},out=out))
        add(make('rotation.euler_from.'+name,'RotationToEuler',{'Rotation':quat(q)}))
        for out in 'WXYZ':
            add(make('rotation.quaternion_from.'+name+'.'+out,'RotationToQuaternion',{'Rotation':quat(q)},out=out))
    for space in ('GLOBAL','LOCAL'):
        add(make('rotation.rotate.'+space,'RotateRotation',{'Rotation':quat(q1),'Rotate By':quat(q2)},props={'rotation_space':space},metric='quat'))
    for space in ('OBJECT','LOCAL'):
        for ty in ('EULER','AXIS_ANGLE'):
            inp={'Rotation':[.2,-.6,.8]}
            if ty=='EULER':inp['Rotate By']=[-.8,.2,.3]
            else:inp.update(Axis=[.2,1.5,-.4],Angle=.8)
            add(make('rotation.rotate_euler.'+space+'.'+ty,'RotateEuler',inp,props={'rotation_type':ty,'space':space}))
    for main in 'XYZ':
        for pivot in ('AUTO','X','Y','Z'):
            for node,rot in [('AlignEulerToVector',[.2,-.6,.8]),('AlignRotationToVector',quat(q1))]:
                add(make(f'rotation.{node}.{main}.{pivot}',node,{'Rotation':rot,'Vector':[.7,-1.2,2.4],'Factor':.35},props={'axis':main,'pivot_axis':pivot},metric='quat'if node=='AlignRotationToVector'else'direct'))
    for name,v,factor in [('zero',[0.,0.,0.],1.),('antiparallel',[0.,0.,-1.],1.),('factor0',[1.,2.,3.],0.)]:
        add(make('rotation.align.degenerate.'+name,'AlignRotationToVector',{'Rotation':quat([1.,0.,0.,0.]),'Vector':v,'Factor':factor},props={'axis':'Z','pivot_axis':'AUTO'},metric='quat'))
    for p in 'XYZ':
        for s in 'XYZ':
            add(make(f'rotation.axes.{p}.{s}','AxesToRotation',{'Primary Axis':[.7,-1.2,2.4],'Secondary Axis':[1.5,.2,.7]},props={'primary_axis':p,'secondary_axis':s},metric='quat'))
    for name,a,b in [('both_zero',[0.,0.,0.],[0.,0.,0.]),('primary_zero',[0.,0.,0.],[1.,2.,3.]),('secondary_zero',[1.,2.,3.],[0.,0.,0.]),('parallel',[1.,2.,3.],[2.,4.,6.])]:
        add(make('rotation.axes.'+name,'AxesToRotation',{'Primary Axis':a,'Secondary Axis':b},props={'primary_axis':'Z','secondary_axis':'X'},metric='quat'))
    for mode in ('RGB','HSV','HSL'):
        for name,c in [('mixed',[.17,.65,.42,.3]),('gray',[.3,.3,.3,1.]),('hdr',[1.25,.65,2.5,.7])]:
            add(make('color.combine.'+mode+'.'+name,'CombineColor',dict(zip(('Red','Green','Blue','Alpha'),c)),props={'mode':mode}))
            for out in ('Red','Green','Blue','Alpha'):
                add(make('color.separate.'+mode+'.'+name+'.'+out,'SeparateColor',{'Color':color(c)},props={'mode':mode},out=out))
    # Typed property-backed constants (not fake input sockets).
    for label,node,property,value,vtype in (
        ('bool.true','InputBool','boolean',True,'Bool'),('bool.false','InputBool','boolean',False,'Bool'),
        ('int.exact','InputInt','integer',16777221,'Int'),('int.min','InputInt','integer',-2147483648,'Int'),
        ('color','InputColor','value',[.05,.3,.75,.2],'Color'),('rotation','InputRotation','rotation_euler',[.6,-.3,1.1],'Vec3'),
        ('vector','InputVector','vector',[-.7,.3,1.25],'Vec3'),
        ('unicode','InputString','string','\u00e9ABC\u03a9','Text'),('empty','InputString','string','','Text')):
        c=make('constant.'+label,node,props={property:value},metric='quat'if node=='InputRotation'else'direct',candidate=value if node=='InputString'else None)
        c['native']['Value']={vtype:value};add(c)
    add(make('string.linebreak','InputSpecialCharacters',out='Line Break',candidate='\n'))
    add(make('string.tab','InputSpecialCharacters',out='Tab',candidate='\t'))
    return cases
BODY="""
for c in json.loads((D/'cases.json').read_text(encoding='utf8')):
    m=bpy.data.meshes.new('source');m.from_pydata([(0,0,0)],[],[])
    o=bpy.data.objects.new('source',m);bpy.context.scene.collection.objects.link(o)
    g=bpy.data.node_groups.new('function_probe','GeometryNodeTree')
    for io in ('INPUT','OUTPUT'):g.interface.new_socket('Geometry',in_out=io,socket_type='NodeSocketGeometry')
    o.modifiers.new('probe','NODES').node_group=g;src=g.nodes.new('NodeGroupInput').outputs[0];dst=g.nodes.new('NodeGroupOutput').inputs[0]
    n=g.nodes.new(c['node'])
    for k,v in c['properties'].items():setattr(n,k,v)
    for k,v in c['sockets'].items():
        candidates=[s for s in n.inputs if s.enabled and (s.identifier==k or s.name==k)]
        if len(candidates)>1:candidates=[s for s in candidates if s.identifier==k]
        assert len(candidates)==1,(c['name'],k,[(s.name,s.identifier)for s in n.inputs if s.enabled])
        socket=candidates[0]
        if isinstance(v,dict):
            if 'Matrix4'in v:
                lit=g.nodes.new('FunctionNodeCombineMatrix')
                for col in range(4):
                    for row in range(4):lit.inputs[f'Column {col+1} Row {row+1}'].default_value=v['Matrix4'][4*row+col]
            elif 'Quat'in v:
                lit=g.nodes.new('FunctionNodeQuaternionToRotation')
                for key,val in zip('WXYZ',v['Quat']):lit.inputs[key].default_value=val
            elif 'Color'in v:
                lit=g.nodes.new('FunctionNodeCombineColor')
                for key,val in zip(('Red','Green','Blue','Alpha'),v['Color']):lit.inputs[key].default_value=val
            else:raise AssertionError(v)
            g.links.new(lit.outputs[0],socket)
        else:socket.default_value=v
    output=next(s for s in n.outputs if s.enabled and (s.identifier==c['output'] or s.name==c['output']))if c['output']else n.outputs[0]
    kinds={'NodeSocketInt':'INT','NodeSocketFloat':'FLOAT','NodeSocketBool':'BOOLEAN','NodeSocketVector':'FLOAT_VECTOR','NodeSocketString':'STRING','NodeSocketColor':'FLOAT_COLOR','NodeSocketRotation':'QUATERNION','NodeSocketMatrix':'FLOAT4X4'}
    t=kinds.get(output.bl_idname)
    if t is None:
        t=next((v for k,v in kinds.items()if output.bl_idname.startswith(k)),None)
    assert t is not None,(c['name'],output.bl_idname)
    string_result=t=='STRING'
    if string_result:
        cmp=g.nodes.new('FunctionNodeCompare');cmp.data_type='STRING';cmp.operation='EQUAL'
        available=[s for s in cmp.inputs if s.enabled];g.links.new(output,available[0]);available[1].default_value=c['candidate']
        wrong=g.nodes.new('FunctionNodeCompare');wrong.data_type='STRING';wrong.operation='EQUAL'
        available2=[s for s in wrong.inputs if s.enabled];g.links.new(output,available2[0]);available2[1].default_value=c['candidate']+'?'
        output=cmp.outputs[0];t='BOOLEAN'
    store=g.nodes.new('GeometryNodeStoreNamedAttribute');store.data_type=t;store.domain='POINT';store.inputs['Name'].default_value='check'
    g.links.new(src,store.inputs['Geometry']);g.links.new(output,store.inputs['Value'])
    last=store.outputs[0]
    if string_result:
        neg=g.nodes.new('GeometryNodeStoreNamedAttribute');neg.data_type='BOOLEAN';neg.domain='POINT';neg.inputs['Name'].default_value='check_wrong'
        g.links.new(last,neg.inputs['Geometry']);g.links.new(wrong.outputs[0],neg.inputs['Value']);last=neg.outputs[0]
    g.links.new(last,dst)
    ev=o.evaluated_get(bpy.context.evaluated_depsgraph_get());a=ev.to_mesh();item=a.attributes['check'].data[0]
    if t=='FLOAT_VECTOR':v=list(item.vector)
    elif t=='FLOAT_COLOR':v=list(item.color)
    elif t=='QUATERNION':v=list(item.value)
    elif t=='FLOAT4X4':v=[x for row in item.value for x in row]
    else:v=item.value
    out[c['name']]={'candidate':c['candidate'],'equals_candidate':bool(v),'equals_distinct':bool(a.attributes['check_wrong'].data[0].value)}if string_result else v
    ev.to_mesh_clear();bpy.data.objects.remove(o,do_unlink=True);bpy.data.node_groups.remove(g);bpy.data.meshes.remove(m)
"""
def svd_metrics(m,u,s,v):
    if not(isinstance(u,list)and isinstance(s,list)and isinstance(v,list)and len(u)==16 and len(s)==3 and len(v)==16):return math.inf
    if any(not isinstance(x,(int,float))or not math.isfinite(x)for x in u+s+v):return math.inf
    reconstructed=[sum(u[4*r+k]*s[k]*v[4*c+k]for k in range(3))for r in range(3)for c in range(3)]
    orig=[m[4*r+c]for r in range(3)for c in range(3)]
    uv=[max(abs(sum(a[4*k+r]*a[4*k+c]for k in range(3))-(r==c))for r in range(3)for c in range(3))for a in (u,v)]
    homogeneous=max(abs(a[k]-(1. if k==15 else 0.))for a in (u,v)for k in (3,7,11,12,13,14,15))
    return max(error(reconstructed,orig),*uv,max(0.,-min(s)),homogeneous)
def main():
    source=cases()
    only='--oracle-only'in sys.argv
    a={}
    if not only:
        if '--built'not in sys.argv:raise SystemExit('Build R5 under linker token, then run --built')
        tracked=list((ROOT/'crates/aether_nodes/src').rglob('*.rs'))+[ROOT/'crates/aether_nodes/examples/codex_w2_nodes_r4.rs']
        if not EXE.exists()or any(p.stat().st_mtime_ns>EXE.stat().st_mtime_ns for p in tracked):raise SystemExit('native binary missing or obsolete')
        a=json.loads(subprocess.check_output([EXE],input=json.dumps(source),encoding='utf8',text=True,cwd=ROOT))
        for c in source:
            if 'candidate'in c:c['candidate']=a[c['name']]if isinstance(a[c['name']],str)else ''
    with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='codex_w2_r5_')as d:
        d=Path(d);(d/'cases.json').write_text(json.dumps(source),encoding='utf8');o=blender(d,BODY)
    assert o.keys()=={c['name']for c in source}
    if only:
        print('Blender real cases:',len(o))
        print({k:v for k,v in o.items()if k.startswith(('matrix.svd.','matrix.transform.separate.','rotation.axis_angle_from.zero','rotation.quaternion.zero','rotation.euler_from.','string.'))})
        return
    assert a.keys()==o.keys()
    rows={}
    for c in source:
        k=c['name'];metric=c['metric'];tol=3e-6
        if 'candidate'in c:e=0. if isinstance(a[k],str)and o[k]=={'candidate':a[k],'equals_candidate':True,'equals_distinct':False}else math.inf
        elif metric=='quat':
            e=min(error(a[k],o[k]),error(a[k],[-x for x in o[k]]))
        elif metric=='svd':
            key=k.rsplit('.',1)[0];m=c['sockets']['Matrix']['Matrix4']
            e=max(svd_metrics(m,*(a[key+'.'+q]for q in 'USV')),svd_metrics(m,*(o[key+'.'+q]for q in 'USV')),error(sorted(a[key+'.S']),sorted(o[key+'.S']))if isinstance(a[key+'.S'],list)else math.inf)
            tol=2e-5
        else:e=error(a[k],o[k])
        rows[k]=dict(bl_idname=c['node'],parameters=c,rust=a[k],blender=o[k],max_abs_error=e if math.isfinite(e)else None,tolerance=tol,
            status='QUALITY_COMPARISON'if metric=='svd'and e<=tol else'EXACT_MATCH'if e==0 else'NUMERICAL_MATCH'if e<=tol else'FAILED',passed=e<=tol,
            limits='SVD reconstruction U diag(S) V^T, orthogonality and singular value multiset; sign/order of basis not asserted.'if metric=='svd'else'Quaternion sign invariant for rotation-valued output, component values otherwise compared directly.'if metric=='quat'else'Actual Blender socket output through Store Named Attribute (STRING equal witness when applicable).')
    report=dict(blender='5.2.2 LTS',hash=HASH,native_sha256=hashlib.sha256(EXE.read_bytes()).hexdigest(),passed=sum(c['passed']for c in rows.values()),failed=sum(not c['passed']for c in rows.values()),cases=rows)
    (ROOT/'mapping/codex_w2_nodes_r5_parity_report.json').write_text(json.dumps(report,indent=2,allow_nan=False)+'\n',encoding='utf8')
    print(report['passed'],report['failed'],[(k,c['max_abs_error'])for k,c in rows.items()if not c['passed']]);sys.exit(bool(report['failed']))
if __name__=='__main__':main()

