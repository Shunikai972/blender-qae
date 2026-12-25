"""R6 actual Blender probes for dynamic socket identity, menu and vector type.
Oracle-only preparation; native evaluation contract to be added after R5 validation.
"""
import json,sys,tempfile
from pathlib import Path
from codex_common import ROOT,blender
def cases():
    fmt=[]
    def add(name,format,items=(),candidate='',order=None):
        fmt.append(dict(name='format.'+name,kind='format',format=format,items=list(items),candidate=candidate,order=order))
    a=[('INT','Count',37),('FLOAT','Value',1.25),('STRING','Label','\u00e9ABC\u03a9')]
    add('empty','')
    add('literal','literal {{braces}}',candidate='literal {braces}')
    add('auto','{}, {:.2f}, {}',a,'37, 1.25, \u00e9ABC\u03a9')
    add('named','{Label}: {Count:+06d} {Value:.2f}',a,'\u00e9ABC\u03a9: +00037 1.25')
    add('index','second {1}, first {0}',a,'second 1.25, first 37')
    add('auto_named','{} {Label}',a,'37 \u00e9ABC\u03a9')
    add('reorder','{} {} {}',a,'\u00e9ABC\u03a9 37 1.25',order=[2,0,1])
    add('int.hex','{N:x}/{N:X}/{N:b}/{N:o}',[('INT','N',-31)],'-1f/-1F/-11111/-37')
    add('int.sign_width','{N:+06d}',[('INT','N',-7)],'-00007')
    add('int.path','{Count:####}',a,'0037')
    add('float.path','{Value:###.##}',a,'001.25')
    add('float.decimal','{Value:.3f}',a,'1.250')
    add('float.default_whole','{}',[('FLOAT','N',-12.0)],'-12.0')
    add('float.scientific','{Value:.2e}',a,'1.25e+00')
    add('float.dynamic_width','{Value:{Width}f}',[('FLOAT','Value',1.25),('INT','Width',10)],'  1.250000')
    add('float.dynamic_precision','{Value:.{Prec}f}',[('FLOAT','Value',1.25),('INT','Prec',3)],'1.250')
    # Blender 5.2.2 clears this combined-dynamic format on error. Keep it
    # as a negative oracle, not as evidence of formatted value support.
    add('float.dynamic_width_precision','{Value:{Width}.{Prec}f}',[('FLOAT','Value',1.25),('INT','Width',8),('INT','Prec',3)],'')
    fmt[-1]['expect_error']=True
    add('string.precision','{Label:.3s}',a,'\u00e9AB')
    add('string.center','{S:*^9s}',[('STRING','S','abc')],'***abc***')
    add('string.fill','{S:->5s}',[('STRING','S','abc')],'--abc')
    vec=[]
    for dim,v in [(2,[.125,-2.5]),(3,[.125,-2.5,4.75]),(4,[.125,-2.5,4.75,7.125])]:
        vec.append(dict(name='vector.float.'+str(dim),kind='vector',dimensions=dim,values=v,integer=False,storage='FLOAT2'if dim==2 else'FLOAT4'if dim==4 else'FLOAT_VECTOR'))
    for dim,v in [(2,[16777221,16777221]),(2,[-2147483000,-2147483000]),(2,[17,-23]),(3,[16777221,-17,71]),(3,[-9,11,2147483000]),(3,[1,-3,7])]:
        vec.append(dict(name=f'vector.int.{dim}.{len(vec)}',kind='vector',dimensions=dim,values=v,integer=True,storage='INT'if dim==2 else'FLOAT_VECTOR'))
    menu=[]
    for order in ([0,1,2],[2,0,1]):
        for selected in (0,1,2):
            menu.append(dict(name=f'menu.{order[0]}.{selected}',kind='menu',order=order,selected=selected))
    for selected in (0,2):
        menu.append(dict(name=f'menu.deleted.{selected}',kind='menu',order=[2,0],selected=selected))
    return fmt+vec+menu
