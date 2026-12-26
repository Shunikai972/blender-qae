"""Differential: full-scene SDNA ID names in Rust -> Blender -> Rust."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
program = """
from pathlib import Path
import bpy
root = Path(__file__).parent
assert bpy.app.version == (5,2,2) and bpy.app.build_hash.decode() == 'd13f752e3b9c'
bpy.ops.wm.open_mainfile(filepath=str(root / 'origin.blend'),load_ui=False)
def name(s): return chr(0x754c)*84+s
a,b = [bpy.data.objects[name(c)] for c in ('A01','B02')]
assert len(a.name.encode()) == len(b.name.encode()) == 255 and a.name != b.name
assert tuple(a.data.vertices[0].co) == (-0.5,)*3 and tuple(b.data.vertices[0].co) == (-1.0,)*3
assert b.parent == a and a.data.name == a.name and b.data.name == b.name
assert set(o.name for o in bpy.data.collections[name('C03')].objects) == {a.name,b.name}
assert bpy.context.scene.world.name == name('W04') and a.data.materials[0].name == name('M05')
assert a.animation_data.action.name == name('X06')
bpy.context.scene.frame_set(1)
assert a.location.x == 3.0
bpy.ops.wm.save_as_mainfile(filepath=str(root / 'saved.blend'),compress=True)
"""
def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--exe", type=Path, default=ROOT/"target/codex_io_dna/debug/examples/codex_full_ids.exe")
    args = parser.parse_args()
    exe = args.exe.resolve()
    with tempfile.TemporaryDirectory(prefix="codex_full_ids_",dir=ROOT/"tests") as tmp:
        d=Path(tmp); probe=d/"codex_probe.py"
        try:
            subprocess.run([exe,"make",d/"origin.blend"],check=True)
            probe.write_text(program,encoding="utf-8")
            subprocess.run([BLENDER,"--background","--factory-startup","--python-exit-code","1","--python",probe],check=True)
            subprocess.run([exe,"check",d/"saved.blend"],check=True)
        finally:
            probe.unlink(missing_ok=True)
    result = {"status":"PASS","blender":"5.2.2 LTS","build_hash":"d13f752e3b9c","utf8_name_bytes":255,
              "id_types_verified":["OB","ME","GR","WO","MA","AC"],"exact_id_count_each_read":8,
              "rejected_inputs_per_kind":["empty","embedded NUL","256 bytes"],"rejected_kinds":["object","collection"],
              "comparisons":"byte-exact names; distinct mesh positions, exact parent, material, collection membership, action binding and frame-1 x=3"}
    (ROOT/"mapping/codex_full_ids_parity_report.json").write_text(json.dumps(result,indent=2)+"\n",encoding="utf-8")
    print("PASS: AETHER -> Blender -> AETHER; 8 exact IDs, 6 ID types.")
if __name__ == "__main__": main()
