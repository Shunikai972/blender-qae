"""Blender 5.2.2 node modifier differential and independent live inventory of all 564 classes."""
from pathlib import Path
import collections, hashlib, json, math, os, subprocess, sys, tempfile, time
from codex_common import ROOT, HASH, blender

NODE='GeometryNode'
def mesh():
    return dict(vertices=[[0,0,0],[1.5,0,.2],[0,2,.1],[1.5,2,.5],[3,-.25,0],[4,-.25,0],[4,3,1]],
        edges=[[0,1],[1,3],[3,0],[0,2],[2,3],[4,5]],faces=[[0,1,3],[0,3,2]],
        attributes=[
        dict(name='point_mask',domain='POINT',values={'Bool':[True,False,True,True,False,True,False]}),
        dict(name='edge_mask',domain='EDGE',values={'Bool':[True,False,False,False,True,True]}),
        dict(name='face_mask',domain='FACE',values={'Bool':[False,True]}),
        dict(name='corner_mask',domain='CORNER',values={'Bool':[True,False,True,False,False,True]}),
        dict(name='point_val',domain='POINT',values={'Int':[1,16777219,-4,9,10,12,17]}),
        dict(name='edge_val',domain='EDGE',values={'Float':[.5,-1,1.5,2.,4.,8.]}),
        dict(name='face_val',domain='FACE',values={'Vec3':[[1.,2.,3.],[.25,.5,1.]]}),
        dict(name='corner_val',domain='CORNER',values={'Float':[2.,4.,6.,8.,10.,12.]})])
def case(label,node,**s):
    return dict(name=label,node=NODE+node,mesh=mesh(),sockets=s)
