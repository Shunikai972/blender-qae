"""Run a short-lived probe in the locked Blender build."""
import json
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"


def live(source):
    with tempfile.NamedTemporaryFile(dir=ROOT/'tests', suffix='.py', delete=False,
                                     mode='w', encoding='utf8') as f:
        f.write("import bpy, json, math\nassert bpy.app.version == (5,2,2) and bpy.app.build_hash == b'd13f752e3b9c'\n")
        f.write(source)
    try:
        p = subprocess.run([BLENDER, '--background', '--factory-startup', '--python', f.name],
                           cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                           encoding='utf8', errors='replace')
    finally:
        Path(f.name).unlink(missing_ok=True)
    for line in p.stdout.splitlines():
        if line.startswith('RESULT:') and p.returncode == 0:
            return json.loads(line[7:])
    raise RuntimeError(p.stdout)


def report(wave, checks):
    rows = [dict(name=k, passed=bool(ok), observed=data) for k,(ok,data) in checks.items()]
    passed = sum(c['passed'] for c in rows)
    d = dict(wave=wave, blender='5.2.2 LTS d13f752e3b9c', passed=passed,
             failed=len(rows)-passed, checks=rows)
    (ROOT/'mapping'/f'wave{wave}_parity_report.json').write_text(json.dumps(d, indent=2), encoding='utf8')
    print(json.dumps(d))
    raise SystemExit(int(passed != len(rows)))
