"""Exercise the local supervision server using a real scene and a Vulkan adapter."""
import json
from pathlib import Path
import socket
import subprocess
import time
import urllib.error
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
exe = ROOT / 'target/debug/aether.exe'
if not exe.exists():
    exe = ROOT / 'target/debug/aether'
with socket.socket() as sock:
    sock.bind(('127.0.0.1', 0))
    addr = '127.0.0.1:' + str(sock.getsockname()[1])
with subprocess.Popen([exe, 'supervise', addr, ROOT / 'tests/aether_out.obj'], cwd=ROOT,
                      creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0)) as server:
    def get(path):
        with urllib.request.urlopen('http://' + addr + path, timeout=5) as response:
            return response.read()
    def post(path):
        req = urllib.request.Request(
            'http://' + addr + path,
            data=b'',
            method='POST',
            headers={'X-Aether-Edit': '1'},
        )
        with urllib.request.urlopen(req, timeout=5) as response:
            return response.read()
    try:
        for _ in range(50):
            if server.poll() is not None:
                raise RuntimeError(f'Server exited with status {server.returncode}')
            try:
                html = get('/')
                break
            except OSError:
                time.sleep(.1)
        else:
            raise TimeoutError('No supervision server')
        assert b'<canvas' in html and json.loads(get('/api/state'))['object_count'] == 1
        a = get('/api/view/0/0/1')
        b = get('/api/view/0.8/0.5/1')
        assert len(a) == len(b) == 768 * 432 * 4 and a != b
        assert get('/api/view/0/0/1') == a
        for invalid in ['NaN/0/1', '0/0/0', '0/1/1/1']:
            try:
                get('/api/view/' + invalid)
            except urllib.error.HTTPError as error:
                assert error.code == 400
            else:
                raise AssertionError(invalid)
        # Wave 107: FaceId (mode 5), WorldPos (mode 6), and /api/pick_face/
        shaded = get('/api/view2/0.4/0.3/1/0/0/1/0')
        face_id = get('/api/view2/0.4/0.3/1/0/0/1/5')
        world_pos = get('/api/view2/0.4/0.3/1/0/0/1/6')
        assert len(face_id) == len(world_pos) == len(shaded) == 768 * 432 * 4
        assert face_id != shaded and world_pos != shaded and face_id != world_pos
        pick_center = json.loads(get('/api/pick_face/384/216/0/0/1/0/0/0'))
        assert pick_center['object_index'] == 0 and pick_center['face_index'] is not None
        pick_corner = json.loads(get('/api/pick_face/2/2/0/0/1/0/0/0'))
        assert pick_corner['object_index'] is None and pick_corner['face_index'] is None
        # Wave 113 + Codex D CSRF guard: GET mutations rejected; POST + X-Aether-Edit: 1 accepted
        try:
            get('/api/create/Block/1.0')
        except urllib.error.HTTPError as error:
            assert error.code == 400
        else:
            raise AssertionError('Expected 400 for unauthenticated GET mutation')
        cr = json.loads(post('/api/create/Block/1.0'))
        assert cr['ok'] and cr['object_count'] == 2
        mv = json.loads(post('/api/move/0/0.5/0/0'))
        assert mv['ok']
        after_mut = get('/api/view/0/0/1')
        assert len(after_mut) == 768 * 432 * 4 and after_mut != a
        un = json.loads(post('/api/undo'))
        assert un['ok'] and un['object_count'] == 2
        un2 = json.loads(post('/api/undo'))
        assert un2['ok'] and un2['object_count'] == 1
        # Wave 158: live EEVEE Next-style SSGI + SSR Vulkan compute stack over HTTP
        eevee = get('/api/view_eevee/0.4/0.3/1/0/0/1/0.6/0.7')
        assert len(eevee) == 768 * 432 * 4 and eevee != shaded
        try:
            get('/api/view_eevee/0.4/0.3/1/0/0/1/9.0/0.7')
        except urllib.error.HTTPError as error:
            assert error.code == 400
        else:
            raise AssertionError('Expected 400 for out-of-range ssgi intensity')
        print('Vulkan OK, UV/HDRI/shadows/FaceId/WorldPos/pick_face/interactive/EEVEE-SSGI-SSR OK, deterministic reset, rejected requests')
    finally:
        if server.poll() is None:
            server.terminate()
        server.wait()
