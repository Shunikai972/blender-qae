import hashlib,json,re,struct,subprocess,tempfile
from pathlib import Path
from codex_common import ROOT,HASH,blender

def req(ok,msg):
    if not ok:raise AssertionError(msg)
def close(a,b):
    return len(a)==len(b) and all(abs(float(x)-float(y))<=1e-6 for x,y in zip(a,b))
def sha(p):
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def bounds(vs):
    return {'center':[sum(v[i] for v in vs)/len(vs) for i in range(3)],'min':[min(v[i] for v in vs) for i in range(3)],'max':[max(v[i] for v in vs) for i in range(3)]}

def main():
    report={'checks':{}};path=ROOT/'mapping/mistral_world_routes_report.json'
    if path.exists():
        try:report['previous']=json.loads(path.read_text(encoding='utf8'))
        except Exception as e:report['previous_error']=repr(e)
    try:
        exe=ROOT/'target/mistral_supervisor/build/debug/aether.exe'
        if not exe.exists():exe=exe.with_name('aether')
        if not exe.exists():raise FileNotFoundError('aether executable not found')
        report['exe_sha256']=sha(exe)
        body=r'''import bpy
from mathutils import Matrix,Vector
bpy.ops.object.select_all(action='SELECT');bpy.ops.object.delete(use_global=False)
bpy.ops.mesh.primitive_cube_add(size=2,location=(10,0,0));p=bpy.context.object;p.name='Parent'
bpy.ops.mesh.primitive_cube_add(size=2,location=(2,0,0));c=bpy.context.object;c.name='Child';c.parent=p
c.matrix_parent_inverse=Matrix.Identity(4);c.location=(2,0,0);bpy.context.view_layer.update()
dg=bpy.context.evaluated_depsgraph_get();ce=c.evaluated_get(dg);vs=[ce.matrix_world@v.co for v in ce.data.vertices]
center=[sum(v[i] for v in vs)/len(vs) for i in range(3)];lo=[min(v[i] for v in vs) for i in range(3)];hi=[max(v[i] for v in vs) for i in range(3)]
origin=Vector((12,-5,0))
hit,loc,norm,index,obj,matrix=bpy.context.scene.ray_cast(dg,origin,(0,1,0))
out['result']={'center':center,'min':lo,'max':hi,'vertices':[list(v) for v in vs],'hit':hit,'point':list(loc),'distance':(loc-origin).length}'''
        with tempfile.TemporaryDirectory(dir=ROOT/'tests') as td:
            td=Path(td);ref=blender(td,body)['result']
            report['blender']=ref;report['blender_hash']=HASH
            req(close(ref['center'],[12,0,0]) and close(ref['min'],[11,-1,-1]) and close(ref['max'],[13,1,1]),'Blender bounds')
            req(ref['hit'] and close(ref['point'],[12,-1,0]) and abs(ref['distance']-4)<=1e-6,'Blender raycast')
            glb=td/'child_world.glb';usda=td/'child_world.usda'
            reqs=[{'jsonrpc':'2.0','id':1,'method':'initialize','params':{'protocolVersion':'2025-11-25','capabilities':{},'clientInfo':{'name':'world-routes-probe','version':'1'}}},{'jsonrpc':'2.0','method':'notifications/initialized'}]
            calls=[(2,'mesh.create',{'name':'Parent','size':2,'location':[10,0,0]}),(3,'mesh.create',{'name':'Child','size':2,'location':[2,0,0]}),(4,'operator.execute',{'idname':'object.parent_set','params':{'object':'Child','parent':'Parent'}}),(5,'mesh.create',{'name':'Probe','size':2,'location':[16,0,0]}),(6,'geometry.describe',{'object':'Child','lod':2}),(7,'geometry.get_vertices',{'object':'Child','stage':'evaluated'}),(8,'geometry.get_bounds',{'object':'Child','stage':'source'}),(9,'spatial.raycast',{'object':'Child','origin':[12,-5,0],'direction':[0,1,0]}),(10,'spatial.contains',{'object':'Child','point':[12,0,0]}),(11,'spatial.clearance',{'object_a':'Child','object_b':'Probe'}),(12,'io.export_glb',{'object':'Child','path':str(glb)}),(13,'io.export_usda',{'object':'Child','path':str(usda)})]
            reqs += [{'jsonrpc':'2.0','id':i,'method':'tools/call','params':{'name':n,'arguments':a}} for i,n,a in calls]
            p=subprocess.run([str(exe),'mcp-stdio'],input='\n'.join(json.dumps(r) for r in reqs)+'\n',text=True,encoding='utf8',capture_output=True,timeout=60,cwd=ROOT)
            report['native']={'returncode':p.returncode,'stdout':p.stdout,'stderr':p.stderr};responses={}
            for line in p.stdout.splitlines():
                try:o=json.loads(line)
                except json.JSONDecodeError:continue
                if isinstance(o,dict) and isinstance(o.get('id'),(int,float)):responses[int(o['id'])]=o
            report['responses']=responses
            def result(i,error=False):
                r=responses[i];req('error' not in r,repr(r));x=r['result'];req(bool(x.get('isError',False))==error,repr(x));return x
            def data(i):return result(i)['structuredContent']['data']
            def check(name,fn):
                try:fn();report['checks'][name]={'pass':True}
                except Exception as e:report['checks'][name]={'pass':False,'error':repr(e)}
            def glb_positions(path):
                b=path.read_bytes();req(b[:4]==b'glTF' and struct.unpack_from('<I',b,4)[0]==2 and struct.unpack_from('<I',b,8)[0]==len(b),'GLB header')
                off=12;chunks={}
                while off<len(b):
                    n,t=struct.unpack_from('<II',b,off);off+=8;req(off+n<=len(b),'GLB chunk');chunks[t]=b[off:off+n];off+=n
                req(0x4E4F534A in chunks and 0x004E4942 in chunks,'GLB chunks')
                doc=json.loads(chunks[0x4E4F534A].decode('utf8').rstrip(chr(0)+' '));bin=chunks[0x004E4942]
                ai=next(p['attributes']['POSITION'] for m in doc.get('meshes',[]) for p in m['primitives'] if 'POSITION' in p['attributes'])
                a=doc['accessors'][ai];bv=doc['bufferViews'][a['bufferView']];req(a['componentType']==5126 and a['type']=='VEC3' and bv.get('buffer',0)==0,'POSITION accessor')
                start=bv.get('byteOffset',0)+a.get('byteOffset',0);stride=bv.get('byteStride',12) or 12
                return [struct.unpack_from('<fff',bin,start+i*stride) for i in range(a['count'])]
            def usda_positions():
                text=usda.read_text(encoding='utf8');m=re.search(r'point3[fd]\[\]\s+points\s*=\s*\[(.*?)\]',text,re.S);req(m,'USDA points')
                return [[float(x) for x in p.split(',')] for p in re.findall(r'\(([^)]*)\)',m.group(1))]
            def same(vs,label):
                b=bounds(vs);req(all(close(b[k],ref[k]) for k in ('center','min','max')),label)
            def vertices():
                got=[v['co'] for v in data(7)['vertices']];left=list(ref['vertices']);req(len(got)==len(left),'vertex count')
                for v in got:
                    for j,w in enumerate(left):
                        if close(v,w):left.pop(j);break
                    else:raise AssertionError('vertex mismatch')
            check('rpc_errors',lambda:(req(p.returncode==0,'native exit code'),[result(i) for i in range(1,14)]))
            check('describe',lambda:[req(close(data(6)[k],ref[r]),k) for k,r in (('center','center'),('bounds_min','min'),('bounds_max','max'))])
            check('vertices',vertices)
            check('source_bounds',lambda:[req(close(data(8)[k],v),k) for k,v in (('center',[0,0,0]),('min',[-1,-1,-1]),('max',[1,1,1]))])
            check('raycast',lambda:(req(close(data(9)['point'],[12,-1,0]),'point'),req(abs(float(data(9)['distance'])-4)<=1e-6,'distance')))
            check('contains',lambda:req(data(10)['inside'] is True,'inside'))
            check('clearance',lambda:req(abs(float(data(11)['minimum_distance_m'])-2.0)<=1e-6,'clearance'))
            check('glb',lambda:same(glb_positions(glb),'GLB positions'))
            check('usda',lambda:same(usda_positions(),'USDA positions'))
            report['export_sha256']={p.name:sha(p) for p in (glb,usda) if p.exists()}
            report['tool_status']={str(i):('missing' if i not in responses else 'error' if 'error' in responses[i] else 'isError' if responses[i].get('result',{}).get('isError') else 'ok') for i,_,_ in calls}
    except Exception as e:report['error']=repr(e)
    report['ok']='error' not in report and len(report['checks'])==9 and all(c['pass'] for c in report['checks'].values())
    path.parent.mkdir(parents=True,exist_ok=True);path.write_text(json.dumps(report,indent=2),encoding='utf8')
    if not report['ok']:raise SystemExit(1)
if __name__=='__main__':main()