BODY="""
for c in json.loads((D/'cases.json').read_text(encoding='utf8')):
    m=bpy.data.meshes.new('source');m.from_pydata([(0,0,0)],[],[])
    o=bpy.data.objects.new('source',m);bpy.context.scene.collection.objects.link(o)
    g=bpy.data.node_groups.new('probe','GeometryNodeTree')
    for io in ('INPUT','OUTPUT'):g.interface.new_socket('Geometry',in_out=io,socket_type='NodeSocketGeometry')
    o.modifiers.new('probe','NODES').node_group=g;src=g.nodes.new('NodeGroupInput').outputs[0];dst=g.nodes.new('NodeGroupOutput').inputs[0]
    def capture(source,value,ty,name):
        st=g.nodes.new('GeometryNodeStoreNamedAttribute');st.data_type=ty;st.domain='POINT';st.inputs['Name'].default_value=name
        g.links.new(source,st.inputs['Geometry']);g.links.new(value,st.inputs['Value'])
        return st.outputs[0]
    if c['kind']=='format':
        n=g.nodes.new('FunctionNodeFormatString');n.inputs['Format'].default_value=c['format']
        for ty,name,v in c['items']:n.format_items.new(ty,name)
        for i,(ty,name,v)in enumerate(c['items']):n.inputs[f'Item_{i}'].default_value=v
        order=list(range(len(c['items'])))
        if c['order']is not None:
            for i,j in enumerate(c['order']):
                k=order.index(j);n.format_items.move(k,i);order.insert(i,order.pop(k))
        ids=[s.identifier for s in n.inputs if s.enabled and s.identifier.startswith('Item_')]
        assert ids==[f'Item_{i}'for i in order],(c['name'],ids,order)
        cmp=g.nodes.new('FunctionNodeCompare');cmp.data_type='STRING';cmp.operation='EQUAL'
        available=[s for s in cmp.inputs if s.enabled];g.links.new(n.outputs[0],available[0]);available[1].default_value=c['candidate']
        wrong=g.nodes.new('FunctionNodeCompare');wrong.data_type='STRING';wrong.operation='EQUAL'
        available=[s for s in wrong.inputs if s.enabled];g.links.new(n.outputs[0],available[0]);available[1].default_value=c['candidate']+'?'
        last=capture(src,cmp.outputs[0],'BOOLEAN','match');last=capture(last,wrong.outputs[0],'BOOLEAN','wrong')
    elif c['kind']=='vector':
        n=g.nodes.new('FunctionNodeInputIntVector'if c['integer']else'FunctionNodeInputVector');n.vector_dimensions=c['dimensions'];n.vector=c['values']
        last=capture(src,n.outputs[0],c['storage'],'check')
        if c['integer']and c['dimensions']==2:last=capture(last,n.outputs[0],'FLOAT_VECTOR','vector_observation')
        bpy.context.view_layer.update()
        vector_links=[{'input':l.to_socket.bl_idname,'output':l.from_socket.bl_idname,'valid':bool(l.is_valid)}for l in g.links if l.from_node==n]
    else:
        n=g.nodes.new('FunctionNodeInputMenu');sw=g.nodes.new('GeometryNodeMenuSwitch');sw.data_type='INT'
        sw.enum_items[0].name='Alpha';sw.enum_items[1].name='Beta';sw.enum_items.new('Gamma')
        order=[0,1,2]
        for j in reversed(order.copy()):
            if j not in c['order']:sw.enum_items.remove(sw.enum_items[order.index(j)]);order.remove(j)
        for i,j in enumerate(c['order']):
            k=order.index(j);sw.enum_items.move(k,i);order.insert(i,order.pop(k))
        ids=[s.identifier for s in sw.inputs if s.enabled and s.identifier.startswith('Item_')]
        assert ids==[f'Item_{i}'for i in c['order']],(c['name'],ids)
        g.links.new(n.outputs[0],sw.inputs['Menu'])
        for j in c['order']:sw.inputs[f'Item_{j}'].default_value=[31,53,-12][j]
        bpy.context.view_layer.update();n.value=['Alpha','Beta','Gamma'][c['selected']]
        last=capture(src,sw.outputs[0],'INT','check')
        for j in c['order']:last=capture(last,sw.outputs[f'Item_{j}'],'BOOLEAN',f'branch_{j}')
    g.links.new(last,dst)
    ev=o.evaluated_get(bpy.context.evaluated_depsgraph_get());a=ev.to_mesh()
    if c['kind']=='format':
        out[c['name']]={'matches':bool(a.attributes['match'].data[0].value),'wrong':bool(a.attributes['wrong'].data[0].value),'order':ids}
    elif c['kind']=='vector':
        item=a.attributes['check'].data[0]
        if c['storage']=='INT':value=item.value
        elif hasattr(item,'vector'):value=list(item.vector)
        else:value=list(item.value)
        out[c['name']]={'socket':n.outputs[0].bl_idname,'property':list(n.vector),'observed':value,'storage':c['storage'],'links':vector_links}
        if c['integer']and c['dimensions']==2:out[c['name']]['vector_observation']=list(a.attributes['vector_observation'].data[0].vector)
    else:
        out[c['name']]={'value':a.attributes['check'].data[0].value,'order':ids,'selected':n.value,'branches':{str(j):bool(a.attributes[f'branch_{j}'].data[0].value)for j in c['order']}}
    ev.to_mesh_clear();bpy.data.objects.remove(o,do_unlink=True);bpy.data.node_groups.remove(g);bpy.data.meshes.remove(m)
"""
BODY_COMP="""
import struct
sc=bpy.context.scene;sc.render.engine='CYCLES';sc.cycles.samples=1;sc.cycles.device='CPU'
if hasattr(sc.render,'compositor_device'):sc.render.compositor_device='CPU'
sc.render.resolution_x=sc.render.resolution_y=4;sc.render.resolution_percentage=100
sc.render.image_settings.file_format='OPEN_EXR';sc.render.image_settings.color_mode='RGBA';sc.render.image_settings.color_depth='32'
sc.render.film_transparent=True;sc.view_settings.view_transform='Raw'
for obj in list(bpy.data.objects):bpy.data.objects.remove(obj,do_unlink=True)
bpy.ops.object.camera_add(location=(0,0,4));sc.camera=bpy.context.object
tree=bpy.data.node_groups.new('probe','CompositorNodeTree');sc.compositing_node_group=tree;tree.interface.new_socket('Image',in_out='OUTPUT',socket_type='NodeSocketColor')
def exr_data_window(path):
    b=path.read_bytes()
    assert struct.unpack_from('<I',b)[0]==20000630
    p=8
    while b[p]:
        end=b.index(0,p);name=b[p:end].decode();p=end+1
        end=b.index(0,p);typ=b[p:end].decode();p=end+1
        size=struct.unpack_from('<I',b,p)[0];p+=4
        if name=='dataWindow':
            assert typ=='box2i'and size==16
            x0,y0,x1,y1=struct.unpack_from('<4i',b,p)
            return [x1-x0+1,y1-y0+1]
        p+=size
    raise AssertionError('dataWindow missing')
for i,(size_values,color_integer,color_values) in enumerate((
        ([7,5],False,[.125,.25,.5,.75]),([-3,4],False,[.125,.25,.5,.75]),([1,1],False,[.125,.25,.5,.75]),
        ([5,3],True,[1,-3,7]),([5,3],True,[16777221,17,-71]))):
    tree.nodes.clear()
    size=tree.nodes.new('FunctionNodeInputIntVector');size.vector_dimensions=2;size.vector=size_values
    col=tree.nodes.new('FunctionNodeInputIntVector'if color_integer else'FunctionNodeInputVector');col.vector_dimensions=3 if color_integer else 4;col.vector=color_values
    blank=tree.nodes.new('CompositorNodeBlankImage')
    l1=tree.links.new(size.outputs[0],blank.inputs['Size']);l2=tree.links.new(col.outputs[0],blank.inputs['Color'])
    dst=tree.nodes.new('NodeGroupOutput');tree.links.new(blank.outputs[0],dst.inputs[0])
    fo=tree.nodes.new('CompositorNodeOutputFile');fo.directory=str(D);fo.file_name=f'actual{i}';fo.format.file_format='OPEN_EXR_MULTILAYER';fo.format.color_depth='32';fo.save_as_render=False
    fo.file_output_items.new('RGBA','Probe');tree.links.new(blank.outputs[0],fo.inputs['Probe'])
    path=D/f'render{i}.exr';sc.render.filepath=str(path)
    bpy.ops.render.render(write_still=True)
    file=D/f'actual{i}.exr'
    im=bpy.data.images.load(str(path),check_existing=False);im.alpha_mode='CHANNEL_PACKED'
    out[f'compositor.vector.{i}']={'links':[bool(l1.is_valid),bool(l2.is_valid)],'size_socket':size.outputs[0].bl_idname,'color_socket':col.outputs[0].bl_idname,'size_input':size_values,'color_input':color_values,'color_integer':color_integer,'file_exists':file.exists(),'blank_exr_dimensions':exr_data_window(file)if file.exists()else None,'scene_render_rgba':list(im.pixels[:4])}
    bpy.data.images.remove(im)
"""
def comp_cases():
    values=[([7,5],False,[.125,.25,.5,.75]),([-3,4],False,[.125,.25,.5,.75]),([1,1],False,[.125,.25,.5,.75]),
            ([5,3],True,[1,-3,7]),([5,3],True,[16777221,17,-71])]
    return [dict(name=f'compositor.vector.{i}',kind='comp',size_input=size,color_integer=integer,color_input=color)for i,(size,integer,color)in enumerate(values)]
