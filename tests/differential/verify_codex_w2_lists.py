"""Typed list functions tested by actual Blender list-consuming sockets."""
import json, hashlib, subprocess, sys,tempfile,math
from pathlib import Path
from codex_common import ROOT,HASH,blender
from verify_codex_w2_nodes import error
def listv(kind,values):
    return {'List':{'element':kind,'values':[{kind:v}for v in values]}}
def cases():
    r=[]
    for label,s,sep in [('split.empty_items','a||Ω|','|'),('split.empty_input','','|'),('split.empty_separator','é🎨',''),('split.multichar','one::two::::three','::')]:
        r.append(dict(name=label,text=s,separator=sep,expect=s.split(sep)if sep else[s],params={},kind='Text',classes=['FunctionNodeSplitString','GeometryNodeListLength','GeometryNodeListGetItem']))
    s='a|b|c|d|e'
    for inverted in (False,True):
        r.append(dict(name='filter.'+str(inverted),text=s,separator='|',op='GeometryNodeFilterList',mode='filter',
            params={'Selection':listv('Bool',[False,False,True,True,True]),'Output':{'Text':'Inverted'if inverted else'Selection'}},expect=list('ab'if inverted else'cde'),kind='Text',
            classes=['FunctionNodeSplitString','GeometryNodeFilterList','GeometryNodeListLength','GeometryNodeListGetItem']))
    for group,select in ((False,False),(True,False),(True,True)):
        ids=[i for i in range(5)if not select or i>=1]
        sorted_ids=sorted(ids,key=lambda i:(i%2 if group else 0,-i));out=list('abcde')
        for dst,source in zip(ids,sorted_ids):out[dst]='abcde'[source]
        r.append(dict(name=f'sort.{group}.{select}',text=s,separator='|',op='GeometryNodeSortList',mode='sort',group=group,select=select,
            params={'Selection':listv('Bool',[i in ids for i in range(5)]),'Sort Weight':listv('Float',[float(-i)for i in range(5)]),'Group ID':listv('Int',[i%2 if group else 0 for i in range(5)])},
            expect=out,kind='Text',classes=['FunctionNodeSplitString','GeometryNodeSortList','GeometryNodeListLength','GeometryNodeListGetItem']))
    r.append(dict(name='field.index',text=None,mode='field_index',params={'Count':{'Int':5},'Field':{'Text':'Index'}},expect=list(range(5)),kind='Int',classes=['GeometryNodeFieldToList','GeometryNodeListLength','GeometryNodeListGetItem']))
    r.append(dict(name='field.constant',text=None,mode='field_constant',params={'Count':{'Int':3},'Value':{'Float':-.75}},expect=[-.75]*3,kind='Float',classes=['GeometryNodeFieldToList','GeometryNodeListLength','GeometryNodeListGetItem']))
    return r
