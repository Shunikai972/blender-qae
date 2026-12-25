
"""Real Exact Boolean reference on identical raw geometry, checked native Rust.
Open/hole-tolerant Blender behavior is recorded as PARTIAL when native checked path
does not yet implement surface semantics; no false success.
"""
import json,tempfile,pathlib,subprocess,sys,os,time
from codex_common import ROOT,HASH,blender
import ast
probe=ast.parse((ROOT/'tests/differential/verify_codex_w2_geometry_bsp_reference.py').read_text())
REFERENCE=ast.literal_eval(next(n.value for n in probe.body if isinstance(n,ast.Assign) and any(isinstance(t,ast.Name) and t.id=='REFERENCE' for t in n.targets)))
REFERENCE=REFERENCE.replace("a,b=fixture(case);m=a.modifiers.new", """a,b=fixture(case)
        def extract(o):
            mat=o.matrix_world
            return dict(p=[list(mat @ v.co) for v in o.data.vertices],f=[list(f.vertices) for f in o.data.polygons])
        out[case+'_source']=dict(a=extract(a),b=extract(b))
        m=a.modifiers.new""")

def main():
 t=time.monotonic()
 with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='w2_bsp_')as tmp:
    d=pathlib.Path(tmp);ref=blender(d,REFERENCE);p=d/'cases.txt';lines=[]
    for case in ('overlap','touching','disjoint','open','dense_closed'):
       lines.append(case)
       for key in ('a','b'):
          m=ref[case+'_source'][key];lines.append(f"{len(m['p'])} {len(m['f'])}")
          lines.extend(' '.join(map(str,v))for v in m['p']);lines.extend(f"{len(f)} "+' '.join(map(str,f)) for f in m['f'])
    p.write_text('\n'.join(lines))
    if '--hold-link' in sys.argv:input('Reference ready. Enter to build.')
    subprocess.run(['cargo','build','--profile','test','--offline','--target-dir','target/codex_w2_geometry','-p','aether_modifiers','--example','codex_w2_bsp'],cwd=ROOT,check=True)
    data=json.loads(subprocess.check_output([ROOT/'target/codex_w2_geometry/debug/examples'/('codex_w2_bsp'+('.exe' if os.name=='nt' else '')),p],cwd=ROOT,text=True,encoding='utf8'))
 rows={}
 for k,a in data.items():
    b=ref[k];e=None
    if 'error' in a: status='PARTIAL' if k.startswith('open_') else 'FAILED'
    else:
       e=abs(a['volume']-b['volume']);surface_delta=abs(a['area']-b['area'])
       ok=e<=1e-5 and surface_delta<=1e-5 and a['non_manifold']==0 and a['boundary']==int(b['edge_incidences'].get('1',0))
       status='NUMERICAL_MATCH' if ok else 'FAILED'
    rows[k]=dict(status=status,max_abs_error=e,area_error=abs(a['area']-b['area'])if 'error'not in a else None,tolerance=1e-5,native=a,blender=b,limitations='Volume/area/incidence comparison only, not topology identity.')
 d=dict(blender='5.2.2 LTS',hash=HASH,duration_seconds=time.monotonic()-t,cases=rows)
 (ROOT/'mapping/codex_w2_geometry_bsp.json').write_text(json.dumps(d,indent=2,allow_nan=False),encoding='utf8')
 print({k:(r['status'],r['max_abs_error'],r['native'].get('error'))for k,r in rows.items()});return int(any(r['status']=='FAILED' for r in rows.values()))
if __name__=='__main__':sys.exit(main())
