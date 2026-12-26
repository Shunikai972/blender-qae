import json, struct, subprocess, tempfile, re, hashlib
from pathlib import Path
from codex_common import ROOT, HASH, blender
EXE = ROOT / 'target/mistral_supervisor/build/debug/aether.exe'
REPORT = ROOT / 'mapping/mistral_material_exports_world_report.json'
raw, ref, checks, files, paths = [], {}, {}, {}, []
def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest()
def rounded(vs): return {tuple(round(float(x), 5) for x in v) for v in vs}
def glb(path):
    b = path.read_bytes(); assert b[:4]==b'glTF' and struct.unpack_from('<II',b,4)==(2,len(b)); n = struct.unpack_from('<I', b, 12)[0]; assert b[16:20]==b'JSON'
    doc = json.loads(b[20:20+n]); off = 20+n
    bn = struct.unpack_from('<I', b, off)[0]; assert b[off+4:off+8]==b'BIN\0'; binary = b[off+8:off+8+bn]; assert len(binary)==bn
    identities={'matrix':[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1],'translation':[0,0,0],'rotation':[0,0,0,1],'scale':[1,1,1]}
    for node in doc.get('nodes',[]):
        assert all(k not in node or node[k]==v for k,v in identities.items())
    out = {}
    for m in doc.get('meshes', []):
        pts = set()
        for p in m.get('primitives', []):
            a = doc['accessors'][p['attributes']['POSITION']]; v = doc['bufferViews'][a['bufferView']]; assert a['componentType']==5126 and a['type']=='VEC3' and v.get('buffer',0)==0
            start = v.get('byteOffset', 0) + a.get('byteOffset', 0); stride = v.get('byteStride', 12)
            for i in range(a['count']):
                pts.add(tuple(round(x, 5) for x in struct.unpack_from('<3f', binary, start+i*stride)))
        out[m['name']] = pts
    return doc, out
def usda(path):
    text = path.read_text(); out = {}
    for m in re.finditer(r'def Mesh "([^"]+)"(.*?)(?=\n\s*def Mesh |\Z)', text, re.S):
        q = re.search(r'point3f\[\]\s+points\s*=\s*\[(.*?)\]', m.group(2), re.S)
        if q:
            nums = [float(x) for x in re.findall(r'[-+]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][-+]?\d+)?', q.group(1))]
            out[m.group(1)] = {tuple(round(nums[i+j], 5) for j in range(3)) for i in range(0, len(nums), 3)}
    return text, out
