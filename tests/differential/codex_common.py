"""Isolated reference process and native examples, always under the Aether tree."""
import os, json, math, subprocess, tempfile
from pathlib import Path
ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
HASH = "d13f752e3b9c"
def blender(directory, body):
    script = directory / "codex_probe.py"
    result = directory / "reference.json"
    if result.exists():
        result.unlink()
    script.write_text(f"""import bpy, json, pathlib
assert bpy.app.version == (5,2,2) and bpy.app.build_hash.decode() == '{HASH}'
D=pathlib.Path(__file__).parent
bpy.context.scene.cycles.use_adaptive_sampling=False
out={{}}
{body}
(D/'reference.json').write_text(json.dumps(out,allow_nan=False))
""", encoding="utf8")
    subprocess.run([BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", script],env=dict(os.environ,TEMP=str(directory),TMP=str(directory)),cwd=ROOT,check=True)
    return json.loads(result.read_text())

def native(crate, example, *args):
    return json.loads(subprocess.check_output(["cargo","run","--quiet","--target-dir","target/codex_verify","-p","aether_"+crate,"--example","codex_"+example,"--",*args],cwd=ROOT,text=True,encoding="utf8"))

def compare(a,b):
    if isinstance(a,dict) and isinstance(b,dict) and a.keys()==b.keys():
        return max((compare(a[k],b[k]) for k in a),default=0)
    if isinstance(a,list) and isinstance(b,list) and len(a)==len(b):
        return max((compare(x,y) for x,y in zip(a,b)),default=0)
    if type(a) in (float,int) and type(b) in (float,int):
        return abs(a-b)
    return 0 if a==b else math.inf

def check(a,b,tol=1e-6):
    err=compare(a,b)
    row={"pass":err<=tol,"max_abs_error":err if math.isfinite(err) else None,"tolerance":tol}
    if not row["pass"]:
        row.update(rust=a,blender=b)
    return row

def finish(name, rows):
    if not rows:
        raise ValueError("No differential measurements")
    n=sum(int(r["pass"]) for r in rows.values())
    data={"blender":"5.2.2 LTS","hash":HASH,"passed":n,"failed":len(rows)-n,"cases":rows}
    (ROOT/"mapping"/f"codex_{name}_parity_report.json").write_text(json.dumps(data,indent=2,allow_nan=False)+"\n", encoding="utf8")
    print(name, n,"passed",len(rows)-n,"failed",[k for k,r in rows.items() if not r["pass"]])
    raise SystemExit(int(n!=len(rows)))