def native_type(c):
    if c['integer']:return 'IntVec'+str(c['dimensions'])
    return 'Vec'+str(c['dimensions'])
def f32(x):
    import struct
    return struct.unpack('<f',struct.pack('<f',x))[0]
def main():
    import hashlib,math,subprocess
    source=cases();cs=comp_cases();only='--oracle-only'in sys.argv;a={}
    exe=ROOT/'target/codex_w2_nodes/debug/examples/codex_w2_nodes_r6.exe'
    if not only:
        if '--built'not in sys.argv:raise SystemExit('Build R6 under linker token then --built')
        tracked=list((ROOT/'crates/aether_nodes/src').rglob('*.rs'))+[ROOT/'crates/aether_nodes/examples/codex_w2_nodes_r6.rs']
        if not exe.exists()or any(p.stat().st_mtime_ns>exe.stat().st_mtime_ns for p in tracked):raise SystemExit('native binary missing or obsolete')
        a=json.loads(subprocess.check_output([exe],input=json.dumps(source+cs),encoding='utf8',text=True,cwd=ROOT))
        assert a.keys()=={c['name']for c in source+cs}
        # Oracle witnesses are the actual independently evaluated native text;
        # the distinct negative witness is still checked.
        for c in source:
            if c['kind']=='format'and not c.get('expect_error'):
                v=a[c['name']].get('value',{}).get('Text')if isinstance(a[c['name']],dict)else None
                if isinstance(v,str):c['candidate']=v
    with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='codex_w2_r6_')as d:
        d=Path(d);(d/'cases.json').write_text(json.dumps(source),encoding='utf8');o=blender(d,BODY)
    with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='codex_w2_r6_comp_')as d:
        co=blender(Path(d),BODY_COMP)
    assert o.keys()=={c['name']for c in source}and co.keys()=={c['name']for c in cs}
    if only:
        print('Geometry oracle observations:',len(o),o)
        invalid=[k for k,v in o.items()if k.startswith('format.')and not(v['matches']and not v['wrong'])]
        if invalid:print('format candidates not equal to Blender:',invalid);raise SystemExit(1)
        print('Compositor observations:',co)
        for c in co.values():
            assert all(c['links'])
            expected=[max(1,v)for v in c['size_input']]
            if expected!=[1,1]:assert c['blank_exr_dimensions']==expected
            else:assert c['blank_exr_dimensions']in (None,expected)
        return
    rows={}
    def row(c,classes,expected,actual,ok,status,limits):
        rows[c['name']]=dict(bl_idname=classes[0],observed_classes=classes,parameters=c,rust=actual,blender=expected,status=status if ok else'FAILED',
            passed=True if ok and status!='CONTEXT_REQUIRED'else None if ok else False,limits=limits,max_abs_error=0 if ok and status in('EXACT_MATCH','QUALITY_COMPARISON')else None,tolerance=0)
    for c in source:
        k=c['name'];b=o[k];v=a[k]
        if c['kind']=='format':
            witness=b['matches']and not b['wrong']and v.get('order')==b['order']
            if c.get('expect_error'):
                ok=witness and 'combined dynamic width and precision' in v.get('invalid','')
                row(c,['FunctionNodeFormatString'],b,v,ok,'EXPECTED_REFUSAL','Blender clears output for this invalid dynamic format; native returns explicit reason, not a successful empty string.')
            else:
                ok=witness and v.get('value',{}).get('Text')==c['candidate']
                row(c,['FunctionNodeFormatString'],b,v,ok,'EXACT_MATCH','Actual STRING EQUAL compares native result with a negative witness; real ordered Item_n identities also compared.')
        elif c['kind']=='menu':
            m=v['menu']['Menu'];names=['Alpha','Beta','Gamma']
            ok=v['value']==b['value']and v['branches']==b['branches']and v['order']==b['order']and m['selected']==c['selected']and b['selected']==names[c['selected']]and m['items']==[dict(id=i,name=names[i])for i in c['order']]
            row(c,['FunctionNodeInputMenu','GeometryNodeMenuSwitch'],b,v,ok,'EXACT_MATCH','Native typed Graph imported via serde; stable menu enum IDs/order, actual selected branch integer and branch booleans. No eager/lazy field equivalence claim.')
        else:
            ty=native_type(c);expected=c['values']if c['integer']else [f32(x)for x in c['values']]
            exact=v=={ty:expected} and b['property']==expected
            name='FunctionNodeInputIntVector'if c['integer']else'FunctionNodeInputVector'
            if c['integer']:
                # The actual links are invalid, so this is deliberately not a
                # native/Blender value comparison. Native type and bits are
                # independently asserted, and link invalidity is documented.
                row(c,[name],b,v,exact and all(not l['valid']for l in b['links']),'CONTEXT_REQUIRED','Invalid Blender GN int-vector links, no parity claimed for observed zero. Native fixed i32 identity verified independently.')
            elif c['dimensions']==4:
                row(c,[name],b,v,exact and all(l['valid']for l in b['links'])and b['observed']==expected[:3]+[0.],'CONTEXT_REQUIRED','GN Store Named Attribute FLOAT4 consumes Vector3 and drops W. Full vector4 observed independently in actual compositor.')
            else:
                row(c,[name],b,v,exact and all(l['valid']for l in b['links'])and b['observed']==expected,'EXACT_MATCH','Actual GN float vector attributes, exact observed dimensions/components.')
    for c in cs:
        k=c['name'];b=co[k];v=a[k]
        si=c['size_input'];ci=c['color_input'];ty='IntVec3'if c['color_integer']else'Vec4'
        expected_color=ci if c['color_integer']else[f32(x)for x in ci]
        ok=(v.get('size')=={'IntVec2':si} and v.get('color')=={ty:expected_color}and all(b['links'])and b['size_input']==si and b['color_input']==ci)
        dims=[max(1,x)for x in si]
        cls=['FunctionNodeInputIntVector']+([]if c['color_integer']else['FunctionNodeInputVector'])
        if dims==[1,1]:
            row(c,cls,b,v,ok and b['blank_exr_dimensions']is None and not b['file_exists'],'CONTEXT_REQUIRED','Actual Blender File Output does not write 1x1 single-value result; do not score absent EXR as parity.')
        else:
            ok=ok and b['file_exists']and b['blank_exr_dimensions']==dims
            if min(dims)>1:
                rgba=[f32(x)for x in ci]+([1.]if c['color_integer']else[])
                ok=ok and b['scene_render_rgba']==rgba
            row(c,cls,b,v,ok,'QUALITY_COMPARISON','Actual CPU Blank Image EXR dataWindow confirms int2 size (clamped); raw RGBA confirms float4 or explicit int3-to-float color conversion when first pixel is in domain. Native constant typed value tested; not a native compositor node implementation or exact int3 low bits through float conversion.')
    report=dict(blender='5.2.2 LTS',hash=__import__('codex_common').HASH,native_sha256=hashlib.sha256(exe.read_bytes()).hexdigest(),
        cases=rows,passed=sum(c['passed']is True for c in rows.values()),failed=sum(c['status']=='FAILED'for c in rows.values()),
        context_required=sum(c['status']=='CONTEXT_REQUIRED'for c in rows.values()),expected_refusals=sum(c['status']=='EXPECTED_REFUSAL'for c in rows.values()))
    (ROOT/'mapping/codex_w2_nodes_r6_parity_report.json').write_text(json.dumps(report,indent=2,allow_nan=False)+'\n',encoding='utf8')
    print(report['passed'],report['failed'],'context',report['context_required'],'expected refusal',report['expected_refusals'],[(k,v['rust'],v['blender'])for k,v in rows.items()if v['status']=='FAILED'])
    sys.exit(bool(report['failed']))
if __name__=='__main__':main()