body = '''import bpy
from mathutils import Matrix
out = {}
bpy.ops.object.select_all(action="SELECT"); bpy.ops.object.delete(use_global=False)
def cube(name, loc):
    bpy.ops.mesh.primitive_cube_add(size=2, location=loc)
    o = bpy.context.object; o.name = name; return o
p = cube("Parent", (10,0,0)); c = cube("Child", (2,0,0)); g = cube("Grandchild", (0,5,0))
for o, parent, loc in ((c,p,(2,0,0)), (g,c,(0,5,0))):
    o.parent = parent; o.matrix_parent_inverse = Matrix.Identity(4); o.location = loc
bpy.context.view_layer.update()
out["vertices"] = {o.name: [list(o.matrix_world @ v.co) for v in o.data.vertices] for o in (p,c,g)}
'''
def close(a,b): a=a if isinstance(a,list) else [a]; b=b if isinstance(b,list) else [b]; return len(a)==len(b) and all(abs(x-y)<1e-5 for x,y in zip(a,b))
try:
    (ROOT/'tests').mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=ROOT/'tests') as td:
        ref = blender(Path(td), body); td = Path(td)
        gp, up, tp = td/'world.glb', td/'world.usda', td/'child.glb'; paths = [gp,up,tp]
        names = ['Parent','Child','Grandchild']
        calls = [
            ('mesh.create', {'name':'Parent','size':2,'location':[10,0,0]}),
            ('mesh.create', {'name':'Child','size':2,'location':[2,0,0]}),
            ('mesh.create', {'name':'Grandchild','size':2,'location':[0,5,0]}),
            ('operator.execute', {'idname':'object.parent_set','params':{'object':'Child','parent':'Parent'}}),
            ('operator.execute', {'idname':'object.parent_set','params':{'object':'Grandchild','parent':'Child'}}),
            ('io.export_glb_pbr_anim', {'path':str(gp),'base_color':[0.2,0.3,0.4],'metallic':0.3,'roughness':0.7}),
            ('io.export_usda_materials', {'path':str(up),'base_color':[0.2,0.3,0.4],'metallic':0.3,'roughness':0.7}),
            ('io.export_textured_glb', {'path':str(tp),'object':'Child'})]
        msgs = [{'jsonrpc':'2.0','id':1,'method':'initialize','params':{'protocolVersion':'2025-11-25','capabilities':{},'clientInfo':{'name':'probe','version':'1'}}}, {'jsonrpc':'2.0','method':'notifications/initialized','params':{}}]
        for i,(name,args) in enumerate(calls,2): msgs.append({'jsonrpc':'2.0','id':i,'method':'tools/call','params':{'name':name,'arguments':args}})
        proc = subprocess.run([str(EXE),'mcp-stdio'], input='\n'.join(json.dumps(m) for m in msgs)+'\n', text=True, capture_output=True, timeout=120,cwd=ROOT,encoding='utf8')
        raw = [json.loads(s) for s in proc.stdout.splitlines() if s.strip().startswith('{')]
        expected_ids = list(range(1,len(calls)+2))
        checks['protocol'] = {'pass':proc.returncode==0 and [r.get('id') for r in raw]==expected_ids and all('error' not in r and not r.get('result',{}).get('isError',False) for r in raw), 'actual':[r.get('id') for r in raw], 'reference':expected_ids}
        doc, actual_glb = glb(gp); utext, actual_usda = usda(up); tdoc, actual_tex = glb(tp)
        expected = {k:rounded(v) for k,v in ref['vertices'].items()}
        for label, actual in [('glb_world_vertices',actual_glb),('usda_world_vertices',actual_usda)]:
            checks[label] = {'pass':actual==expected,'actual':actual,'reference':expected}
        checks['textured_child_vertices'] = {'pass':set(actual_tex)=={'Child'} and actual_tex['Child']==expected['Child'], 'actual':actual_tex, 'reference':{'Child':expected['Child']}}
        mats = doc.get('materials', [])
        pbr_ok = len(mats)==3 and all(close(m.get('pbrMetallicRoughness',{}).get('baseColorFactor',[]),[0.2,0.3,0.4,1]) and close(m.get('pbrMetallicRoughness',{}).get('metallicFactor',[]),[0.3]) and close(m.get('pbrMetallicRoughness',{}).get('roughnessFactor',[]),[0.7]) for m in mats)
        checks['pbr_material'] = {'pass':pbr_ok,'actual':mats,'reference':{'baseColorFactor':[0.2,0.3,0.4,1],'metallicFactor':0.3,'roughnessFactor':0.7}}
        attrs = [p.get('attributes',{}) for m in tdoc.get('meshes',[]) for p in m.get('primitives',[])]
        tex_ok = any(i.get('mimeType')=='image/png' for i in tdoc.get('images',[])) and all('TEXCOORD_0' in a for a in attrs) and any('baseColorTexture' in m.get('pbrMetallicRoughness',{}) for m in tdoc.get('materials',[]))
        checks['texture'] = {'pass':tex_ok,'actual':{'images':tdoc.get('images',[]),'attributes':attrs},'reference':{'mimeType':'image/png','TEXCOORD_0':True}}
        bindings = re.findall(r'rel material:binding\s*=\s*</World/Looks/([^>]+)_Mat>',utext)
        checks['usda_material_binding'] = {'pass':'def Material' in utext and sorted(bindings)==sorted(names),'actual':{'material_defs':utext.count('def Material'),'bindings':len(bindings)},'reference':'all three meshes bound to a material'}
        files.update({p.name:sha(p) for p in paths if p.exists()})
except Exception as e:
    checks['exception'] = {'pass':False,'actual':repr(e),'reference':'no exception'}
for p in paths:
    if p.exists(): files[p.name] = sha(p)
for c in checks.values(): c['file_hashes'] = files
prior = json.loads(REPORT.read_text()) if REPORT.exists() else None
REPORT.parent.mkdir(parents=True,exist_ok=True)
REPORT.write_text(json.dumps({'exe':str(EXE),'exe_sha256':sha(EXE),'raw_replies':raw,'reference':ref,'checks':checks,'files':files,'blender_build_hash':HASH,'prior_report':prior},indent=2,default=lambda o:sorted(o) if isinstance(o,set) else str(o)))
raise SystemExit(0 if checks and all(c.get('pass') for c in checks.values()) else 1)