def fixtures():
    out=[]
    for d in ('POINT','EDGE','FACE'):
        for mode in ('ALL','EDGE_FACE','ONLY_FACE'):
            out.append(case(f'delete.{d}.{mode}','DeleteGeometry',Domain={'Text':d},Mode={'Text':mode},Selection={'Text':d.lower()+'_mask'}))
        for inverted in (False,True):
            out.append(case(f'separate.{d}.{inverted}','SeparateGeometry',Domain={'Text':d},Selection={'Text':d.lower()+'_mask'},Inverted={'Bool':inverted}))
    for d,kind,v in [('POINT','INT',{'Int':16777223}),('EDGE','BOOLEAN',{'Bool':True}),('FACE','FLOAT_VECTOR',{'Vec3':[-2.25,3.,.75]}),('CORNER','FLOAT',{'Float':.875})]:
        for sel in (True,False):
            out.append(case(f'store.{d}.{sel}','StoreNamedAttribute',Domain={'Text':d},Selection={'Text':d.lower()+'_mask'} if sel else {'Bool':False},Name={'Text':'new_field'},**{'Data Type':{'Text':kind}},Value=v))
    out.append(case('store.existing.masked','StoreNamedAttribute',Domain={'Text':'CORNER'},Name={'Text':'corner_val'},Selection={'Text':'corner_mask'},Value={'Float':19.5},**{'Data Type':{'Text':'FLOAT'}}))
    out.append(case('store.field.adapt','StoreNamedAttribute',Domain={'Text':'CORNER'},Name={'Text':'copied_vec'},Selection={'Bool':True},Value={'Text':'face_val'},**{'Data Type':{'Text':'FLOAT_VECTOR'}}))
    for k in ('Point Count','Edge Count','Face Count','Face Corner Count'):
        out.append(case('domain.'+k,'AttributeDomainSize',Output={'Text':k}))
    for d in ('POINT','EDGE','FACE'):
        for amount in (2,0):
            out.append(case(f'duplicate.{d}.{amount}','DuplicateElements',Domain={'Text':d},Selection={'Text':d.lower()+'_mask'},Amount={'Int':amount},**{'Duplicate Index Name':{'Text':'duplicate_index'}}))
    for selection in (False,True,'edge_mask'):
        out.append(case(f'split.{selection}','SplitEdges',Selection={'Text':selection}if isinstance(selection,str)else {'Bool':selection}))
    for mode in ('matching','missing','promote'):
        c=case('join.'+mode,'JoinGeometry');sec=mesh();sec['vertices']=[[p[0]+5.0,p[1],p[2]]for p in sec['vertices']]
        if mode=='missing':sec['attributes']=sec['attributes'][::2]
        if mode=='promote':
            sec['attributes']=[a for a in sec['attributes']if a['name']!='face_val']
            sec['attributes'].append(dict(name='face_val',domain='POINT',values={'Float':[.5,1.5,2.5,3.5,4.5,5.5,6.5]}))
        c['other']=sec;out.append(c)
    def link(port,node=None):return {'source':'link','value':{'node':node,'port':port}}
    def literal(v):return {'source':'literal','value':v}
    def catalog(ident,node,inputs,outputs):
        return dict(id=ident,operation={'op':'catalog','bl_idname':NODE+node,'outputs':outputs},sockets=inputs)
    child=dict(inputs={'Geometry':'Geometry','Offset':'Vec3','Value':'Int'},nodes=[
        catalog('store','StoreNamedAttribute',{'Geometry':link('Geometry'),'Value':link('Value'),'Name':literal({'Text':'nested_value'}),'Data Type':literal({'Text':'INT'})},{'Geometry':{'kind':'Geometry'}}),
        catalog('move','SetPosition',{'Geometry':link('Geometry','store'),'Offset':link('Offset')},{'Geometry':{'kind':'Geometry'}}),
        catalog('size','AttributeDomainSize',{'Geometry':link('Geometry','move')},{'Count':{'kind':'Int','selector':'Point Count'}})
    ],outputs={'Geometry':{'node':'move','port':'Geometry'},'Count':{'node':'size','port':'Count'}})
    for i,offset in enumerate(([1.,-2.,.25],[-1.5,.75,2.])):
        c=case('nested_group.'+str(i),'Group');c['graph']=dict(inputs={'Geometry':'Geometry'},nodes=[
            dict(id='nested',operation={'op':'group','graph':child},sockets={'Geometry':link('Geometry'),'Offset':literal({'Vec3':offset}),'Value':literal({'Int':16777223+i})}),
            catalog('delete','DeleteGeometry',{'Geometry':link('Geometry','nested'),'Domain':literal({'Text':'FACE'}),'Mode':literal({'Text':'ONLY_FACE'}),'Selection':literal({'Text':'face_mask'})},{'Geometry':{'kind':'Geometry'}})
        ],outputs={'Geometry':{'node':'delete','port':'Geometry'},'Count':{'node':'nested','port':'Count'}})
        c['group_offset']=offset;c['group_value']=16777223+i;out.append(c)
    for iterations in (0,1,3):
        body=dict(inputs={'Geometry':'Geometry'},nodes=[catalog('move','SetPosition',{'Geometry':link('Geometry'),'Offset':literal({'Vec3':[1.25,-2.,.5]})},{'Geometry':{'kind':'Geometry'}})],
            outputs={'Geometry':{'node':'move','port':'Geometry'}})
        c=case('repeat_graph.'+str(iterations),'RepeatOutput');c['graph']=dict(inputs={'Geometry':'Geometry'},nodes=[
            dict(id='repeat',operation={'op':'repeat','iterations':iterations,'graph':body},sockets={'Geometry':link('Geometry')}),
            catalog('size','AttributeDomainSize',{'Geometry':link('Geometry','repeat')},{'Count':{'kind':'Int','selector':'Point Count'}})
        ],outputs={'Geometry':{'node':'repeat','port':'Geometry'},'Count':{'node':'size','port':'Count'}})
        c['iterations']=iterations;out.append(c)
    for d in ('POINT','EDGE','FACE'):
        c=case('foreach_graph.'+d,'ForeachGeometryElementOutput');c['mesh']['attributes']=[a for a in c['mesh']['attributes']if a['name'] in ('point_val',d.lower()+'_mask')]
        body=dict(inputs={'Element':'Geometry'},nodes=[catalog('move','SetPosition',{'Geometry':link('Element'),'Offset':literal({'Vec3':[.25,-1.,2.]})},{'Geometry':{'kind':'Geometry'}})],
            outputs={'Geometry':{'node':'move','port':'Geometry'}})
        c['graph']=dict(inputs={'Geometry':'Geometry'},nodes=[
            dict(id='foreach',operation={'op':'foreach','domain':d,'graph':body},sockets={'Geometry':link('Geometry'),'Selection':literal({'Text':d.lower()+'_mask'})}),
            catalog('size','AttributeDomainSize',{'Geometry':link('Geometry','foreach')},{'Count':{'kind':'Int','selector':'Point Count'}})
        ],outputs={'Geometry':{'node':'foreach','port':'Geometry'},'Count':{'node':'size','port':'Count'}})
        c['foreach_domain']=d;out.append(c)
    return out

