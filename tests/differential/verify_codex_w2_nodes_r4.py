"""Function node differential: actual fields stored on a one-point Blender mesh."""
import hashlib,json,math,sys,subprocess,tempfile
from pathlib import Path
from codex_common import ROOT,HASH,blender
from verify_codex_w2_nodes import error
def val(x):
    return {'Bool':x}if isinstance(x,bool)else {'Int':x}if isinstance(x,int)else {'Float':x}if isinstance(x,float)else {'Text':x}if isinstance(x,str)else {'Vec3':x}
def make(label,node,props=None,sockets=None,out=None,native_extra=None):
    props=props or{};sockets=sockets or{}
    aliases={'operation':'Operation','data_type':'Data Type','mode':'Mode','rounding_mode':'Rounding Mode'}
    p={aliases[k]:val(v)for k,v in props.items() if k in aliases}
    p.update({k:val(v)for k,v in sockets.items()})
    if out:p['Output']=val(out)
    p.update(native_extra or{})
    return dict(name=label,node='FunctionNode'+node,properties=props,sockets=sockets,output=out,native=p)
def cases():
    r=[]
    for op in ('ADD','SUBTRACT','MULTIPLY','DIVIDE','MULTIPLY_ADD','ABSOLUTE','NEGATE','POWER','MINIMUM','MAXIMUM','SIGN','DIVIDE_ROUND','DIVIDE_FLOOR','DIVIDE_CEIL','FLOORED_MODULO','MODULO','GCD','LCM'):
        for i,(a,b,c) in enumerate(((-7,3,5),(7,-3,-5))):
            s={'Value':a}
            if op not in ('ABSOLUTE','NEGATE','SIGN'):s['Value_001']=b
            if op=='MULTIPLY_ADD':s['Value_002']=c
            r.append(make(f'int.{op}.{i}','IntegerMath',{'operation':op},s))
    for op in ('DIVIDE','DIVIDE_ROUND','DIVIDE_FLOOR','DIVIDE_CEIL','FLOORED_MODULO','MODULO'):
        r.append(make(f'int.zero.{op}','IntegerMath',{'operation':op},{'Value':-7,'Value_001':0}))
    for op in ('AND','OR','NOT','NAND','NOR','XNOR','XOR','IMPLY','NIMPLY'):
        for a,b in ((False,False),(False,True),(True,False),(True,True)):
            s={'Boolean':a}
            if op!='NOT':s['Boolean_001']=b
            r.append(make(f'bool.{op}.{a}.{b}','BooleanMath',{'operation':op},s))
    for op in ('AND','OR','XOR','NOT'):
        s={'A':-135791}
        if op!='NOT':s['B']=257
        r.append(make('bit.'+op,'BitMath',{'operation':op},s))
    for op in ('SHIFT','ROTATE'):
        for shift in (-31,-5,0,9,31):
            r.append(make(f'bit.{op}.{shift}','BitMath',{'operation':op},{'A':-135791,'Shift':shift}))
    for mode in ('ROUND','FLOOR','CEILING','TRUNCATE'):
        for x in (-1.5,-.75,1.5):
            r.append(make(f'float_to_int.{mode}.{x}','FloatToInt',{'rounding_mode':mode},{'Float':x}))
    for ty,a,b in [('FLOAT',.5,.5005),('INT',16777221,16777220),('VECTOR',[1.,2.,3.],[1.5,2.25,2.75])]:
        for op in ('LESS_THAN','LESS_EQUAL','GREATER_THAN','GREATER_EQUAL','EQUAL','NOT_EQUAL'):
            modes=('ELEMENT','LENGTH','AVERAGE','DOT_PRODUCT','DIRECTION')if ty=='VECTOR'else ('ELEMENT',)
            for mode in modes:
                s={'A':a,'B':b}
                if op in ('EQUAL','NOT_EQUAL') and ty!='INT':s['Epsilon']=.001
                if mode=='DOT_PRODUCT':s['C']=14.5
                if mode=='DIRECTION':s['Angle']=.25
                r.append(make(f'compare.{ty}.{mode}.{op}','Compare',dict(data_type=ty,operation=op,mode=mode),s))
    for op in ('EQUAL','NOT_EQUAL'):
        r.append(make(f'compare.string.{op}','Compare',dict(data_type='STRING',operation=op),dict(A='écriture',B='ecriture')))
    for ty in ('FLOAT','INT','BOOLEAN','FLOAT_VECTOR'):
        for seed,id in ((0,0),(-19,1234),(140,-6)):
            s={'Seed':seed,'ID':id}
            if ty=='FLOAT':s.update(Min=-2.5,Max=4.75)
            if ty=='INT':s.update(Min=-30,Max=77)
            if ty=='FLOAT_VECTOR':s.update(Min=[-.5,-2.,0.],Max=[1.5,2.,5.])
            if ty=='BOOLEAN':s.update(Probability=.31)
            r.append(make(f'random.{ty}.{seed}.{id}','RandomValue',dict(data_type=ty),s))
    r.append(make('random.int.full','RandomValue',dict(data_type='INT'),dict(Min=-2147483648,Max=2147483647,ID=17,Seed=-41)))
    for ty,x in [('FLOAT',-.75),('INT',-12345),('VECTOR',[1.,-2.,.5]),('STRING','AéΩ')]:
        for seed in (0,-21):
            r.append(make(f'hash.{ty}.{seed}','HashValue',dict(data_type=ty),dict(Value=x,Seed=seed)))
    r += [
        make('string.length.unicode','StringLength',sockets={'String':'é🎨🇫🇷Z'}),
        make('string.reverse.unicode','ReverseString',sockets={'String':'é🎨🇫🇷Z'}),
        make('string.trim.both','TrimString',sockets={'String':'  *** salon**  ','Characters':'*','Whitespace':True,'Start':True,'End':True}),
        make('string.trim.end','TrimString',sockets={'String':'...AAA....','Characters':'.','Whitespace':False,'Start':False,'End':True}),
        make('string.trim.all','TrimString',sockets={'String':'   ','Characters':'','Whitespace':True,'Start':True,'End':True}),
        make('string.case.lower','SetStringCase',sockets={'String':'Été ABC à','Case':'Lowercase'}),
        make('string.case.upper','SetStringCase',sockets={'String':'Été ABC à','Case':'Uppercase'}),
        make('string.slice','SliceString',sockets={'String':'é🎨🇫🇷Z','Position':1,'Length':3}),
        make('string.slice.negative','SliceString',sockets={'String':'é🎨🇫🇷Z','Position':-1,'Length':3}),
        make('string.find.first','FindInString',sockets={'String':'éΩΩΩ','Search':'Ω','Mode':'From Start'},out='First Found'),
        make('string.find.last','FindInString',sockets={'String':'éΩΩΩ','Search':'Ω','Mode':'From End'},out='First Found'),
        make('string.find.count','FindInString',sockets={'String':'aaaaaa','Search':'aa','Mode':'From Start'},out='Count'),
        make('string.find.missing','FindInString',sockets={'String':'éΩΩΩ','Search':'A','Mode':'From Start'},out='First Found'),
        make('string.match.start','MatchString',sockets={'String':'éABCé','Key':'éA','Operation':'Starts With'}),
        make('string.match.end','MatchString',sockets={'String':'éABCé','Key':'Cé','Operation':'Ends With'}),
        make('string.match.contains','MatchString',sockets={'String':'éABCé','Key':'BC','Operation':'Contains'}),
        make('string.replace','ReplaceString',sockets={'String':'éΩΩΩ','Find':'Ω','Replace':'abc'}),
        make('string.parse.int','StringToValue',props={'data_type':'INT'},sockets={'String':'-ffxyz','Base':16},out='Value'),
        make('string.parse.int.len','StringToValue',props={'data_type':'INT'},sockets={'String':'-ffxyz','Base':16},out='Length'),
        make('string.parse.float','StringToValue',props={'data_type':'FLOAT'},sockets={'String':'-1.25e2kg'},out='Value'),
        make('string.parse.float.len','StringToValue',props={'data_type':'FLOAT'},sockets={'String':'-1.25e2kg'},out='Length'),
        make('string.parse.invalid','StringToValue',props={'data_type':'FLOAT'},sockets={'String':'salon'},out='Value'),
        make('string.to.int.hex','ValueToString',props={'data_type':'INT'},sockets={'Value':-12345,'Base':16,'Padding':9}),
        make('string.to.float','ValueToString',props={'data_type':'FLOAT'},sockets={'Value':-1.125,'Decimals':2}),
    ]
    candidates={
        'string.reverse.unicode':'Z🇷🇫🎨é',
        'string.trim.both':'salon',
        'string.trim.end':'...AAA',
        'string.trim.all':'   ',
        'string.case.lower':'été abc à',
        'string.case.upper':'ÉTÉ ABC À',
        'string.slice':'🎨🇫🇷',
        'string.slice.negative':'é🎨',
        'string.replace':'éabcabcabc',
        'string.to.int.hex':'-00003039',
        'string.to.float':'-1.12',
    }
    for c in r:
        if c['name']in candidates:c['candidate']=candidates[c['name']]
    return r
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
        if k=='ID':
            constant=g.nodes.new('FunctionNodeInputInt');constant.integer=v;g.links.new(constant.outputs[0],socket)
        else:socket.default_value=v
    output=n.outputs[c['output']]if c['output']else n.outputs[0]
    kinds={'NodeSocketInt':'INT','NodeSocketFloat':'FLOAT','NodeSocketBool':'BOOLEAN','NodeSocketVector':'FLOAT_VECTOR','NodeSocketString':'STRING','NodeSocketColor':'FLOAT_COLOR'}
    t=kinds[output.bl_idname]
    string_result=t=='STRING'
    if string_result:
        # Store Named Attribute rejects STRING for actual mesh components despite
        # its static RNA enum. Observe string equality with an actual Blender
        # STRING Compare and store its BOOLEAN result; this is an exact equality
        # assertion of the candidate, not an inferred string from geometry.
        compare=g.nodes.new('FunctionNodeCompare');compare.data_type='STRING';compare.operation='EQUAL'
        available=[s for s in compare.inputs if s.enabled]
        g.links.new(output,available[0]);available[1].default_value=c['candidate']
        wrong=g.nodes.new('FunctionNodeCompare');wrong.data_type='STRING';wrong.operation='EQUAL'
        negative=[s for s in wrong.inputs if s.enabled];g.links.new(output,negative[0]);negative[1].default_value=c['candidate']+'❌'
        output=compare.outputs[0];t='BOOLEAN'
    store=g.nodes.new('GeometryNodeStoreNamedAttribute');store.data_type=t;store.domain='POINT';store.inputs['Name'].default_value='check'
    g.links.new(src,store.inputs['Geometry']);g.links.new(output,store.inputs['Value'])
    last=store.outputs[0]
    if string_result:
        neg=g.nodes.new('GeometryNodeStoreNamedAttribute');neg.data_type='BOOLEAN';neg.domain='POINT';neg.inputs['Name'].default_value='check_wrong'
        g.links.new(last,neg.inputs['Geometry']);g.links.new(wrong.outputs[0],neg.inputs['Value']);last=neg.outputs[0]
    g.links.new(last,dst)
    ev=o.evaluated_get(bpy.context.evaluated_depsgraph_get());a=ev.to_mesh();item=a.attributes['check'].data[0]
    v=list(item.vector)if t=='FLOAT_VECTOR'else list(item.color)if t=='FLOAT_COLOR'else item.value
    if isinstance(v,bytes):v=v.decode('utf8')
    out[c['name']]={'candidate':c['candidate'],'equals_candidate':bool(v),'equals_distinct':bool(a.attributes['check_wrong'].data[0].value)}if string_result else v
    ev.to_mesh_clear();bpy.data.objects.remove(o,do_unlink=True);bpy.data.node_groups.remove(g);bpy.data.meshes.remove(m)
