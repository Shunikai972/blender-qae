import hashlib
import json
import math
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
from live_blender import ROOT

BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
ENV = os.environ.copy()
ENV.update(
    CARGO_HOME=str(ROOT / "target/cargo-home"),
    TMP=str(ROOT / "tests"),
    TEMP=str(ROOT / "tests"),
    PYTHONDONTWRITEBYTECODE="1",
    PYTHONUTF8="1",
)
TOL = 1e-4
HASH = "d13f752e3b9c"
REPORT = ROOT / "mapping/mistral_scene110_parity_report.json"

PROBE = r'''
import bpy, json

raw_hash = getattr(bpy.app, 'build_hash', b'')
build_hash = raw_hash.decode('ascii') if isinstance(raw_hash, bytes) else str(raw_hash)
assert build_hash == 'd13f752e3b9c', 'unexpected Blender build hash: ' + repr(build_hash)
bpy.ops.wm.open_mainfile(filepath=__ORIG__, load_ui=False)
src = bpy.data.objects['DriverSrc']
drv = bpy.data.objects['Driven']
geo = bpy.data.objects['GeoObj']
frames = []
for f in (1, 25):
    bpy.context.scene.frame_set(f)
    deps = bpy.context.evaluated_depsgraph_get()
    se = src.evaluated_get(deps)
    de = drv.evaluated_get(deps)
    frames.append({
        'frame': f,
        'src_x': se.location.x,
        'src_location_x': src.location.x,
        'driven_z': de.location.z,
        'driven_location_z': drv.location.z,
        'driven_matrix_z': de.matrix_world.translation.z,
    })
deps = bpy.context.evaluated_depsgraph_get()
d0 = drv.animation_data.drivers[0]
mod = geo.modifiers['GeoNodes']
ng = mod.node_group
gev = geo.evaluated_get(deps)
mesh = gev.to_mesh()
try:
    zs = [v.co.z for v in mesh.vertices]
    nv = len(mesh.vertices)
finally:
    gev.to_mesh_clear()
sockets = [{
    'name': i.name,
    'identifier': i.identifier,
    'in_out': i.in_out,
    'description': getattr(i, 'description', ''),
    'default_attribute_name': getattr(i, 'default_attribute_name', None),
    'socket_type': getattr(i, 'socket_type', ''),
} for i in ng.interface.items_tree if getattr(i, 'item_type', '') == 'SOCKET']
data = {
    'version': list(bpy.app.version),
    'version_string': bpy.app.version_string,
    'hash': build_hash,
    'frames': frames,
    'driver_type': d0.driver.type,
    'driver_valid': d0.driver.is_valid,
    'variables': [{
        'type': v.type,
        'targets': [{
            'id': t.id.name if t.id else None,
            'data_path': t.data_path,
            'transform_type': getattr(t, 'transform_type', None),
        } for t in v.targets],
    } for v in d0.driver.variables],
    'modifier_type': mod.type,
    'node_group_type': ng.bl_idname,
    'nodes': [n.bl_idname for n in ng.nodes],
    'links': [{
        'from_node': l.from_node.bl_idname,
        'from_socket': l.from_socket.name,
        'to_node': l.to_node.bl_idname,
        'to_socket': l.to_socket.name,
    } for l in ng.links],
    'geo_z_min': min(zs),
    'geo_z_max': max(zs),
    'geo_vertices': nv,
    'mesh_cleared': True,
    'interface': sockets,
}
if __SAVE__:
    bpy.context.preferences.filepaths.save_version = 0
    data['save_result'] = list(bpy.ops.wm.save_as_mainfile(
        filepath=__RESAVED__, compress=__COMPRESS__
    ))
print('OUT:' + json.dumps(data, separators=(',', ':'), allow_nan=False))
'''


def compact(value):
    return json.dumps(value, separators=(',', ':'), allow_nan=False)


def sig(path, compressed):
    with path.open('rb') as f:
        b = f.read(7)
    return b == b'BLENDER' if not compressed else b.startswith(bytes.fromhex('28b52ffd'))


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def duplicate_count(text):
    low = text.lower()
    exact = 'same identifier (old address) used several times for a same id'
    return low.count(exact) + low.count('duplicate address')


def run(cmd, phase, report, timeout=None):
    try:
        p = subprocess.run(
            [str(x) for x in cmd],
            cwd=str(ROOT),
            env=ENV,
            text=True,
            encoding='utf-8',
            errors='replace',
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            timeout=timeout,
        )
    except subprocess.TimeoutExpired as exc:
        stdout = exc.stdout or ''
        stderr = exc.stderr or ''
        if isinstance(stdout, bytes):
            stdout = stdout.decode('utf-8', 'replace')
        if isinstance(stderr, bytes):
            stderr = stderr.decode('utf-8', 'replace')
        report['phases'].append({
            'phase': phase,
            'exit_code': None,
            'stdout': stdout,
            'stderr': stderr,
            'duplicates': duplicate_count(stdout + stderr),
            'timeout': True,
        })
        raise RuntimeError(phase + ' timed out') from exc
    r = {
        'phase': phase,
        'exit_code': p.returncode,
        'stdout': p.stdout,
        'stderr': p.stderr,
        'duplicates': duplicate_count(p.stdout + p.stderr),
    }
    report['phases'].append(r)
    if p.returncode or r['duplicates']:
        raise RuntimeError(phase + ' failed')
    return p


