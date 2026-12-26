"""Blender parent hair keys and evaluated co_hair path differential."""
import json, os, subprocess, tempfile
from pathlib import Path
from verify_codex_w10_instances import BLENDER, ROOT
EXE=Path(os.getenv("AETHER_HAIR_EXE",ROOT/"target/codex_w2_volumes/debug/examples/codex_w10_hair.exe")).resolve()
SRC=r"""
import bpy,sys,json
from pathlib import Path
assert bpy.app.build_hash==b'd13f752e3b9c'
out=[]
for mode in (False,True):
    for count,steps in [(4,3),(5,4)]:
        bpy.ops.wm.read_factory_settings(use_empty=True)
        s=bpy.context.scene
        s.cycles.use_adaptive_sampling=False
        bpy.ops.mesh.primitive_plane_add(size=2,location=(1,2,3))
        o=bpy.context.object
        o.rotation_euler=(.3,-.4,.15)
        bpy.ops.object.particle_system_add()
        p=o.particle_systems[0].settings
        p.type='HAIR'
        p.count=3
        p.hair_length=1.5
        p.hair_step=count
        p.display_step=steps
        p.use_hair_bspline=mode
        s.frame_set(1)
        bpy.context.view_layer.update()
        ev=o.evaluated_get(bpy.context.evaluated_depsgraph_get())
        ep=ev.particle_systems[0]
        assert len(ep.particles)==3
        for i,part in enumerate(ep.particles):
            keys=[list(ev.matrix_world@k.co) for k in part.hair_keys]
            coords=[list(ep.co_hair(ev,particle_no=i,step=k)) for k in range(2**steps+1)]
            out.append(dict(mode=mode,keys=keys,reference=coords))
(Path(sys.argv[-1])/'ref.json').write_text(json.dumps(out))
"""
def main():
    with tempfile.TemporaryDirectory(prefix='codex_hairsteps_',dir=ROOT/'tests') as tmp:
        d=Path(tmp)
        f=d/'fixture.py'
        f.write_text(SRC)
        subprocess.run([BLENDER,'--background','--factory-startup','--threads','2','--python-exit-code','1','--python',f,'--',d],cwd=d,check=True,timeout=120)
        rows=json.loads((d/'ref.json').read_text())
        data=''.join(f"{str(r['mode']).lower()} {len(r['reference'])-1} "+' '.join(map(str,sum(r['keys'],[])))+'\n' for r in rows)
        lines=subprocess.check_output([EXE],input=data,text=True,timeout=30).splitlines()
        assert len(lines)==len(rows)==12
        for row,line in zip(rows,lines):
            got=row['native']=json.loads(line)
            ref=row['reference']
            assert len(got)==len(ref) and all(len(p)==3 for p in got)
            error=row['error']=max(abs(x-y) for a,b in zip(got,ref) for x,y in zip(a,b))
            row['status']='NUMERICAL_MATCH' if error <= 2e-6 else 'FAILED'
        failed=sum(r['status']=='FAILED' for r in rows)
        report=dict(reference='Blender 5.2.2 d13f752e3b9c static parent hair',cases=rows,tolerance=2e-6,passed=len(rows)-failed,failed=failed,max_error=max(r['error'] for r in rows))
        (ROOT/'mapping/codex_w10_hair_report.json').write_text(json.dumps(report,indent=2))
        print({k:v for k,v in report.items() if k!='cases'})
        return int(bool(failed))
if __name__=='__main__':raise SystemExit(main())
