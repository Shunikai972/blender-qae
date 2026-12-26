import os
import json,subprocess,pathlib,hashlib,queue,threading,socket,time,base64,struct
from http.client import HTTPConnection
ROOT=pathlib.Path(__file__).resolve().parents[2]
exe=pathlib.Path(os.environ.get("AETHER_EXE", str(ROOT/"target/debug/aether.exe"))).resolve()
fixture=ROOT/'tests/ref_cube_522.blend'
initial=hashlib.sha256(fixture.read_bytes()).hexdigest()
def test(http):
    if http:
        with socket.socket() as s:s.bind(('127.0.0.1',0));port=s.getsockname()[1]
        args=[str(exe),'mcp-http',f'127.0.0.1:{port}']
    else:args=[str(exe),'mcp-stdio']
    p=subprocess.Popen(args,cwd=ROOT,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
    lines=queue.Queue()
    threading.Thread(target=lambda:[lines.put(l) for l in iter(p.stdout.readline,b'')],daemon=True).start()
    threading.Thread(target=lambda:p.stderr.read(),daemon=True).start()
    counter=0
    def send(method,params,notify=False):
        nonlocal counter
        counter+=1;packet={'jsonrpc':'2.0','method':method,'params':params}
        if not notify:packet['id']=counter
        wire=json.dumps(packet).encode()
        if http:
            conn=HTTPConnection('127.0.0.1',port,timeout=200)
            try:
                for _ in range(50):
                    try:conn.connect();break
                    except ConnectionRefusedError:time.sleep(.1)
                conn.request('POST','/mcp',wire,{'Content-Type':'application/json','Accept':'application/json, text/event-stream'})
                resp=conn.getresponse();raw=resp.read()
                if notify:assert resp.status==202;return
                assert resp.status==200,(resp.status,raw)
            finally:conn.close()
        else:
            p.stdin.write(wire+b'\n');p.stdin.flush()
            if notify:return
            raw=lines.get(timeout=200)
        data=json.loads(raw);assert data['id']==counter;return data['result']
    def tool(n,**args):return send('tools/call',{'name':'blender.perception.'+n,'arguments':args})
    try:
        send('initialize',{'protocolVersion':'2025-11-25','capabilities':{},'clientInfo':{'name':'review-test','version':'1'}})
        send('notifications/initialized',{},True)
        listing=send('tools/list',{});names=[t['name'] for t in listing['tools']]
        while 'nextCursor' in listing:
            listing=send('tools/list',{'cursor':listing['nextCursor']});names.extend(t['name'] for t in listing['tools'])
        assert 'blender.perception.render_review' in names and 'blender.perception.methods' in names
        m=tool('methods',name='mesh.qa');assert not m.get('isError'),m
        spec={'object_name':'Cube','width':160,'height':120,'samples':2,'view':'front','world_points':[[0,-1,0]],'visibility_grid':[8,8],'target_mask':True,'surface_pixels':[[80,60],[0,0],[90,65]]}
        r=tool('render_review',blend_relative='tests/ref_cube_522.blend',spec=spec)
        assert not r.get('isError'),str(r)[:500]
        rep=r['structuredContent']; image=[x for x in r['content'] if x['type']=='image'];assert len(image)==2 and all(x['mimeType']=='image/png' for x in image)
        raw=base64.b64decode(image[0]['data'],validate=True)
        assert raw[:8]==b'\x89PNG\r\n\x1a\n';assert struct.unpack('>II',raw[16:24])==(160,120)
        assert rep['image_sha256']==hashlib.sha256(raw).hexdigest();assert rep['image_bytes']==len(raw)
        rel=ROOT/rep['image_relative'];assert rel.resolve().is_relative_to((ROOT/'target/aether_perception_reviews').resolve());assert rel.read_bytes()==raw
        mask=base64.b64decode(image[1]['data'],validate=True);mr=rep['target_mask'];assert mask[:8]==b'\x89PNG\r\n\x1a\n' and struct.unpack('>II',mask[16:24])==(160,120)
        assert mr['sha256']==hashlib.sha256(mask).hexdigest() and mr['image_bytes']==len(mask);assert (ROOT/mr['image_relative']).read_bytes()==mask
        assert mr['projected_point_membership'][0]['selected_object_at_pixel'] is True
        a,b,c=rep['surface_samples']['samples'];assert a['selected_object_at_pixel'] and not b['selected_object_at_pixel'] and c['selected_object_at_pixel']
        assert abs(a['depth_world']-5)<1e-4 and abs(a['position_world'][1]+1)<1e-4 and abs(a['shading_normal_world'][1]+1)<1e-4
        assert all(b[k] is None for k in ('depth_world','position_world','shading_normal_world','uv_render','diffuse_color_linear','glossy_color_linear'))
        candidate=a['nearest_mesh_face_candidate'];assert candidate['evaluated_face_index']==3 and candidate['source_face_candidate_index']==3 and candidate['distance_world']<1e-5 and candidate['vertex_indices']==[4,5,1,0] and b['nearest_mesh_face_candidate'] is None
        assert len(rep['surface_samples']['pass_evidence'])==6 and not list(rel.parent.glob('*.exr'))
        assert mr['pixels']==5184 and mr['bounding_box_pixels_inclusive_top_left']==[44,24,115,95]
        assert rep['backend']=='blender_official' and rep['resolution']==[160,120]
        x,y=rep['projection']['points'][0]['pixel_full_frame_top_left'];assert abs(x-80)<.01 and abs(y-60)<.01
        assert rep['visibility_grid']['background_count']==48 and rep['visibility_grid']['object_table'][0]['sample_count']==16
        reqs=[{'method':'scene.bounds','limit':4},{'method':'mesh.qa','object_name':'Cube','profile':'closed_surface'},{'method':'mesh.edge_profile','object_name':'Cube','min_angle_degrees':45}]
        capture=tool('capture',blend_relative='tests/ref_cube_522.blend',requests=reqs);assert not capture.get('isError'),capture
        assert len(capture['structuredContent']['results'])==3
        assert all(x.get('data') and not x.get('error') for x in capture['structuredContent']['results']),capture
        assert tool('render_review',blend_relative='../outside.blend',spec=spec).get('isError')
        assert tool('render_review',blend_relative='tests/ref_cube_522.blend',spec={**spec,'width':1025}).get('isError')
        assert tool('render_review',blend_relative='tests/ref_cube_522.blend',spec={**spec,'engine':'BLENDER_WORKBENCH'}).get('isError')
        assert tool('render_review',blend_relative='tests/ref_cube_522.blend',spec={**spec,'surface_pixels':[[-1,0]]}).get('isError')
        assert tool('render_review',blend_relative='tests/ref_cube_522.blend',spec={**spec,'target_mask':False}).get('isError')
        plain=tool('render_review',blend_relative='tests/ref_cube_522.blend',spec={**spec,'target_mask':False,'surface_pixels':None});assert not plain.get('isError') and plain['structuredContent']['target_mask'] is None and len([x for x in plain['content'] if x['type']=='image'])==1
        return {'transport':'http' if http else 'stdio','method':m['structuredContent'],'report':rep,'capture':capture['structuredContent'],'invalid_rejected':5}
    finally:
        if p.poll() is None:p.terminate()
        try:p.wait(timeout=10)
        except subprocess.TimeoutExpired:p.kill();p.wait(timeout=10)
results=[test(False),test(True)]
assert hashlib.sha256(fixture.read_bytes()).hexdigest()==initial
(ROOT/'target/mistral_supervisor/hybrid_mcp_surface_report.json').write_text(json.dumps(results,indent=2))
print('HYBRID_MCP_SURFACE_PASS',[(r['transport'],r['report']['image_bytes'],r['report']['image_sha256']) for r in results])