def output(p):
    lines = [x for x in p.stdout.splitlines() if x.startswith('OUT:')]
    if len(lines) != 1:
        raise RuntimeError('missing Blender OUT')
    return json.loads(lines[0][4:])


def is_num(value):
    try:
        return (
            isinstance(value, (int, float))
            and not isinstance(value, bool)
            and math.isfinite(value)
        )
    except (TypeError, ValueError, OverflowError):
        return False


def errors(d):
    e = []
    if d.get('version') != [5, 2, 2] or d.get('hash') != HASH:
        e.append('blender version/hash')

    frames = d.get('frames')
    frame_ok = (
        isinstance(frames, list)
        and len(frames) == 2
        and all(isinstance(x, dict) for x in frames)
    )
    if frame_ok:
        frame_ok = [x.get('frame') for x in frames] == [1, 25]
    if frame_ok:
        for i, expected in enumerate((2.25, 4.0)):
            frame = frames[i]
            values = [frame.get(k) for k in (
                'src_x', 'src_location_x', 'driven_z',
                'driven_location_z', 'driven_matrix_z',
            )]
            if not all(is_num(v) for v in values):
                frame_ok = False
            elif (
                abs(frame['src_x'] - expected) > TOL
                or abs(frame['driven_z'] - expected) > TOL
            ):
                frame_ok = False
    if not frame_ok:
        e.append('driver evaluation')

    if d.get('driver_type') != 'SUM' or d.get('driver_valid') is not True:
        e.append('driver')

    variables = d.get('variables')
    source_ok = False
    if isinstance(variables, list) and len(variables) == 1 and isinstance(variables[0], dict):
        variable = variables[0]
        targets = variable.get('targets')
        if (
            variable.get('type') == 'TRANSFORMS'
            and isinstance(targets, list)
            and len(targets) == 1
            and isinstance(targets[0], dict)
        ):
            target = targets[0]
            source_ok = (
                target.get('id') == 'DriverSrc'
                and target.get('transform_type') == 'LOC_X'
            )
    if not source_ok:
        e.append('driver source')

    if d.get('modifier_type') != 'NODES' or d.get('node_group_type') != 'GeometryNodeTree':
        e.append('modifier')

    nodes = d.get('nodes')
    links = d.get('links')
    geometry_ok = (
        isinstance(nodes, list)
        and sorted(nodes) == sorted(['NodeGroupInput', 'GeometryNodeTransform', 'NodeGroupOutput'])
        and isinstance(links, list)
        and len(links) == 2
        and all(isinstance(l, dict) for l in links)
        and {
            (l['from_node'], l['to_node']) for l in links
        } == {
            ('NodeGroupInput', 'GeometryNodeTransform'),
            ('GeometryNodeTransform', 'NodeGroupOutput'),
        }
    )
    if not geometry_ok:
        e.append('geometry nodes')

    if (
        not is_num(d.get('geo_z_min'))
        or not is_num(d.get('geo_z_max'))
        or abs(d['geo_z_min'] - 1.0) > TOL
        or abs(d['geo_z_max'] - 2.0) > TOL
        or d.get('geo_vertices') != 8
        or d.get('mesh_cleared') is not True
    ):
        e.append('mesh')

    interface = d.get('interface')
    expected = [
        ('Geometry', 'Socket_0', 'INPUT'),
        ('Geometry', 'Socket_1', 'OUTPUT'),
    ]
    interface_ok = isinstance(interface, list) and len(interface) == 2
    if interface_ok:
        interface_ok = all(isinstance(s, dict) for s in interface)
    if interface_ok:
        interface_ok = [
            (s.get('name'), s.get('identifier'), s.get('in_out')) for s in interface
        ] == expected
    if interface_ok:
        interface_ok = all(
            not s.get('description')
            and 'default_attribute_name' in s
            and s['default_attribute_name'] in (None, '')
            for s in interface
        )
    if not interface_ok:
        e.append('interface')
    return e


def remove_temp(tmp):
    tests_root = (ROOT / 'tests').resolve()
    if tmp.resolve().parent != tests_root or tmp.is_symlink() or tmp.is_junction() or not tmp.name.startswith('m110_'):
        raise RuntimeError('refusing to remove unexpected temporary path')
    shutil.rmtree(tmp)