BODY="""
types={'Float':'FLOAT','Int':'INT','Bool':'BOOLEAN','Vec3':'FLOAT_VECTOR'}
back={v:k for k,v in types.items()}
def create(raw,name):
    m=bpy.data.meshes.new(name);m.from_pydata(raw['vertices'],raw['edges'],raw['faces'])
    if len(m.edges)!=len(raw['edges']):raise RuntimeError('invalid fixture edges')
    edge_ids={tuple(sorted(e)):i for i,e in enumerate(raw['edges'])}
    for a in raw['attributes']:
        typ,vals=next(iter(a['values'].items()));d=a['domain'];dst=m.attributes.new(a['name'],types[typ],d)
        if d=='EDGE':vals=[vals[edge_ids[tuple(sorted(e.vertices))]]for e in m.edges]
        for x,v in zip(dst.data,vals):
            if typ=='Vec3':x.vector=v
            else:x.value=v
    obj=bpy.data.objects.new(name,m);bpy.context.scene.collection.objects.link(obj)
    return obj,m
def result(m,names):
    attrs={}
    for k in names:
        a=m.attributes.get(k)
        if a is not None:
            t=back[a.data_type];attrs[k]=[a.domain,{t:[list(x.vector)if t=='Vec3' else x.value for x in a.data]}]
    return dict(verts=[list(q.co)for q in m.vertices],edges=[list(e.vertices)for e in m.edges],faces=[list(f.vertices)for f in m.polygons],attributes=attrs)
for c in json.loads((D/'cases.json').read_text(encoding='utf8')):
    obj,m=create(c['mesh'],'source')
    g=bpy.data.node_groups.new('w2_case','GeometryNodeTree')
    for d in ('INPUT','OUTPUT'):g.interface.new_socket(name='Geometry',in_out=d,socket_type='NodeSocketGeometry')
    obj.modifiers.new('probe','NODES').node_group=g
    src=g.nodes.new('NodeGroupInput').outputs[0];dst=g.nodes.new('NodeGroupOutput').inputs[0]
    if 'foreach_domain'in c:
        begin=g.nodes.new('GeometryNodeForeachGeometryElementInput');end=g.nodes.new('GeometryNodeForeachGeometryElementOutput');begin.pair_with_output(end);end.domain=c['foreach_domain'];end.generation_items[0].name='Pieces'
        mask=g.nodes.new('GeometryNodeInputNamedAttribute');mask.data_type='BOOLEAN';mask.inputs['Name'].default_value=c['foreach_domain'].lower()+'_mask'
        g.links.new(src,begin.inputs['Geometry']);g.links.new(mask.outputs['Attribute'],begin.inputs['Selection'])
        move=g.nodes.new('GeometryNodeSetPosition');move.inputs['Offset'].default_value=[.25,-1.,2.];g.links.new(begin.outputs['Element'],move.inputs['Geometry']);g.links.new(move.outputs[0],end.inputs['Pieces'])
        size=g.nodes.new('GeometryNodeAttributeDomainSize');size.component='MESH';g.links.new(end.outputs['Pieces'],size.inputs[0]);observe=g.nodes.new('GeometryNodeStoreNamedAttribute');observe.data_type='INT';observe.inputs['Name'].default_value='check_group_count';g.links.new(end.outputs['Pieces'],observe.inputs['Geometry']);g.links.new(size.outputs['Point Count'],observe.inputs['Value']);g.links.new(observe.outputs[0],dst)
        ev=obj.evaluated_get(bpy.context.evaluated_depsgraph_get());m2=ev.to_mesh();names={a['name']for a in c['mesh']['attributes']};answer=result(m2,names);answer['Count']=m2.attributes['check_group_count'].data[0].value;out[c['name']]=answer
        ev.to_mesh_clear();bpy.data.objects.remove(obj,do_unlink=True);bpy.data.node_groups.remove(g);bpy.data.meshes.remove(m);continue
    if 'iterations'in c:
        begin=g.nodes.new('GeometryNodeRepeatInput');end=g.nodes.new('GeometryNodeRepeatOutput');begin.pair_with_output(end)
        begin.inputs['Iterations'].default_value=c['iterations'];g.links.new(src,begin.inputs['Geometry'])
        move=g.nodes.new('GeometryNodeSetPosition');move.inputs['Offset'].default_value=[1.25,-2.,.5];g.links.new(begin.outputs['Geometry'],move.inputs['Geometry']);g.links.new(move.outputs[0],end.inputs['Geometry'])
        size=g.nodes.new('GeometryNodeAttributeDomainSize');size.component='MESH';g.links.new(end.outputs['Geometry'],size.inputs[0])
        observe=g.nodes.new('GeometryNodeStoreNamedAttribute');observe.data_type='INT';observe.domain='POINT';observe.inputs['Name'].default_value='check_group_count';g.links.new(end.outputs['Geometry'],observe.inputs['Geometry']);g.links.new(size.outputs['Point Count'],observe.inputs['Value']);g.links.new(observe.outputs[0],dst)
        ev=obj.evaluated_get(bpy.context.evaluated_depsgraph_get());m2=ev.to_mesh();names={a['name']for a in c['mesh']['attributes']}
        answer=result(m2,names);answer['Count']=m2.attributes['check_group_count'].data[0].value;out[c['name']]=answer
        ev.to_mesh_clear();bpy.data.objects.remove(obj,do_unlink=True);bpy.data.node_groups.remove(g);bpy.data.meshes.remove(m);continue
    if 'graph' in c:
        child=bpy.data.node_groups.new('Actual inner group','GeometryNodeTree')
        for d,k,t in [('INPUT','Geometry','Geometry'),('INPUT','Offset','Vector'),('INPUT','Value','Int'),('OUTPUT','Geometry','Geometry'),('OUTPUT','Count','Int')]:
            child.interface.new_socket(k,in_out=d,socket_type='NodeSocket'+t)
        ci=child.nodes.new('NodeGroupInput');co=child.nodes.new('NodeGroupOutput')
        st=child.nodes.new('GeometryNodeStoreNamedAttribute');st.data_type='INT';st.domain='POINT';st.inputs['Name'].default_value='nested_value'
        child.links.new(ci.outputs['Geometry'],st.inputs['Geometry']);child.links.new(ci.outputs['Value'],st.inputs['Value'])
        move=child.nodes.new('GeometryNodeSetPosition');child.links.new(st.outputs['Geometry'],move.inputs['Geometry']);child.links.new(ci.outputs['Offset'],move.inputs['Offset'])
        size=child.nodes.new('GeometryNodeAttributeDomainSize');size.component='MESH';child.links.new(move.outputs[0],size.inputs[0]);child.links.new(size.outputs['Point Count'],co.inputs['Count']);child.links.new(move.outputs[0],co.inputs['Geometry'])
        group=g.nodes.new('GeometryNodeGroup');group.node_tree=child;g.links.new(src,group.inputs['Geometry']);group.inputs['Offset'].default_value=c['group_offset'];group.inputs['Value'].default_value=c['group_value']
        delete=g.nodes.new('GeometryNodeDeleteGeometry');delete.domain='FACE';delete.mode='ONLY_FACE';named=g.nodes.new('GeometryNodeInputNamedAttribute');named.data_type='BOOLEAN';named.inputs['Name'].default_value='face_mask';g.links.new(group.outputs['Geometry'],delete.inputs['Geometry']);g.links.new(named.outputs['Attribute'],delete.inputs['Selection'])
        observe=g.nodes.new('GeometryNodeStoreNamedAttribute');observe.data_type='INT';observe.domain='POINT';observe.inputs['Name'].default_value='check_group_count';g.links.new(delete.outputs[0],observe.inputs['Geometry']);g.links.new(group.outputs['Count'],observe.inputs['Value']);g.links.new(observe.outputs[0],dst)
        ev=obj.evaluated_get(bpy.context.evaluated_depsgraph_get());m2=ev.to_mesh();names={a['name']for a in c['mesh']['attributes']}|{'nested_value'}
        answer=result(m2,names);answer['Count']=m2.attributes['check_group_count'].data[0].value;out[c['name']]=answer
        ev.to_mesh_clear();bpy.data.objects.remove(obj,do_unlink=True);bpy.data.node_groups.remove(g);bpy.data.node_groups.remove(child);bpy.data.meshes.remove(m);continue
    n=g.nodes.new(c['node']);s={k:next(iter(v.values()))for k,v in c['sockets'].items()}
    names={a['name'] for a in c['mesh']['attributes']}
    if c['node']=='GeometryNodeJoinGeometry':
        other,other_mesh=create(c['other'],'other');info=g.nodes.new('GeometryNodeObjectInfo');info.inputs['Object'].default_value=other
        # Blender puts the newly-created link before the existing one. The
        # AETHER fixture's explicitly ordered sockets Geometry, Geometry_1
        # represent [src, other] in the imported multi-input order.
        g.links.new(info.outputs['Geometry'],n.inputs['Geometry']);g.links.new(src,n.inputs['Geometry'])
        order=sorted(n.inputs['Geometry'].links,key=lambda l:l.multi_input_sort_id,reverse=True)
        assert [l.from_node for l in order]==[src.node,info], 'unexpected Blender multi-input order'
        g.links.new(n.outputs['Geometry'],dst);names.update(a['name']for a in c['other']['attributes'])
    elif c['node']=='GeometryNodeAttributeDomainSize':
        n.component='MESH';g.links.new(src,n.inputs['Geometry'])
        # Observe the actual integer socket with a named point attribute, not a reconstruction.
        st=g.nodes.new('GeometryNodeStoreNamedAttribute');st.data_type='INT';st.domain='POINT'
        st.inputs['Name'].default_value='check';g.links.new(src,st.inputs['Geometry']);g.links.new(n.outputs[s['Output']],st.inputs['Value'])
        g.links.new(st.outputs[0],dst)
    else:
        if 'Domain'in s:n.domain=s['Domain']
        g.links.new(src,n.inputs['Geometry' if c['node']!='GeometryNodeSplitEdges' else 'Mesh'])
        if c['node']=='GeometryNodeDeleteGeometry':n.mode=s['Mode']
        if c['node']=='GeometryNodeStoreNamedAttribute':
            n.data_type=s['Data Type'];n.inputs['Name'].default_value=s['Name'];names.add(s['Name'])
        for k in ('Selection','Value','Amount'):
            if k not in s:continue
            val=s[k]
            if isinstance(val,str):
                nm=g.nodes.new('GeometryNodeInputNamedAttribute')
                nm.data_type='BOOLEAN' if k=='Selection' else 'INT' if k=='Amount' else s['Data Type']
                nm.inputs['Name'].default_value=val;g.links.new(nm.outputs['Attribute'],n.inputs[k])
            else:n.inputs[k].default_value=val
        if c['node']=='GeometryNodeDuplicateElements':
            store=g.nodes.new('GeometryNodeStoreNamedAttribute');store.data_type='INT';store.domain=s['Domain'];store.inputs['Name'].default_value=s['Duplicate Index Name'];names.add(s['Duplicate Index Name'])
            g.links.new(n.outputs['Geometry'],store.inputs['Geometry']);g.links.new(n.outputs['Duplicate Index'],store.inputs['Value']);g.links.new(store.outputs[0],dst)
        else:g.links.new(n.outputs['Inverted' if s.get('Inverted') else 'Selection' if c['node']=='GeometryNodeSeparateGeometry' else 'Mesh' if c['node']=='GeometryNodeSplitEdges' else 'Geometry'],dst)
    ev=obj.evaluated_get(bpy.context.evaluated_depsgraph_get());out_mesh=ev.to_mesh()
    out[c['name']]={'int':out_mesh.attributes['check'].data[0].value}if c['node']=='GeometryNodeAttributeDomainSize' else result(out_mesh,names)
    ev.to_mesh_clear();bpy.data.objects.remove(obj,do_unlink=True);bpy.data.node_groups.remove(g);bpy.data.meshes.remove(m)
    if c['node']=='GeometryNodeJoinGeometry':bpy.data.objects.remove(other,do_unlink=True);bpy.data.meshes.remove(other_mesh)
"""

