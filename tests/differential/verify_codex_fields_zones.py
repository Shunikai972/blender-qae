"""Blender 5.2.2 graphs versus Aether's public eval_blender_node. All oracle output is write-only w.r.t. Rust."""
import hashlib, json, math, os, subprocess, sys, tempfile, time
from pathlib import Path
from codex_common import ROOT, BLENDER, HASH
from itertools import product

T=lambda s:{"Text":s}
BASE={"vertices":[[0,0,0],[2,0,0],[0,2,0],[3,3,0],[5,1,1],[9,9,3]],"edges":[[0,1],[1,2],[2,0],[1,3],[3,2],[3,4]],"faces":[[0,1,2],[2,1,3]]}
DOM={"POINT":6,"EDGE":6,"FACE":2,"CORNER":6}
TYPES={"Float":"FLOAT","Vec3":"FLOAT_VECTOR","Bool":"BOOLEAN","Int":"INT"}
PARAMS={"FLOAT":"value","FLOAT_VECTOR":"vector","INT":"value","BOOLEAN":"value"}
OPS=["Mean","Median","Sum","Min","Max","Range","Variance","Standard Deviation"]
def fixture():
    b=BASE.copy(); attrs=[];cases=[]
    def add(id,node,params,domain=None):
        cases.append(dict(id=id,node="GeometryNode"+node,inputs=params,contexts=None if domain is None else list(range(DOM[domain]))))
    for k,(d,n) in enumerate(DOM.items()):
        for ty in ["Float","Vec3","Bool","Int"]:
            data=[{"Float":(-1)**i*(i+0.25+k),"Vec3":[2*i-k,-3*i+0.25,(i*i+1)%7],"Int":((i+1)*3)%7-3,"Bool":i%3!=1}[ty] for i in range(n)]
            attrs.append([d+ty,d,{ty:data}])
        attrs.append([d+'Groups',d,{'Int':([2,-7,2,2,-7,2] if d!='FACE' else [2,2])[:n]}])
        for ty,dst in product(["Float","Vec3","Bool","Int"],DOM):
            add("adapt."+d+"."+dst+"."+ty,"FieldOnDomain",{"Domain":T(d),"Value":T(d+ty),"Context Domain":T(dst)},dst)
        for ty,mask,op in product(["Float","Vec3"],["partial","empty"],OPS):
            add("stat."+d+"."+ty+"."+mask+"."+op,"AttributeStatistic",{"Domain":T(d),"Attribute":T(d+ty),"Data Type":T(TYPES[ty]),"Selection":T(d+"Bool") if mask=="partial" else {"Bool":False},"Output":T(op)})
        for ty,op in product(["Float","Int","Vec3"],["Leading","Trailing","Total"]):
            add("acc."+d+"."+ty+"."+op,"AccumulateField",{"Domain":T(d),"Value":T(d+ty),"Group ID":T(d+"Groups"),"Context Domain":T(d),"Output":T(op)},d)
        for j in [-4,0,n-1,n+1]:
            for clamp in [False,True]:
                add(f"sample.{d}.{j}.{clamp}","SampleIndex",{"Domain":T(d),"Index":{"Int":j},"Clamp":{"Bool":clamp},"Value":T(d+"Vec3")})
        add("at."+d,"FieldAtIndex",{"Domain":T(d),"Context Domain":T("POINT"),"Index":T("POINTInt"),"Value":T(d+"Float")},"POINT")
        add("position."+d,"FieldOnDomain",{"Domain":T(d),"Context Domain":T(d),"Value":T("Position")},d)
    for d in DOM:
        add("normal."+d,"FieldOnDomain",{"Domain":T(d),"Context Domain":T(d),"Value":T("Normal")},d)
    for d,clamp in product(DOM,[False,True]):
        params={'Domain':T(d),'Context Domain':T('POINT'),'Value':T(d+'Float'),'Index':T('Index'),'Clamp':{'Bool':clamp},'Target Count':{'Int':9}}
        cases.append(dict(id=f'sample.independent.{d}.{clamp}',node='GeometryNodeSampleIndex',inputs=params,contexts=list(range(9))))
    attrs.append(["keep","POINT",{"Bool":[True,True,True,False,False,True]}])
    attrs.append(["id","POINT",{"Int":[98,-2,160,50,6,-89]}])
    add("id.explicit","FieldOnDomain",{"Domain":T("POINT"),"Value":T("ID")},"POINT")
    for d in DOM:
        for node,ty in [('InputNormal','FLOAT_VECTOR'),('InputPosition','FLOAT_VECTOR'),('InputIndex','INT'),('InputID','INT')]:
            add('builtin.'+node+'.'+d,node,{'Context Domain':T(d),'Domain':T(d),'Data Type':T(ty)},d)
        for name,output in product(['POINTFloat','not_present'],['Exists','Attribute']):
            add('named.'+name+'.'+output+'.'+d,'InputNamedAttribute',{'Name':T(name),'Data Type':T('FLOAT'),'Output':T(output),'Context Domain':T(d),'Domain':T(d)},d)
    for field,target in [('Index','FLOAT'),('POINTVec3','FLOAT'),('POINTInt','FLOAT_VECTOR'),('POINTBool','FLOAT'),('absent_float','FLOAT')]:
        add('cast.'+field+'.'+target,'AttributeStatistic',{'Domain':T('POINT'),'Attribute':T(field),'Data Type':T(target),'Output':T('Mean')})
    for ty,op in product(["Float","Vec3"],OPS):
        add('empty.'+ty+'.'+op,'AttributeStatistic',{'Domain':T('POINT'),'Attribute':{'Float':9.} if ty=='Float' else {'Vec3':[1.,2.,3.]},'Data Type':T(TYPES[ty]),'Output':T(op),'Empty':{'Bool':True}})
    for idx,q in enumerate([(.53,.71,2.1),(2.2,2.35,.8),(4.57,1.08,-1.7),(9.,8.8,3.)]):
        for d in DOM:
            add(f'nearest.{d}.{idx}','SampleNearest',{'Domain':T(d),'Sample Position':{'Vec3':q}})
        for val,group,out in product(['CORNERFloat','POINTVec3','CORNERBool','POINTInt'],[-3,0,3,9],['Value','Is Valid']):
            add(f'surface.{val}.{idx}.{group}.{out}','SampleNearestSurface',{'Value':T(val),'Sample Position':{'Vec3':q},'Group ID':T('FACEInt'),'Sample Group ID':{'Int':group},'Output':T(out)})
    zones=[]
    for kind,counts,nested in [('Repeat',[0,1,3,7],0),('Repeat',[0,2,4],2),('Simulation',[1,2,3,4,2,3,4],0),('Simulation',[1,2,3,4],2)]:
        zones.append(dict(id=f'zone.{kind}.nested{nested}',kind=kind,counts=counts,nested=nested,initial_i=-2,initial_f=1.5,initial_v=[.25,-.75,2.],fps=24))
    component=[]
    for kind,d,op in product(['CURVE','INSTANCE'],['POINT','component'],OPS):
        if kind=='INSTANCE' and d=='POINT':continue
        domain=kind if d=='component' else d
        component.append(dict(id=f'component.{kind}.{domain}.{op}',kind=kind,domain=domain,op=op,field='Position',chains=[[[3,-1,0],[4,2,1]],[[2,4,0],[3,5,1],[9,4,5]]]))
    quads=[dict(id='quad.'+label,points=points,values=[0.,-3.,7.,2.],queries=[[.8,.3,1.1],[.5,.9,1.3],[1.6,.65,.55]]) for label,points in [
        ('convex',[[0,0,0],[2,0,0],[2,2,0],[0,2,0]]),('concave-flip',[[0,0,0],[.6,.4,0],[2,0,0],[0,2,0]]),('twisted',[[0,0,0],[2,0,1],[2,2,.25],[0,2,2]])]]
    b.update(quads=quads,attributes=attrs,cases=cases,zones=zones,stress=[dict(id='stress.masked16k',count=16384,seed=54019,probes=[0,12,70,4231,9033,16380,16383],outputs=OPS),dict(id='stress.variance_only16k',count=16384,seed=54019,probes=[0,16383],outputs=['Variance','Standard Deviation'])],nested_sims=[dict(id="nested_sim.revision",epochs=[[10,2],[5,-3]],frames=[1,2,3,4,2,3])],component=component,foreach=[dict(id='foreach.'+d,domain=d) for d in ['POINT','EDGE','FACE']],captures=[dict(id='capture.'+d,domain=d,offset=[1.25,-2.5,4.]) for d in DOM]+[dict(id='capture_filter.'+d,domain=d,offset=[1.25,-2.5,4.],separate=True) for d in ['POINT','FACE','CORNER']]);return b
