import argparse,json,math,os,subprocess,sys,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
BLENDER=r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
PROBE=r'''
import bpy, json, math, os
assert bpy.app.version == (5, 2, 2), bpy.app.version
assert bpy.app.build_hash.decode() == 'd13f752e3b9c', bpy.app.build_hash
sc = bpy.context.scene
sc.render.engine = 'CYCLES'; sc.cycles.device = 'CPU'; sc.cycles.samples = 1; sc.cycles.use_adaptive_sampling = False
if hasattr(sc.render, 'compositor_device'):
    sc.render.compositor_device = 'CPU'
sc.render.resolution_x = sc.render.resolution_y = 16; sc.render.resolution_percentage = 100
sc.render.film_transparent = True; sc.render.use_compositing = True; sc.view_settings.view_transform = 'Raw'
sc.render.image_settings.file_format = 'OPEN_EXR'; sc.render.image_settings.color_mode = 'RGBA'; sc.render.image_settings.color_depth = '32'
cam = bpy.data.objects.new('NanoCamera', bpy.data.cameras.new('NanoCamera')); sc.collection.objects.link(cam); sc.camera = cam
xs = [-2., -0.5, -0.49, 0., 0.49, 0.5, 0.51, 0.99, 1., 1.49, 1.5, 1.51, 2., 2.49, 2.5, 3.]
values = []
for y in range(16):
    for x in range(16):
        v = xs[(x + y) % 16]; values.extend([v, v, v, 1.0])
im = bpy.data.images.new('NanoInput', width=16, height=16, float_buffer=True, alpha=True); im.colorspace_settings.name = 'Non-Color'; im.alpha_mode = 'CHANNEL_PACKED'; im.pixels.foreach_set(values); im.update()
tree = bpy.data.node_groups.new('NanoIDMask', 'CompositorNodeTree'); sc.compositing_node_group = tree
tree.interface.new_socket('Image', in_out='OUTPUT', socket_type='NodeSocketColor')
cases = []
for index, aa in [(0, False), (1, False), (2, False), (1, True)]:
    tree.nodes.clear()
    source = tree.nodes.new('CompositorNodeImage'); source.image = im
    mask = tree.nodes.new('CompositorNodeIDMask'); output = tree.nodes.new('NodeGroupOutput')
    tree.links.new(source.outputs['Image'], mask.inputs['ID value'])
    mask.inputs['Index'].default_value = index; mask.inputs['Anti-Alias'].default_value = aa
    tree.links.new(mask.outputs['Alpha'], output.inputs[0])
    path = os.path.join(os.path.dirname(os.environ['NANO_REF']), 'case_%d_%d.exr' % (index, int(aa))); sc.render.filepath = path; bpy.ops.render.render(write_still=True)
    loaded = bpy.data.images.load(path, check_existing=False); loaded.alpha_mode = 'CHANNEL_PACKED'; pixels = list(loaded.pixels[:])
    assert len(pixels) == 1024
    red = pixels[0::4]; assert len(red) == 256 and all(math.isfinite(v) for v in red)
    cases.append({'index': index, 'aa': aa, 'width': 16, 'height': 16, 'rows': [red[y * 16:(y + 1) * 16] for y in range(16)]}); bpy.data.images.remove(loaded)
with open(os.environ['NANO_REF'], 'w') as f:
    json.dump({'cases': cases}, f)
'''
def run(cmd, env=None):
    p = subprocess.run(cmd, cwd=ROOT, env=env, text=True, capture_output=True)
    if p.returncode:
        sys.stderr.write(p.stdout + p.stderr); raise SystemExit(p.returncode)
    return p.stdout
def check(doc):
    assert len(doc['cases']) == 4
    assert [(c['index'], c['aa']) for c in doc['cases']] == [(0, False), (1, False), (2, False), (1, True)]
    for c in doc['cases']:
        assert (c['width'], c['height']) == (16, 16)
        assert len(c['rows']) == 16 and all(len(r) == 16 for r in c['rows'])
        values = [v for r in c['rows'] for v in r]
        assert len(values) == 256 and all(math.isfinite(v) for v in values)
def main():
    ap = argparse.ArgumentParser(); ap.add_argument('--reference-only', action='store_true'); ap.add_argument('--rust-exe')
    args = ap.parse_args()
    with tempfile.TemporaryDirectory() as td:
        probe = Path(td) / 'probe.py'; ref = Path(td) / 'reference.json'; probe.write_text(PROBE)
        env = os.environ.copy(); env['NANO_REF'] = str(ref)
        run([BLENDER, '--background', '--factory-startup', '--python-exit-code', '1', '--threads', '2', '--python', str(probe)], env)
        reference = json.loads(ref.read_text())
        if args.reference_only:
            print(json.dumps(reference)); return
        if args.rust_exe:
            output = run([args.rust_exe])
        else:
            env = os.environ.copy()
            if (ROOT / 'target/cargo-home/registry').exists(): env['CARGO_HOME'] = 'target/cargo-home'
            output = run(['cargo', 'run', '--offline', '-p', 'aether_compositor', '--example', 'nano_context_idmask', '--target-dir', 'target/sub_comp'], env)
        actual = json.loads(output)
    check(actual); check(reference)
    errors = []; max_error = 0.0; worst = {'case': 0, 'index': 0, 'aa': False, 'x': 0, 'y': 0}
    for ci, (a, b) in enumerate(zip(actual['cases'], reference['cases'])):
        assert (a['index'], a['aa']) == (b['index'], b['aa']); tolerance = 3e-6 if a['aa'] else 1e-6
        for y in range(16):
            for x in range(16):
                av = a['rows'][y][x]; bv = b['rows'][y][x]; error = abs(av - bv)
                if error > max_error:
                    max_error = error; worst = {'case': ci, 'index': a['index'], 'aa': a['aa'], 'x': x, 'y': y}
                if error > tolerance:
                    errors.append({'case': ci, 'index': a['index'], 'aa': a['aa'], 'x': x, 'y': y, 'rust': av, 'reference': bv, 'abs_error': error})
    result = {'max_abs_error': max_error, 'errors': errors, 'worst': worst, 'worst_case': worst['case'], 'worst_index': worst['index']}
    print(json.dumps(result)); sys.exit(1 if errors else 0)
if __name__ == '__main__':
    main()
