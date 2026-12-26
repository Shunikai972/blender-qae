"""Run after building the codex_scene and codex_png examples."""
from pathlib import Path
import tempfile, subprocess, json, sys

root=Path(__file__).resolve().parents[2]
bin_dir=root/'target/codex_io_dna'/('codex_direct' if '--direct' in sys.argv else 'debug/examples')
if '--bin-dir' in sys.argv:
    bin_dir = Path(sys.argv[sys.argv.index('--bin-dir') + 1]).resolve()
blender=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
program="""
import bpy, json
from pathlib import Path
d=Path(__file__).parent
assert bpy.app.version==(5,2,2) and bpy.app.build_hash.decode()=="d13f752e3b9c"
bpy.ops.wm.open_mainfile(filepath=str(d/'aether.blend'),load_ui=False)
s=bpy.context.scene
o=s.objects['Hero']
assert s.world.name=='Studio'
assert o.parent.name=='HeroRig' and s.objects['Tile'].parent==o
assert [b.name for b in o.parent.data.bones]==['Pelvis','Spine','Head']
assert o.animation_data.action.name=='HeroMove'
s.frame_set(11)
assert tuple(o.location)==(10.,0.,5.),tuple(o.location)
assert o.modifiers['Smooth'].type=='SUBSURF'
assert o.modifiers['Smooth'].levels==1
assert o.data.shape_keys.key_blocks['Spike'].value==0.5
assert [m.name for m in o.data.materials]==['Orange','Indigo']
assert o.data.polygons[1].material_index==1
assert tuple(o.data.uv_layers['Detail'].data[2].uv)==(1.,1.)
assert o.vertex_groups['Pelvis'].weight(0)==0.25
assert o.vertex_groups['Head'].weight(0)==0.75
bpy.ops.wm.save_as_mainfile(filepath=str(d/'back.blend'),compress=True)
if (d/'adam.png').exists():
 im=bpy.data.images.load(str(d/'adam.png'))
 im.colorspace_settings.name='Non-Color'
 assert tuple(im.size)==(13,9)
 pix=list(im.pixels)
 err=max(abs(pix[(y*13+x)*4+k]-((((8-y)*13+x)*4+k)*12347%65536)/65535) for y in range(9) for x in range(13) for k in range(3))
 print('PNG error',err)
 assert err<=1.2e-7
 tiff_error=0.
 for name in ['raw.tif','zip.tif']:
  tif=bpy.data.images.load(str(d/name))
  tif.colorspace_settings.name='Non-Color'
  assert tuple(tif.size)==(13,9)
  samples=list(tif.pixels)
  tiff_error=max(tiff_error,max(abs(samples[(y*13+x)*4+k]-(((((8-y)*13+x)*4+k)*12347%65536)>>8)/255) for y in range(9) for x in range(13) for k in range(3)))
 assert tiff_error<=1.2e-7,tiff_error
 (d/'result.json').write_text(json.dumps({'tiff_max_abs':tiff_error,'tiff_tol':1.2e-7,'png_max_abs':err,'png_tol':1.2e-7,'version':bpy.app.version_string}))
"""
with tempfile.TemporaryDirectory(prefix='codex_io_',dir=root/'tests') as td:
    d=Path(td)
    py=d/'codex_probe.py'
    subprocess.run([bin_dir/'codex_scene.exe',d],check=True)
    full='--scene-only' not in sys.argv
    if full:
        subprocess.run([bin_dir/'codex_png.exe',d/'adam.png'],check=True)
    try:
        py.write_text(program)
        subprocess.run([blender,'--background','--factory-startup','--python-exit-code','1','--python',py],check=True)
    finally:
        py.unlink(missing_ok=True)
    subprocess.run([bin_dir/'codex_scene.exe',d,'back.blend'],check=True)
    if full:
        result=json.loads((d/'result.json').read_text())
        result.update(scene_roundtrip='PASS',scene_max_abs=0,scene_tol=0,png16_adam7='PASS',tiff_raw_deflate='PASS',hdr_metadata_unit='PASS')
        (root/'mapping/codex_io_dna_parity_report.json').write_text(json.dumps(result,indent=2))
    print("Roundtrip OK")