def normalize(v):
    if 'verts' not in v:return v
    # Retain exact point order and face winding; align undirected edge row attributes.
    order=sorted(range(len(v['edges'])),key=lambda i:sorted(v['edges'][i]))
    v=dict(v,edges=[sorted(v['edges'][i])for i in order],attributes=dict(v['attributes']))
    for k,a in v['attributes'].items():
        if a[0]=='EDGE':
            ty,vals=next(iter(a[1].items()));v['attributes'][k]=[a[0],{ty:[vals[i]for i in order]}]
    return v
def error(a,b):
    if isinstance(a,dict)and isinstance(b,dict)and a.keys()==b.keys():return max((error(a[k],b[k])for k in a),default=0.)
    if isinstance(a,(list,tuple))and isinstance(b,(list,tuple))and len(a)==len(b):return max((error(x,y)for x,y in zip(a,b)),default=0.)
    if (type(a)==float and type(b)in (float,int))or(type(b)==float and type(a)in (float,int)):return abs(a-b)
    return 0. if type(a)==type(b)and a==b else math.inf

def ledger(new_rows):
    """Prior evidence is classified explicitly as partial, never inferred from dispatch."""
    mp=ROOT/'mapping';reg=mp/'nodes.json';entries=json.loads(reg.read_bytes())['runtime_nodes']
    prior=collections.defaultdict(list)
    def cite(n,file,k,st):prior[n].append(dict(report=file,case=k,status=st))
    f='codex_geometry_nodes_parity_report.json'
    for k,c in json.loads((mp/f).read_bytes())['cases'].items():cite(c['bl_idname'],f,k,c['status'])
    f='codex_nodes_parity_report.json'
    for k,c in json.loads((mp/f).read_bytes())['cases'].items():cite(NODE+k,f,k,'NUMERICAL_MATCH' if c['pass'] else 'FAILED')
    f='codex_fields_zones_parity_report.json'
    aliases={'Capture Attribute':'GeometryNodeCaptureAttribute','Foreach Geometry Element':'GeometryNodeForeachGeometryElementOutput','Repeat Zone':'GeometryNodeRepeatOutput','Simulation Zone':'GeometryNodeSimulationOutput','Nested Simulation Zone':'GeometryNodeSimulationOutput','Attribute Statistic on CURVE':'GeometryNodeAttributeStatistic','Attribute Statistic on INSTANCE':'GeometryNodeAttributeStatistic'}
    for c in json.loads((mp/f).read_bytes())['cases']:
        n=aliases.get(c['functionality'],c['functionality']);cite(n,f,c['id'],c['status'])
    for k,c in new_rows.items():cite(c['bl_idname'],'codex_w2_nodes_parity_report.json',k,c['status'])
    f='codex_w2_nodes_r3_parity_report.json'
    if (mp/f).exists():
        for k,c in json.loads((mp/f).read_bytes())['cases'].items():
            cite(c['bl_idname'],f,k,c['status'])
            setter=c['parameters'].get('set_node')
            if setter:cite(setter,f,k,c['status'])
    for f in ('codex_w2_nodes_r4_parity_report.json','codex_w2_lists_parity_report.json','codex_w2_boolean_regression_report.json','codex_w2_nodes_r5_parity_report.json','codex_w2_nodes_r6_parity_report.json','codex_w2_nodes_r7_parity_report.json','codex_w2_nodes_r8_extrude_parity_report.json','codex_w2_nodes_r9_primitives_parity_report.json'):
        if (mp/f).exists():
            for k,c in json.loads((mp/f).read_bytes())['cases'].items():
                for classname in c.get('observed_classes',[c['bl_idname']]):cite(classname,f,k,c['status'])
    f='codex_w2_compositor_parity_report.json'
    if (mp/f).exists():
        for k,c in json.loads((mp/f).read_bytes())['cases'].items():cite(c['bl_idname'],f,k,c['status'])
    # Historical W131 is a rendered GPU-compositor fixture, distinct from the W2 CPU DAG.
    f='wave131_parity_report.json'
    if (mp/f).exists():
        q=next(c for c in json.loads((mp/f).read_bytes())['checks'] if c['name']=='gpu_compositor_vs_blender_522')
        for n in ('CompositorNodeInvert','CompositorNodeRGBToBW','ShaderNodeGamma','CompositorNodeBrightContrast','CompositorNodeAlphaOver'):
            cite(n,f,q['name'],'NUMERICAL_MATCH' if q['passed'] else 'FAILED')
    baseline=ROOT/'mapping/codex_geometry_nodes_inventory.json';scope={n['bl_idname']:n['status'] for n in json.loads(baseline.read_bytes())['entries']}
    known_context={'GeometryNodeObjectInfo':'object local/world transform and evaluated geometry, multiple frames','GeometryNodeCollectionInfo':'scene collection with children, applied/relative transforms','GeometryNodeInputActiveCamera':'camera scene and nonuniform transform','GeometryNodeInputSceneTime':'evaluated scene frame/time including noninteger time','GeometryNodeViewportTransform':'actual viewport view/projection matrix','GeometryNodeInputImage':'decoded authorized image datablock','GeometryNodeInputFont':'font datablock and text shaping sample','GeometryNodeInputMaterial':'material datablock identity','GeometryNodeBake':'persistent bake item schema/cache path with replay','GeometryNodeImageTexture':'authorized image datablock and 2D fixture'}
    result=[]
    for n in entries:
        name=n['bl_idname'];cat=n['category'];ev=prior.get(name,[])
        live=[c for c in ev if c['report'].startswith('codex_w2_')]
        status='FAILED' if any(c['status']=='FAILED' for c in live or ev) else 'PARTIAL' if ev else 'CONTEXT_REQUIRED' if name in known_context else 'UNTESTED'
        owner='Gemini (render integration; semantic checks shared)' if cat=='SHADER' else 'A3'
        follow=known_context.get(name)
        if not follow:
            follow=('Test additional modes, socket/domain types and degenerate cases; current tests cover cited cases only.' if ev else 'Create graph with real input/output connections and nondefault parameters; compare complete actual output against native API.')
        if cat=='COMPOSITING':follow='Create actual image fixture and compositor DAG; compare scene-linear RGBA, alpha, canvas bounds, and parameter modes; '+follow
        if cat=='SHADER':follow='Run parameter-specific semantic fixture with Gemini reference render where closure/image evaluation is required; '+follow
        result.append(dict(bl_idname=name,category=cat,status=status,owner=owner,prior_geometry_scope_status=scope.get(name),prior_evidence=ev,next_experiment=follow))
    assert len(result)==564 and len({c['bl_idname']for c in result})==564
    summary={g:dict(collections.Counter(c['status'] for c in result if c['category']==g))for g in sorted({c['category']for c in result})}
    obj=dict(blender='5.2.2 LTS',build_hash=HASH,source='mapping/nodes.json',source_sha256=hashlib.sha256(reg.read_bytes()).hexdigest(),total=len(result),by_category=summary,entries=result)
    (mp/'codex_w2_nodes_ledger.json').write_text(json.dumps(obj,indent=2,ensure_ascii=False)+'\n',encoding='utf8')
    return summary