BODY=r"""
import bpy,json,pathlib,time
D=pathlib.Path(__file__).parent
assert bpy.app.version==(5,2,2) and bpy.app.build_hash.decode()=='d13f752e3b9c'
b=json.loads((D/'fixture.json').read_text())
m=bpy.data.meshes.new('source');m.from_pydata(b['vertices'],b['edges'],b['faces']);m.update()
o=bpy.data.objects.new('fields',m);bpy.context.scene.collection.objects.link(o)
mod=o.modifiers.new('fields','NODES')
types={'Float':'FLOAT','Vec3':'FLOAT_VECTOR','Int':'INT','Bool':'BOOLEAN'}
# from_pydata may reorder a mesh's edges; match input edges by endpoints, never by data value.
emap={tuple(sorted(v)):j for j,v in enumerate(b['edges'])}
local_edges=[emap[tuple(sorted(e.vertices))] for e in m.edges]
assert len(local_edges)==len(b['edges']) and sorted(local_edges)==list(range(len(local_edges)))
attrs={}
for name,domain,v in b['attributes']:
    k,x=next(iter(v.items())); ty=types[k];a=m.attributes.new(name,ty,domain)
    if domain=='EDGE':x=[x[i] for i in local_edges]
    for slot,y in zip(a.data,x):
        if ty=='FLOAT_VECTOR':slot.vector=y
        else:slot.value=y
    attrs[name]=ty
out={};times={}
for case in b['cases']:
    begin=time.perf_counter()
    p=case['inputs']; uid=case['id']
    g=bpy.data.node_groups.new('fields','GeometryNodeTree')
    for io in ['INPUT','OUTPUT']:g.interface.new_socket(name='Geometry',in_out=io,socket_type='NodeSocketGeometry')
    src=g.nodes.new('NodeGroupInput').outputs['Geometry']; dst=g.nodes.new('NodeGroupOutput').inputs['Geometry']
    def bind(v,s):
        k,x=next(iter(v.items()))
        if k!='Text':s.default_value=x;return
        if x in ['Normal','Position','Index','ID']:
            q=g.nodes.new('GeometryNodeInput'+x); out_socket=q.outputs[0]
        else:
            q=g.nodes.new('GeometryNodeInputNamedAttribute');q.data_type=attrs.get(x,'FLOAT');q.inputs['Name'].default_value=x;out_socket=q.outputs['Attribute']
        g.links.new(out_socket,s)
    def dtype(v):
        k,x=next(iter(v.items()))
        if k!='Text':return types[k]
        if x in attrs:return attrs[x]
        return 'INT' if x in ['Index','ID'] else 'FLOAT_VECTOR'
    n=g.nodes.new(case['node']);node=case['node'][12:];domain=p.get('Domain',{'Text':'POINT'})['Text']
    if hasattr(n,'domain'):n.domain=domain
    val=p.get('Value',p.get('Attribute'));ty=dtype(val) if val else 'INT'
    if val:
        if 'Data Type' in p:ty=p['Data Type']['Text']
        n.data_type=ty;bind(val,n.inputs['Attribute' if node=='AttributeStatistic' else 'Value'])
    if node.startswith('Input'):
        ty=p['Data Type']['Text']
        if node=='InputNamedAttribute':n.data_type=ty;n.inputs['Name'].default_value=p['Name']['Text']
    if p.get('Output') in [{'Text':'Is Valid'},{'Text':'Exists'}]:ty='BOOLEAN'
    ctx=p.get('Context Domain',{'Text':'POINT'})['Text']
    for k in ['Index','Selection','Group ID','Sample Group ID','Sample Position']:
        if k in p:
            if k=='Sample Position' and 'Vec3' in p[k]:
                # These geometry sockets have an implicit Position field. An unlinked default_value does not replace it.
                xyz=g.nodes.new('ShaderNodeCombineXYZ')
                for i,x in enumerate(p[k]['Vec3']):xyz.inputs[i].default_value=x
                g.links.new(xyz.outputs[0],n.inputs[k])
            else:bind(p[k],n.inputs[k])
    if 'Geometry' in n.inputs:
        geo=src
        if p.get('Empty')=={'Bool':True}:
            delete=g.nodes.new('GeometryNodeDeleteGeometry');g.links.new(src,delete.inputs['Geometry']);delete.inputs['Selection'].default_value=True;geo=delete.outputs['Geometry']
        g.links.new(geo,n.inputs['Geometry'])
    if 'Mesh' in n.inputs:g.links.new(src,n.inputs['Mesh'])
    if 'Clamp' in p:n.clamp=p['Clamp']['Bool']
    s=g.nodes.new('GeometryNodeStoreNamedAttribute');s.data_type=ty;s.domain=ctx;s.inputs['Name'].default_value='result_val'
    target=src
    if 'Target Count' in p:
        line=g.nodes.new('GeometryNodeMeshLine');line.inputs['Count'].default_value=p['Target Count']['Int'];target=line.outputs['Mesh']
    g.links.new(target,s.inputs['Geometry'])
    observed=n.outputs[0] if node.startswith('Input') and node!='InputNamedAttribute' else n.outputs[p.get('Output',{'Text':'Index' if node=='SampleNearest' else 'Value'})['Text']]
    g.links.new(observed,s.inputs['Value'])
    g.links.new(s.outputs['Geometry'],dst);mod.node_group=g
    obj=o.evaluated_get(bpy.context.evaluated_depsgraph_get());em=obj.to_mesh()
    a=em.attributes['result_val'];values=[list(v.vector) if ty=='FLOAT_VECTOR' else v.value for v in a.data]
    if ctx=='EDGE':values=[v for _,v in sorted(zip(local_edges,values))]
    if case['contexts'] is None:
        values=values[0]
        if node=='SampleNearest' and domain=='EDGE':values=local_edges[values]
    out[uid]=values;times[uid]=1000*(time.perf_counter()-begin)
    obj.to_mesh_clear();mod.node_group=None;bpy.data.node_groups.remove(g)
for case in b['zones']:
    begin=time.perf_counter()
    sc=bpy.context.scene
    sc.frame_set(1);sc.render.fps=case['fps'];kind=case['kind'];samples=[]
    g=bpy.data.node_groups.new('multi_zone','GeometryNodeTree')
    for io in ['INPUT','OUTPUT']:g.interface.new_socket(name='Geometry',in_out=io,socket_type='NodeSocketGeometry')
    src=g.nodes.new('NodeGroupInput').outputs['Geometry'];dst=g.nodes.new('NodeGroupOutput').inputs['Geometry']
    def bind(s,v):
        if isinstance(v,bpy.types.NodeSocket):g.links.new(v,s)
        else:s.default_value=v
    def paired(t):
        a=g.nodes.new('GeometryNode'+t+'Input');z=g.nodes.new('GeometryNode'+t+'Output');a.pair_with_output(z);return a,z
    def calc(nt,operation,v,w):
        t=g.nodes.new(nt);t.operation=operation
        bind(t.inputs[0],v);bind(t.inputs[1],w);return t.outputs[0]
    a,z=paired(kind);items=z.repeat_items if kind=='Repeat' else z.state_items
    for ty,name in [('INT','i'),('FLOAT','f'),('VECTOR','v')]:items.new(ty,name)
    for k in ['i','f','v']:bind(a.inputs[k],case['initial_'+k])
    bind(a.inputs['Geometry'],src)
    setp=g.nodes.new('GeometryNodeSetPosition');bind(setp.inputs['Geometry'],a.outputs['Geometry']);bind(setp.inputs['Offset'],a.outputs['v']);bind(z.inputs['Geometry'],setp.outputs[0])
    bind(z.inputs['i'],calc('FunctionNodeIntegerMath','ADD',a.outputs['i'],2))
    nx=calc('ShaderNodeMath','ADD',calc('ShaderNodeMath','MULTIPLY',a.outputs['f'],.5),a.outputs['i'])
    if case['nested']:
        ai,zi=paired('Repeat');zi.repeat_items.clear();zi.repeat_items.new('FLOAT','nested');bind(ai.inputs['Iterations'],case['nested']);bind(ai.inputs['nested'],nx)
        bind(zi.inputs['nested'],calc('ShaderNodeMath','ADD',calc('ShaderNodeMath','MULTIPLY',ai.outputs['nested'],2.),1.));nx=zi.outputs['nested']
    bind(z.inputs['f'],nx)
    axes=g.nodes.new('ShaderNodeCombineXYZ');bind(axes.inputs[0],a.outputs['i']);bind(axes.inputs[1],a.outputs['f'])
    if kind=='Simulation':bind(axes.inputs[2],a.outputs['Delta Time'])
    bind(z.inputs['v'],calc('ShaderNodeVectorMath','ADD',a.outputs['v'],axes.outputs[0]))
    geom=z.outputs['Geometry']
    for k,ty in [('i','INT'),('f','FLOAT'),('v','FLOAT_VECTOR')]:
        s=g.nodes.new('GeometryNodeStoreNamedAttribute');s.domain='POINT';s.data_type=ty;bind(s.inputs['Geometry'],geom);bind(s.inputs['Name'],'zone_'+k);bind(s.inputs['Value'],z.outputs[k]);geom=s.outputs['Geometry']
    bind(dst,geom);mod.node_group=g
    for n in case['counts']:
        if kind=='Repeat':bind(a.inputs['Iterations'],n)
        else:sc.frame_set(n)
        obj=o.evaluated_get(bpy.context.evaluated_depsgraph_get());em=obj.to_mesh()
        samples.append(dict(vertices=[list(v.co) for v in em.vertices],i=em.attributes['zone_i'].data[0].value,f=em.attributes['zone_f'].data[0].value,v=list(em.attributes['zone_v'].data[0].vector)))
        obj.to_mesh_clear()
    out[case['id']]=samples;times[case['id']]=1000*(time.perf_counter()-begin);mod.node_group=None;bpy.data.node_groups.remove(g)
def newgraph():
    global g,src,dst
    g=bpy.data.node_groups.new('field-proof','GeometryNodeTree')
    for io in ['INPUT','OUTPUT']:g.interface.new_socket(name='Geometry',in_out=io,socket_type='NodeSocketGeometry')
    src=g.nodes.new('NodeGroupInput').outputs['Geometry'];dst=g.nodes.new('NodeGroupOutput').inputs['Geometry']
def named(name):
    t=g.nodes.new('GeometryNodeInputNamedAttribute');t.data_type=attrs[name];t.inputs['Name'].default_value=name;return t.outputs['Attribute']
def stored(geometry,sock,name,ty,domain):
    n=g.nodes.new('GeometryNodeStoreNamedAttribute');n.domain=domain;n.data_type=ty;bind(n.inputs['Geometry'],geometry);bind(n.inputs['Name'],name);bind(n.inputs['Value'],sock);return n.outputs[0]
def sample(geom,fn):
    bind(dst,geom);mod.node_group=g
    obj=o.evaluated_get(bpy.context.evaluated_depsgraph_get());em=obj.to_mesh();ans=fn(em);obj.to_mesh_clear();return ans
def order(values,d):
    return [v for _,v in sorted(zip(local_edges,values))] if d=='EDGE' else values
for case in b['captures']:
    begin=time.perf_counter()
    newgraph();d=case['domain']
    a=g.nodes.new('GeometryNodeCaptureAttribute');a.domain=d;a.capture_items.clear();a.capture_items.new('VECTOR','rest');position=g.nodes.new('GeometryNodeInputPosition').outputs[0];bind(a.inputs['Geometry'],src);bind(a.inputs['rest'],position)
    s=g.nodes.new('GeometryNodeSetPosition');bind(s.inputs['Geometry'],a.outputs['Geometry']);bind(s.inputs['Offset'],case['offset'])
    final=s.outputs[0]
    if case.get('separate'):
        sel=g.nodes.new('GeometryNodeSeparateGeometry');sel.domain='POINT';bind(sel.inputs['Geometry'],final);bind(sel.inputs['Selection'],named('keep'));final=sel.outputs['Selection']
    geo=stored(stored(final,a.outputs['rest'],'frozen','FLOAT_VECTOR',d),position,'current','FLOAT_VECTOR',d)
    out[case['id']]=sample(geo,lambda em: {k:order([list(x.vector) for x in em.attributes[name].data],d) for k,name in [('captured','frozen'),('current','current')]});times[case['id']]=1000*(time.perf_counter()-begin)
    mod.node_group=None;bpy.data.node_groups.remove(g)
for case in b['foreach']:
    begin=time.perf_counter()
    newgraph();d=case['domain'];a,z=paired('ForeachGeometryElement');z.domain=d;z.input_items.new('FLOAT','weight');z.main_items.new('FLOAT','measure');z.generation_items[0].name='pieces'
    bind(a.inputs['Geometry'],src);bind(a.inputs['Selection'],named(d+'Bool'));bind(a.inputs['weight'],named(d+'Float'));w=a.outputs['weight']
    bind(z.inputs['measure'],calc('ShaderNodeMath','ADD',calc('ShaderNodeMath','MULTIPLY',w,w),.125))
    p=g.nodes.new('GeometryNodeInputPosition').outputs[0];mul=calc('ShaderNodeVectorMath','MULTIPLY',p,(.5,1.5,-1.));add=g.nodes.new('ShaderNodeCombineXYZ');bind(add.inputs[0],w);bind(add.inputs[1],.25)
    s=g.nodes.new('GeometryNodeSetPosition');bind(s.inputs['Geometry'],a.outputs['Element']);bind(s.inputs['Position'],calc('ShaderNodeVectorMath','ADD',mul,add.outputs[0]));bind(z.inputs['pieces'],s.outputs[0])
    main=sample(stored(z.outputs['Geometry'],z.outputs['measure'],'measure','FLOAT',d),lambda em:dict(main=order([v.value for v in em.attributes['measure'].data],d),main_vertices=[list(v.co) for v in em.vertices]))
    gen=sample(z.outputs['pieces'],lambda em:dict(vertices=[list(v.co) for v in em.vertices],edges=[list(v.vertices) for v in em.edges],faces=[list(v.vertices) for v in em.polygons],point=[v.value for v in em.attributes['POINTFloat'].data]))
    out[case['id']]={**main,**gen};times[case['id']]=1000*(time.perf_counter()-begin);mod.node_group=None;bpy.data.node_groups.remove(g)
for case in b['component']:
    begin=time.perf_counter()
    newgraph();kind=case['kind'];chains=case['chains']
    if kind=='CURVE':
        data=bpy.data.curves.new('poly source','CURVE');data.dimensions='3D'
        for chain in chains:
            spline=data.splines.new('POLY');spline.points.add(len(chain)-1)
            for p,co in zip(spline.points,chain):p.co=(*co,1.)
    else:
        data=bpy.data.meshes.new('instance source');data.from_pydata([p for chain in chains for p in chain],[],[])
    ref=bpy.data.objects.new('component source',data);bpy.context.scene.collection.objects.link(ref)
    info=g.nodes.new('GeometryNodeObjectInfo');bind(info.inputs['Object'],ref);geo=info.outputs['Geometry']
    if kind=='INSTANCE':
        inst=g.nodes.new('GeometryNodeInstanceOnPoints');bind(inst.inputs['Points'],geo);bind(inst.inputs['Instance'],src);geo=inst.outputs['Instances']
    n=g.nodes.new('GeometryNodeAttributeStatistic');n.domain=case['domain'];n.data_type='FLOAT_VECTOR';bind(n.inputs['Geometry'],geo);bind(n.inputs['Attribute'],g.nodes.new('GeometryNodeInputPosition').outputs[0])
    out[case['id']]=sample(stored(src,n.outputs[case['op']],'component_result','FLOAT_VECTOR','POINT'),lambda em:list(em.attributes['component_result'].data[0].vector));times[case['id']]=1000*(time.perf_counter()-begin)
    mod.node_group=None;bpy.data.node_groups.remove(g);bpy.data.objects.remove(ref,do_unlink=True)
    (bpy.data.curves if kind=='CURVE' else bpy.data.meshes).remove(data)
for case in b['nested_sims']:
    begin=time.perf_counter();newgraph();a,z=paired('Simulation');i,j=paired('Simulation')
    z.state_items.new('FLOAT','outer');z.state_items.new('FLOAT','seen');j.state_items.new('FLOAT','inner')
    bind(a.inputs['Geometry'],src);bind(i.inputs['Geometry'],a.outputs['Geometry']);bind(i.inputs['inner'],a.outputs['outer']);bind(j.inputs['Geometry'],i.outputs['Geometry'])
    add_inner=g.nodes.new('ShaderNodeMath');add_inner.operation='ADD';bind(add_inner.inputs[0],i.outputs['inner']);bind(j.inputs['inner'],add_inner.outputs[0])
    bind(z.inputs['Geometry'],j.outputs['Geometry']);bind(z.inputs['outer'],calc('ShaderNodeMath','ADD',a.outputs['outer'],j.outputs['inner']));bind(z.inputs['seen'],j.outputs['inner'])
    geom=stored(stored(z.outputs['Geometry'],z.outputs['outer'],'outer','FLOAT','POINT'),z.outputs['seen'],'seen','FLOAT','POINT')
    bind(dst,geom);mod.node_group=g;r=[]
    for seed,delta in case['epochs']:
        bpy.context.scene.frame_set(1);bind(a.inputs['outer'],seed);bind(add_inner.inputs[1],delta);epoch=[]
        for f in case['frames']:
            bpy.context.scene.frame_set(f);obj=o.evaluated_get(bpy.context.evaluated_depsgraph_get());em=obj.to_mesh();epoch.append([em.attributes[k].data[0].value for k in ['outer','seen']]);obj.to_mesh_clear()
        r.append(epoch)
    out[case['id']]=r;times[case['id']]=1000*(time.perf_counter()-begin);mod.node_group=None;bpy.data.node_groups.remove(g)
for case in b['stress']:
    begin=time.perf_counter();newgraph()
    n=case['count'];state=case['seed'];weights=[];groups=[];mask=[]
    for _ in range(n):
        state=(1664525*state+1013904223)&0xffffffff
        weights.append(((state>>28)-8)/8);mask.append((state>>8)%5==0);groups.append((state>>16)%37-18)
    data=bpy.data.meshes.new('statistical population');data.from_pydata([(i,0,0) for i in range(n)],[],[])
    for name,ty,items in [('weights','FLOAT',weights),('mask','BOOLEAN',mask),('groups','INT',groups)]:
        att=data.attributes.new(name,ty,'POINT');att.data.foreach_set('value',items);attrs[name]=ty
    ref=bpy.data.objects.new('statistical source',data);bpy.context.scene.collection.objects.link(ref)
    info=g.nodes.new('GeometryNodeObjectInfo');bind(info.inputs['Object'],ref);geo=info.outputs['Geometry']
    stats=g.nodes.new('GeometryNodeAttributeStatistic');stats.domain='POINT';stats.data_type='FLOAT';bind(stats.inputs['Geometry'],geo);bind(stats.inputs['Selection'],named('mask'));bind(stats.inputs['Attribute'],named('weights'))
    output=src;ops=case['outputs']
    for op in ops:output=stored(output,stats.outputs[op],op,'FLOAT','POINT')
    vals=sample(output,lambda em:{op:em.attributes[op].data[0].value for op in ops})
    acc=g.nodes.new('GeometryNodeAccumulateField');acc.data_type='FLOAT';bind(acc.inputs['Value'],named('weights'));bind(acc.inputs['Group ID'],named('groups'))
    vals['Leading']=sample(stored(geo,acc.outputs['Leading'],'prefix','FLOAT','POINT'),lambda em:[em.attributes['prefix'].data[i].value for i in case['probes']])
    out[case['id']]=vals;times[case['id']]=1000*(time.perf_counter()-begin);mod.node_group=None;bpy.data.node_groups.remove(g);bpy.data.objects.remove(ref,do_unlink=True);bpy.data.meshes.remove(data)
for case in b['quads']:
    begin=time.perf_counter();newgraph()
    data=bpy.data.meshes.new('source quad');data.from_pydata(case['points'],[],[[0,1,2,3]]);data.attributes.new('corners','FLOAT','CORNER').data.foreach_set('value',case['values']);attrs['corners']='FLOAT'
    ref=bpy.data.objects.new('source quad',data);bpy.context.scene.collection.objects.link(ref)
    info=g.nodes.new('GeometryNodeObjectInfo');bind(info.inputs['Object'],ref);geo=src
    for i,query in enumerate(case['queries']):
        n=g.nodes.new('GeometryNodeSampleNearestSurface');n.data_type='FLOAT';bind(n.inputs['Mesh'],info.outputs['Geometry']);bind(n.inputs['Value'],named('corners'))
        xyz=g.nodes.new('ShaderNodeCombineXYZ')
        for k,x in enumerate(query):xyz.inputs[k].default_value=x
        bind(n.inputs['Sample Position'],xyz.outputs[0]);geo=stored(geo,n.outputs['Value'],'observation'+str(i),'FLOAT','POINT')
    out[case['id']]=sample(geo,lambda em:[em.attributes['observation'+str(i)].data[0].value for i in range(len(case['queries']))]);times[case['id']]=1000*(time.perf_counter()-begin)
    mod.node_group=None;bpy.data.node_groups.remove(g);bpy.data.objects.remove(ref,do_unlink=True);bpy.data.meshes.remove(data)
(D/'oracle.json').write_text(json.dumps({'version':list(bpy.app.version),'hash':bpy.app.build_hash.decode(),'results':out,'timing_ms':times},allow_nan=False))
"""
def canonical_foreach(a):
    indices=sorted(range(len(a['vertices'])),key=lambda i:(a['vertices'][i],a['point'][i]));remap={j:i for i,j in enumerate(indices)}
    def loop(face):
        f=[remap[i] for i in face];return min(f[i:]+f[:i] for i in range(len(f)))
    return {**a,'vertices':[a['vertices'][i] for i in indices],'point':[a['point'][i] for i in indices],'edges':sorted(sorted(remap[j] for j in e) for e in a['edges']),'faces':sorted(loop(f) for f in a['faces'])}
