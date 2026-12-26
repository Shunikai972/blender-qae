"""Diagnostic paired native torus replay; reevaluate the candidate using Blender tessellation."""
import hashlib, json, subprocess, tempfile, sys
from pathlib import Path
from codex_common import ROOT, HASH, blender
from verify_codex_w2_geometry_quad import REFERENCE, METRICS

def main():
    directory = ROOT/'target/codex_w2_geometry/debug/examples'
    exes = dict(base=directory/'codex_quad_advanced.exe',trial=directory/'codex_w2_quad_orientation.exe',
                corrected=directory/'codex_w2_quad_volume.exe')
    with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='a1_volume_') as tmp:
        d=Path(tmp)
        rows=blender(d,'CASES={"torus":240}\n'+REFERENCE)
        case=rows['torus']
        source=case['source']
        p=d/'cases.json'
        p.write_text(json.dumps({'torus':source}))
        meshes={key:json.loads(subprocess.check_output([exe,p],cwd=ROOT))['torus']
                for key,exe in exes.items() if key!='corrected'}
        result=json.loads(subprocess.check_output([exes['corrected']],cwd=ROOT,
                         input=json.dumps(dict(meshes,source=source)).encode()))
        meshes['corrected']=result
        (d/'results.json').write_text(json.dumps({key:dict(case,rust=value) for key,value in meshes.items()}))
        measured=blender(d,METRICS)
    a=measured['base']['rust']
    c=measured['corrected']['rust']
    s=measured['base']['source']
    checks={k:c[k]<=a[k] for k in ['aspect_mean','aspect_p95','aspect_max','hausdorff_to_source','hausdorff_from_source']}
    checks.update({k:abs(c[k]-s[k])<=abs(a[k]-s[k]) for k in ['volume','area']})
    checks.update(native_gate=result['scale'] is not None,opposing=c['estimated_reversed_faces']<a['estimated_reversed_faces'],
                  target=c['faces']==c['quads']==source['target'],closed=c['nonmanifold_over_two']==c['boundary_edges']==0,
                  topology=c['euler']==s['euler'] and c['components']==s['components'])
    report=dict(blender='5.2.2 LTS',hash=HASH,status='QUALITY_COMPARISON' if all(checks.values()) else 'PARTIAL',
                parameters=case['parameters'],checks=checks,scale=result['scale'],native_signed_volumes=result['signed_volumes'],
                sha256={k:hashlib.sha256(v.read_bytes()).hexdigest() for k,v in exes.items()},measurements=measured,
                limits='Standalone diagnostic on closed connected quad surface. Distances sampled. No production activation.')
    (ROOT/'mapping/codex_w2_geometry_quad_volume.json').write_text(json.dumps(report,indent=2,allow_nan=False)+'\n')
    print(checks, result['scale'],result['signed_volumes'],c)
    return int(not all(checks.values()))

if __name__=='__main__':
    sys.exit(main())