def main():
    tmp = Path(tempfile.mkdtemp(prefix='m110_', dir=str(ROOT / 'tests')))
    ENV['TMP'] = ENV['TEMP'] = str(tmp)
    report = {
        'wave': 110,
        'passed': False,
        'threshold': TOL,
        'expected_blender_hash': HASH,
        'temp': str(tmp),
        'temp_kept': False,
        'temp_removed': False,
        'report_backup': None,
        'phases': [],
        'phase_failures': [],
        'variants': [],
    }
    try:
        run([
            'cargo', 'build', '--locked', '--offline', '-j1',
            '--target-dir', 'target/mistral_supervisor/build',
            '-p', 'aether_dna', '--example', 'scene110',
        ], 'cargo_build', report)
        exe = ROOT / 'target/mistral_supervisor/build/debug/examples' / (
            'scene110.exe' if os.name == 'nt' else 'scene110'
        )
        run([exe, tmp], 'rust_original', report)
        for fname, compressed in (
            ('ext110_raw.blend', False),
            ('ext110_zstd.blend', True),
        ):
            original = tmp / fname
            resaved = tmp / ('resaved_' + fname)
            variant = {
                'name': fname,
                'original': str(original),
                'resaved': str(resaved),
                'original_sha256': sha(original),
                'original_signature_ok': False,
                'resaved_signature_ok': False,
                'resaved_sha256': None,
                'checks': [],
                'passed': False,
            }
            report['variants'].append(variant)
            if not sig(original, compressed):
                raise RuntimeError('bad original signature ' + fname)
            variant['original_signature_ok'] = True

            # Each probe is a fresh Blender process. The second process finishes
            # before the Rust resaved-file check below.
            for save in (True, False):
                probe = tmp / ('probe_%s_%s.py' % (fname, save))
                probe.write_text(
                    PROBE.replace(
                        '__ORIG__', json.dumps(str(original if save else resaved))
                    ).replace(
                        '__RESAVED__', json.dumps(str(resaved))
                    ).replace(
                        '__SAVE__', str(save)
                    ).replace(
                        '__COMPRESS__', str(compressed)
                    ),
                    encoding='utf-8',
                )
                phase = ('blender_original_' if save else 'blender_resaved_') + fname
                p = run([
                    BLENDER, '--background', '--factory-startup', '--threads', '1',
                    '--python-exit-code', '1', '--disable-autoexec', '--python', probe,
                ], phase, report, timeout=180)
                data = output(p)
                e = errors(data)
                if save and data.get('save_result') != ['FINISHED']:
                    e.append('save')
                if save and resaved.exists():
                    variant['resaved_sha256'] = sha(resaved)
                variant['checks'].append({
                    'phase': phase,
                    'passed': not e,
                    'errors': e,
                    'data': data,
                })
                if e:
                    raise RuntimeError(phase + ': ' + ', '.join(e))
                if save:
                    if not sig(resaved, compressed):
                        raise RuntimeError('bad resaved signature ' + fname)
                    variant['resaved_signature_ok'] = True

            rust_tmp = tmp / ('rust_' + fname)
            rust_tmp.mkdir()
            run([exe, rust_tmp, resaved], 'rust_resaved_' + fname, report)
            variant['passed'] = True
        report['passed'] = True
    except Exception as exc:
        report['phase_failures'].append({'error': repr(exc)})
    finally:
        if not report['passed']:
            report['temp_kept'] = True

        report_written = False
        try:
            REPORT.parent.mkdir(parents=True, exist_ok=True)
            if REPORT.exists():
                fd, backup_name = tempfile.mkstemp(
                    prefix=REPORT.stem + '.backup_',
                    suffix=REPORT.suffix,
                    dir=str(REPORT.parent),
                )
                os.close(fd)
                backup = Path(backup_name)
                try:
                    shutil.copy2(REPORT, backup)
                except Exception:
                    if backup.exists():
                        backup.unlink()
                    raise
                report['report_backup'] = str(backup)
            REPORT.write_text(compact(report), encoding='utf-8')
            report_written = True
        except Exception as exc:
            report['passed'] = False
            report['temp_kept'] = True
            report['phase_failures'].append({'error': 'report: ' + repr(exc)})

        if report['passed'] and report_written:
            try:
                remove_temp(tmp)
                report['temp_removed'] = True
            except Exception as exc:
                report['passed'] = False
                report['temp_kept'] = True
                report['phase_failures'].append({'error': 'temp cleanup: ' + repr(exc)})
            try:
                REPORT.write_text(compact(report), encoding='utf-8')
            except Exception as exc:
                report['passed'] = False
                report['phase_failures'].append({'error': 'report update: ' + repr(exc)})

        print(compact(report))
    return 0 if report['passed'] else 1


if __name__ == '__main__':
    sys.exit(main())