def errors(a,b):
    if isinstance(a,dict) and isinstance(b,dict) and a.keys()==b.keys():return errors([a[k] for k in a],[b[k] for k in a])
    if isinstance(a,list) and isinstance(b,list) and len(a)==len(b):
        xs=[errors(x,y) for x,y in zip(a,b)];return tuple(max((s[i] for s in xs),default=0.) for i in [0,1])
    if isinstance(a,bool) or isinstance(b,bool):return (0.,0.) if type(a)==type(b) and a==b else (math.inf,math.inf)
    if type(a) in (float,int) and type(b) in (float,int):
        diff=abs(a-b);return diff,diff/max(abs(b),1e-20)
    return math.inf,math.inf
def main():
    b=fixture();data=json.dumps(b,allow_nan=False)
    target=ROOT/'mapping/codex_fields_zones_parity_report.json'
    def existing():return hashlib.sha256(target.read_bytes()).digest() if target.exists() else None
    original=existing()
    prior=json.loads(target.read_bytes()) if target.exists() else {}
    history=list(prior.get('failed_checkpoints',[]))
    if prior.get('failed',0)>0:
        digest=original.hex()
        if not any(h.get('report_sha256')==digest for h in history):
            history.append(dict(report_sha256=digest,native_binary_sha256=prior.get('native_binary_sha256'),passed=prior.get('passed'),failed=prior['failed'],rows=[{k:r[k] for k in ('id','blender','rust','absolute_error','relative_error','tolerance')} for r in prior.get('cases',[]) if r.get('status')=='FAILED']))
    with tempfile.TemporaryDirectory(prefix='codex-fields-',dir=ROOT/'tests') as td:
        d=Path(td);(d/'fixture.json').write_text(data);probe=d/'oracle.py';probe.write_text(BODY,encoding='utf8')
        start=time.perf_counter();subprocess.run([BLENDER,'--background','--factory-startup','--python-exit-code','1','--python',probe],cwd=ROOT,env=dict(os.environ,TEMP=td,TMP=td),check=True)
        oracle=json.loads((d/'oracle.json').read_text());bt=time.perf_counter()-start;print('Blender real graph count:',len(oracle['results']),flush=True)
        if '--reference-only' in sys.argv:
            print({z['id']:[(s['i'],s['f'],s['v']) for s in oracle['results'][z['id']]] for z in b['zones']})
            print({z['id']:oracle['results'][z['id']] for z in b['nested_sims']})
            print({z['id']:oracle['results'][z['id']]['Variance'] for z in b['stress']})
            return
        start=time.perf_counter()
        binary=ROOT/'target/codex_nodes_fields/debug/examples'/('codex_fields.exe' if os.name=='nt' else 'codex_fields')
        cmd=[str(binary)] if '--built' in sys.argv else ['cargo','run','--quiet','--target-dir','target/codex_nodes_fields','-p','aether_nodes','--example','codex_fields']
        raw=subprocess.check_output(cmd,cwd=ROOT,input=data,text=True,encoding='utf8')
        native_sha=hashlib.sha256(binary.read_bytes()).hexdigest()
        rust=json.loads(raw);rt=time.perf_counter()-start
        rows=[]
        for c in b['cases']+[dict(id=z['id'],node=z['kind']+' Zone',inputs=z,contexts=None) for z in b['zones']]+[dict(id=z['id'],node='Foreach Geometry Element' if z['id'].startswith('foreach') else 'Capture Attribute',inputs=z,contexts=None) for z in b['foreach']+b['captures']]+[dict(id=z['id'],node='Attribute Statistic on '+z['kind'],inputs=z,contexts=None) for z in b['component']]+[dict(id=z['id'],node='Nested Simulation Zone',inputs=z,contexts=None) for z in b['nested_sims']]+[dict(id=z['id'],node='16k statistics and group scans',inputs=z,contexts=None) for z in b['stress']]+[dict(id=z['id'],node='Quad surface tessellation',inputs=z,contexts=None) for z in b['quads']]:
            uid=c['id'];a=rust[uid];v=oracle['results'][uid]
            if uid.startswith('foreach.'):a,v=canonical_foreach(a),canonical_foreach(v)
            absolute,relative=errors(a,v)
            tol=2e-6 if uid.split('.')[-1] not in ('Bool','Int') else 0
            status='EXACT_MATCH' if absolute==0 else 'NUMERICAL_MATCH' if absolute<=tol else 'FAILED'
            rows.append(dict(id=uid,functionality=c['node'],parameters=c['inputs'],context_indices=c['contexts'],seed=c['inputs'].get('seed'),comparison='typed_componentwise_max_abs',blender=v,rust=a,absolute_error=absolute if math.isfinite(absolute) else None,relative_error=relative if math.isfinite(relative) else None,tolerance=tol,status=status,time_ms=dict(blender_graph_and_evaluation=oracle['timing_ms'][uid],rust=rust['_timing_ms'][uid]),limits='Explicit fixture in parameters; no extrapolation to other data types or topology.'))
        failed=[r['id'] for r in rows if r['status']=='FAILED']
        remainder=[
            {'scope':'General mesh/corner normals','status':'PARTIAL','limit':'Custom/split smooth fan normals unsupported; tested flat/loose mesh normals.'},
            {'scope':'Nearest sampling','status':'PARTIAL','limit':'Arbitrary concave ngon tessellation, tie indices and matrix/color attributes not verified; typed triangle and Blender-diagonal quad interpolation covered.'},
            {'scope':'Field laziness','status':'PARTIAL','limit':'Homogeneous Switch masks short-circuit; mixed masks materialize both arms.'},
            {'scope':'General zone importer and nested simulation','status':'PARTIAL','limit':'Named serializable circuit subset; nested native timelines and nested Repeat callbacks are not an arbitrary .blend importer.'},
            {'scope':'Foreach mixed components and extended attributes','status':'PARTIAL','limit':'Unsupported combinations explicitly rejected by native joins; disjoint UV/color/group joins not tested.'},
            {'scope':'Disk bake / cross-session simulation cache','status':'NOT_TESTED','limit':'Only deterministic in-memory frame caching, backward seeks and revision reset are compared.'},
        ]
        staged=d/'fields_report.json'
        staged.write_text(json.dumps(dict(blender_version=oracle['version'],blender_build_hash=oracle['hash'],seed=None,fixture_geometry=BASE,remaining=remainder,failed_checkpoints=history,native_binary_sha256=native_sha,passed=len(rows)-len(failed),failed=len(failed),time_seconds=dict(blender_batch=bt,rust_batch=rt),native_mode=('built_executable' if '--built' in sys.argv else 'cargo_run'),cases=rows),indent=2,allow_nan=False)+'\n',encoding='utf8')
        if existing()!=original:raise RuntimeError('Fields/Zones report changed during this run; refusing to overwrite')
        os.replace(staged,target)
        print('Total:',len(rows),'; failed:',failed[:40]);sys.exit(bool(failed))
if __name__=='__main__':main()
