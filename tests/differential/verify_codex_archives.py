"""Rerun the existing archive corpus with isolated build and temporary VDB paths."""
import ast, tempfile, subprocess, shutil, json
from pathlib import Path
from codex_common import ROOT, HASH, BLENDER, check, finish

def probe(directory, body):
    script = directory / "codex_archive.py"
    result = directory / "reference.json"
    try:
        script.write_text(f"""import bpy, json, pathlib
assert bpy.app.version == (5,2,2) and bpy.app.build_hash.decode() == '{HASH}'
D=pathlib.Path(__file__).parent
out={{}}
{body}
(D/'reference.json').write_text(json.dumps(out,allow_nan=False))
""", encoding="utf8")
        subprocess.run([BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", script],cwd=ROOT,check=True)
        return json.loads(result.read_text())
    finally:
        script.unlink(missing_ok=True)
        result.unlink(missing_ok=True)

source=Path(__file__).with_name("verify_codex_io.py")
cases={n.targets[0].id:ast.literal_eval(n.value) for n in ast.parse(source.read_text()).body if isinstance(n,ast.Assign)}
with tempfile.TemporaryDirectory(prefix="codex_archives_",dir=ROOT/"tests") as tmp:
    d=Path(tmp)
    shutil.copyfile(ROOT/"tests/ref_smoke_522.vdb",d/"smoke.vdb")
    ref=probe(d,cases["VDB"].replace("D.parent/'ref_smoke_522.vdb'","D/'smoke.vdb'"))
    ref["density"]=[[[x],active] for x,active in ref["density"]]
    rust=json.loads(subprocess.check_output([ROOT/"target/codex_io_dna/debug/examples/codex_io.exe",d],cwd=ROOT))
    ref.update(probe(d,cases["IMPORT"]))
    assert rust.keys()==ref.keys()
    finish("archives",{k:check(rust[k],v) for k,v in ref.items()})