"""
def main():
    source=cases()
    exe=ROOT/'target/codex_w2_nodes/debug/examples/codex_w2_nodes_r4.exe'
    if '--oracle-only'in sys.argv:
        with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='codex_w2_r4_')as d:
            d=Path(d);(d/'cases.json').write_text(json.dumps(source),encoding='utf8');o=blender(d,BODY)
            print(len(o),{k:v for k,v in o.items()if k.startswith('string.')});return
    if '--built'not in sys.argv:subprocess.run(['cargo','build','--offline','--profile','test','--jobs','2','--target-dir','target/codex_w2_nodes','-p','aether_nodes','--example','codex_w2_nodes_r4'],cwd=ROOT,check=True)
    else:
        tracked=list((ROOT/'crates/aether_nodes/src').rglob('*.rs'))+[ROOT/'crates/aether_nodes/examples/codex_w2_nodes_r4.rs']
        if not exe.exists()or any(p.stat().st_mtime_ns>exe.stat().st_mtime_ns for p in tracked):raise SystemExit('native binary missing or obsolete')
    a=json.loads(subprocess.check_output([exe],input=json.dumps(source),encoding='utf8',text=True,cwd=ROOT))
    for c in source:
        if 'candidate'in c:
            c['candidate']=a[c['name']]if isinstance(a[c['name']],str)else ''
    with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='codex_w2_r4_')as d:
        d=Path(d);(d/'cases.json').write_text(json.dumps(source),encoding='utf8');o=blender(d,BODY)
    assert a.keys()==o.keys()=={c['name']for c in source}
    rows={}
    for c in source:
        k=c['name'];e=(0. if isinstance(a[k],str)and o[k]=={'candidate':a[k],'equals_candidate':True,'equals_distinct':False}else math.inf)if 'candidate'in c else error(a[k],o[k])
        rows[k]=dict(bl_idname=c['node'],parameters=c,rust=a[k],blender=o[k],max_abs_error=e if math.isfinite(e)else None,tolerance=1e-6,
            status='EXACT_MATCH'if e==0 else'NUMERICAL_MATCH'if e<=1e-6 else'FAILED',passed=e<=1e-6,
            limits='Actual Blender STRING Compare tests the native candidate for exact string equality (mesh string storage unsupported). No inferred output string.'if 'candidate'in c else 'Observed actual function output through StoreNamedAttribute on a one-point mesh, not blanket class parity.')
    report=dict(blender='5.2.2 LTS',hash=HASH,native_sha256=hashlib.sha256(exe.read_bytes()).hexdigest(),passed=sum(c['passed']for c in rows.values()),failed=sum(not c['passed']for c in rows.values()),cases=rows)
    (ROOT/'mapping/codex_w2_nodes_r4_parity_report.json').write_text(json.dumps(report,indent=2,allow_nan=False)+'\n',encoding='utf8')
    print(report['passed'],report['failed'],[(k,c['max_abs_error'])for k,c in rows.items()if not c['passed']]);sys.exit(bool(report['failed']))
if __name__=='__main__':main()

