"""Re-run the eight W1 Boolean metrics with the W2 checked BSP public route."""
import hashlib,json,math,subprocess,sys,tempfile
from pathlib import Path
import verify_codex_geometry_nodes as h
def main():
    cases=[c for c in h.fixtures()if c['node']=='GeometryNodeMeshBoolean']
    assert len(cases)==8
    exe=h.ROOT/'target/codex_w2_nodes/debug/examples/codex_geometry.exe'
    tracked=list((h.ROOT/'crates/aether_nodes/src').rglob('*.rs'))+list((h.ROOT/'crates/aether_modifiers/src').rglob('*.rs'))+[h.ROOT/'crates/aether_nodes/examples/codex_geometry.rs']
    if not exe.exists()or any(p.stat().st_mtime_ns>exe.stat().st_mtime_ns for p in tracked):raise SystemExit('rebuild W2 codex_geometry example before regression')
    with tempfile.TemporaryDirectory(dir=h.ROOT/'tests',prefix='codex_w2_boolean_')as d:
        d=Path(d);(d/'cases.json').write_text(json.dumps(cases),encoding='utf8')
        b=h.blender(d,h.BODY);a=json.loads(subprocess.check_output([exe],input=json.dumps(cases),encoding='utf8',text=True,cwd=h.ROOT))
    rows={}
    for c in cases:
        k=c['name'];x=a[k];y=b[k]
        ma=h.solid_metrics(x)if 'faces'in x else x;mb=h.solid_metrics(y);e=h.maximum(ma,mb)
        rows[k]=dict(bl_idname=c['node'],parameters=c,rust=ma,blender=mb,max_abs_error=e if math.isfinite(e)else None,tolerance=1e-6,
            status='QUALITY_COMPARISON'if e<=1e-6 else'FAILED',passed=e<=1e-6,limits='Checked native BSP vs exact/float/manifold Blender, volume, area, bounds, Euler, components and nonmanifold edges; solver implementation differs.')
        if e>1e-6:rows[k]['diagnostic_meshes']={'rust':x,'blender':y}
    report=dict(blender='5.2.2 LTS',hash=h.HASH,native_sha256=hashlib.sha256(exe.read_bytes()).hexdigest(),passed=sum(c['passed']for c in rows.values()),failed=sum(not c['passed']for c in rows.values()),cases=rows)
    (h.ROOT/'mapping/codex_w2_boolean_regression_report.json').write_text(json.dumps(report,indent=2,allow_nan=False)+'\n',encoding='utf8')
    print(report['passed'],report['failed'],[(k,c['max_abs_error'])for k,c in rows.items()if not c['passed']]);sys.exit(bool(report['failed']))
if __name__=='__main__':main()