BODY="""
for c in json.loads((D/'cases.json').read_text(encoding='utf8')):
    m=bpy.data.meshes.new('source');m.from_pydata([(0,0,0)],[],[])
    o=bpy.data.objects.new('source',m);bpy.context.scene.collection.objects.link(o)
    g=bpy.data.node_groups.new('list_probe','GeometryNodeTree')
    for io in ('INPUT','OUTPUT'):g.interface.new_socket('Geometry',in_out=io,socket_type='NodeSocketGeometry')
    o.modifiers.new('probe','NODES').node_group=g;src=g.nodes.new('NodeGroupInput').outputs[0];dst=g.nodes.new('NodeGroupOutput').inputs[0]
    kind=c['kind'];socket={'Text':'STRING','Int':'INT','Float':'FLOAT'}[kind]
    idx=g.nodes.new('GeometryNodeInputIndex')
    def compare_index(op,v):
        n=g.nodes.new('FunctionNodeCompare');n.data_type='INT';n.operation=op;ports=[s for s in n.inputs if s.enabled];g.links.new(idx.outputs[0],ports[0]);ports[1].default_value=v
        return n.outputs[0]
    if c['text']is not None:
        split=g.nodes.new('FunctionNodeSplitString');split.inputs['String'].default_value=c['text'];split.inputs['Separator'].default_value=c['separator'];value=split.outputs['List']
        if c.get('mode')=='filter':
            n=g.nodes.new('GeometryNodeFilterList');n.socket_type='STRING';g.links.new(value,n.inputs['List']);g.links.new(compare_index('GREATER_EQUAL',2),n.inputs['Selection'])
            value=n.outputs[c['params']['Output']['Text']]
        if c.get('mode')=='sort':
            n=g.nodes.new('GeometryNodeSortList');n.socket_type='STRING';g.links.new(value,n.inputs['List'])
            w=g.nodes.new('ShaderNodeMath');w.operation='MULTIPLY';g.links.new(idx.outputs[0],w.inputs[0]);w.inputs[1].default_value=-1.;g.links.new(w.outputs[0],n.inputs['Sort Weight'])
            if c['group']:
                group=g.nodes.new('FunctionNodeIntegerMath');group.operation='MODULO';g.links.new(idx.outputs[0],group.inputs[0]);group.inputs[1].default_value=2;g.links.new(group.outputs[0],n.inputs['Group ID'])
            if c['select']:g.links.new(compare_index('GREATER_EQUAL',1),n.inputs['Selection'])
            value=n.outputs[0]
    else:
        n=g.nodes.new('GeometryNodeFieldToList');n.list_items.new(socket,'Value');n.inputs['Count'].default_value=c['params']['Count']['Int']
        if c['mode']=='field_index':g.links.new(idx.outputs[0],n.inputs['Value'])
        else:n.inputs['Value'].default_value=c['params']['Value']['Float']
        value=n.outputs['Value']
    def store(previous,name,ty,field):
        n=g.nodes.new('GeometryNodeStoreNamedAttribute');n.data_type=ty;n.domain='POINT';n.inputs['Name'].default_value=name
        g.links.new(previous,n.inputs['Geometry']);g.links.new(field,n.inputs['Value']);return n.outputs[0]
    length=g.nodes.new('GeometryNodeListLength');length.data_type=socket;g.links.new(value,length.inputs['List'])
    geom=store(src,'length','INT',length.outputs[0])
    for i,candidate in enumerate(c['expect']):
        item=g.nodes.new('GeometryNodeListGetItem');item.socket_type=socket;g.links.new(value,item.inputs['List'])
        item.inputs['Index'].default_value=i;field=item.outputs[0]
        if kind=='Text':
            cmp=g.nodes.new('FunctionNodeCompare');cmp.data_type='STRING';cmp.operation='EQUAL';ports=[s for s in cmp.inputs if s.enabled];g.links.new(field,ports[0]);ports[1].default_value=candidate
            geom=store(geom,'val_'+str(i),'BOOLEAN',cmp.outputs[0])
            wrong=g.nodes.new('FunctionNodeCompare');wrong.data_type='STRING';wrong.operation='EQUAL';ports=[s for s in wrong.inputs if s.enabled];g.links.new(field,ports[0]);ports[1].default_value=candidate+'❌'
            geom=store(geom,'wrong_'+str(i),'BOOLEAN',wrong.outputs[0])
        else:geom=store(geom,'val_'+str(i),socket,field)
    g.links.new(geom,dst);ev=o.evaluated_get(bpy.context.evaluated_depsgraph_get());a=ev.to_mesh()
    out[c['name']]=dict(length=a.attributes['length'].data[0].value,values=[a.attributes['val_'+str(i)].data[0].value for i in range(len(c['expect']))],
        false_witness=[a.attributes['wrong_'+str(i)].data[0].value for i in range(len(c['expect']))]if kind=='Text'else [],element=kind)
    ev.to_mesh_clear();bpy.data.objects.remove(o,do_unlink=True);bpy.data.node_groups.remove(g);bpy.data.meshes.remove(m)
"""
def main():
    source=cases();exe=ROOT/'target/codex_w2_nodes/debug/examples/codex_w2_nodes_r4.exe'
    if '--oracle-only'in sys.argv:
        with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='codex_w2_list_')as d:
            d=Path(d);(d/'cases.json').write_text(json.dumps(source),encoding='utf8');o=blender(d,BODY);print(o);return
    if not exe.exists():raise SystemExit('build codex_w2_nodes_r4 example first')
    tracked=list((ROOT/'crates/aether_nodes/src').rglob('*.rs'))+[ROOT/'crates/aether_nodes/examples/codex_w2_nodes_r4.rs']
    if any(p.stat().st_mtime_ns>exe.stat().st_mtime_ns for p in tracked):raise SystemExit('native binary obsolete')
    a=json.loads(subprocess.check_output([exe,'lists'],input=json.dumps(source),encoding='utf8',text=True,cwd=ROOT))
    for c in source:
        if c['kind']=='Text':c['expect']=a[c['name']].get('values',[])if isinstance(a[c['name']],dict)else []
        assert len(c['expect'])<=100
    with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='codex_w2_list_')as d:
        d=Path(d);(d/'cases.json').write_text(json.dumps(source),encoding='utf8');o=blender(d,BODY)
    rows={}
    for c in source:
        k=c['name'];x=a[k];y=o[k]
        if c['kind']=='Text':
            e=0. if isinstance(x,dict)and x.get('element')=='Text'and x.get('length')==y['length']==len(x.get('values',[]))==len(y['values']) and all(y['values'])and not any(y['false_witness'])else math.inf
        else:e=error(x,{key:y[key]for key in ('length','values','element')})
        rows[k]=dict(bl_idname=c['op']if 'op'in c else ('FunctionNodeSplitString'if c['kind']=='Text'else'GeometryNodeFieldToList'),observed_classes=c['classes'],parameters=c,rust=x,blender=y,max_abs_error=e if math.isfinite(e)else None,tolerance=1e-6,
            status='EXACT_MATCH'if e==0 else'NUMERICAL_MATCH'if e<=1e-6 else'FAILED',passed=e<=1e-6,limits='Actual list length and each item via ListGetItem; string equality true and distinct false witness on Blender. Only exercised types/field patterns.')
    report=dict(blender='5.2.2 LTS',hash=HASH,native_sha256=hashlib.sha256(exe.read_bytes()).hexdigest(),passed=sum(c['passed']for c in rows.values()),failed=sum(not c['passed']for c in rows.values()),cases=rows)
    (ROOT/'mapping/codex_w2_lists_parity_report.json').write_text(json.dumps(report,indent=2,allow_nan=False)+'\n',encoding='utf8')
    print(report['passed'],report['failed'],[(k,c['max_abs_error'])for k,c in rows.items()if not c['passed']]);sys.exit(bool(report['failed']))
if __name__=='__main__':main()