def main():
    if '--ledger-only'in sys.argv:
        prior=ROOT/'mapping/codex_w2_nodes_parity_report.json'
        print(ledger(json.loads(prior.read_bytes())['cases']if prior.is_file()else{}));return
    env=dict(os.environ,CARGO_BUILD_JOBS='2',CARGO_PROFILE_TEST_DEBUG='0')
    exe=ROOT/'target/codex_w2_nodes/debug/examples/codex_w2_nodes.exe'
    if '--built' not in sys.argv:
        subprocess.run(['cargo','build','--offline','--profile','test','--jobs','2','--target-dir','target/codex_w2_nodes','-p','aether_nodes','--example','codex_w2_nodes'],cwd=ROOT,env=env,check=True)
    else:
        tracked=list((ROOT/'crates/aether_nodes/src').rglob('*.rs'))+[ROOT/'crates/aether_nodes/examples/codex_w2_nodes.rs']
        if not exe.exists()or any(p.stat().st_mtime_ns>exe.stat().st_mtime_ns for p in tracked):raise SystemExit('native binary missing or obsolete')
    cases=fixtures();started=time.monotonic()
    with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='codex_w2_nodes_')as d:
        d=Path(d);(d/'cases.json').write_text(json.dumps(cases),encoding='utf8')
        oracle=blender(d,BODY)
        actual=json.loads(subprocess.check_output([exe],input=json.dumps(cases),encoding='utf8',text=True,cwd=ROOT))
    assert oracle.keys()==actual.keys()=={c['name']for c in cases}
    rows={}
    for c in cases:
        k=c['name'];b=normalize(oracle[k]);a=normalize(actual[k]);err=error(a,b)
        rows[k]=dict(bl_idname=c['node'],parameters=c,rust=a,blender=b,max_abs_error=err if math.isfinite(err)else None,tolerance=1e-6,
            status='EXACT_MATCH'if err==0 else 'NUMERICAL_MATCH'if err<=1e-6 else 'FAILED',
            limits='Mesh domain operations, complete topology and typed attributes on a multi-face fixture with loose geometry. Edge rows normalized only.',passed=err<=1e-6)
    report=dict(blender='5.2.2 LTS',hash=HASH,native_sha256=hashlib.sha256(exe.read_bytes()).hexdigest(),duration_seconds=time.monotonic()-started,cases=rows,passed=sum(c['passed']for c in rows.values()),failed=sum(not c['passed']for c in rows.values()))
    archived=ROOT/'mapping/codex_w2_nodes_parity_report_R1.json'
    if archived.exists():
        prior=json.loads(archived.read_bytes());report['baseline_r1']={'archive':archived.name,'sha256':hashlib.sha256(archived.read_bytes()).hexdigest(),'passed':prior['passed'],'failed':prior['failed'],'native_sha256':prior['native_sha256'],'reason':'Join fixture corrected explicit multi-input order according to actual Blender multi_input_sort_id; native code and tolerance unchanged.'}
    mp=ROOT/'mapping';(mp/'codex_w2_nodes_parity_report.json').write_text(json.dumps(report,indent=2,allow_nan=False)+'\n',encoding='utf8')
    print(ledger(rows));print(f'{report["passed"]}/{len(rows)} passed',[(k,v['max_abs_error'])for k,v in rows.items()if not v['passed']]);sys.exit(bool(report['failed']))
if __name__=='__main__':main()
