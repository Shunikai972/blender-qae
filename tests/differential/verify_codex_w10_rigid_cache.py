"""Isolated Blender rigid-body cache reference. Never runs the crash probe by default."""
import hashlib, json, os, struct, subprocess, sys, tempfile
from pathlib import Path
from verify_codex_w9_bphys import ROOT, BLENDER
SETUP = r"""
import bpy,sys,json
from pathlib import Path
assert bpy.app.build_hash==b'd13f752e3b9c'
d=Path.cwd()
s=bpy.context.scene
s.cycles.use_adaptive_sampling=False
s.frame_start=1
s.frame_end=6
s.render.fps=24
o=bpy.data.objects["Cube"]
o.location.z=3
bpy.context.view_layer.objects.active=o
assert 'FINISHED' in bpy.ops.rigidbody.object_add()
pc=s.rigidbody_world.point_cache
pc.frame_start=1
pc.frame_end=6
print('initial',repr(pc.name),pc.index,flush=True)
if sys.argv[-1]=='named':
    pc.name='ProofRigid'
    pc.index=0
bpy.ops.wm.save_as_mainfile(filepath=str(d/'rigid.blend'))
print('before toggle',repr(pc.name),pc.index,flush=True)
pc.use_disk_cache=True
print('after toggle',pc.use_disk_cache,flush=True)
with bpy.context.temp_override(point_cache=pc):
    assert 'FINISHED' in bpy.ops.ptcache.bake(bake=True)
assert pc.is_baked and pc.use_disk_cache
bpy.ops.wm.save_as_mainfile(filepath=str(d/'rigid.blend'))
"""
def run(d,code,mode):
    p=d/'probe.py'
    p.write_text(code)
    proc=subprocess.run([BLENDER,'--background','--factory-startup','--threads','2','--python-exit-code','1','--python',str(p),'--',mode],cwd=d,env={**os.environ,'TEMP':str(d),'TMP':str(d)},capture_output=True,timeout=60)
    print(proc.returncode, (proc.stdout+proc.stderr).decode(errors='replace')[-1000:])
    for f in d.glob('*.crash.txt'):
        print(f.read_text(errors='replace')[:1300])
    return proc.returncode
def main():
    with tempfile.TemporaryDirectory(prefix='codex_rigid_',dir=ROOT/'tests') as tmp:
        d=Path(tmp)
        rc=run(d,SETUP,'default' if '--probe-default' in sys.argv else 'named')
        if rc:return 1
        exe=Path(os.environ.get("AETHER_RIGID_EXE",ROOT/'target/codex_w2_volumes/debug/examples/codex_w10_rigid_cache.exe')).resolve()
        subprocess.run([exe,d],timeout=30,check=True)
        cases=[]
        for f in sorted((d/'native').glob('*.bphys')):
            src=(d/'blendcache_rigid'/f.name).read_bytes()
            assert struct.unpack_from('<3I',src,8)==(65542,1,10)
            raw=f.read_bytes()
            assert raw[:20]==b'BPHYSICS'+struct.pack('<3I',6,1,10) and len(raw)==48
            cases.append({'id':f.name,'source_sha256':hashlib.sha256(src).hexdigest(),'raw_sha256':hashlib.sha256(raw).hexdigest(),'native':struct.unpack_from('<7f',raw,20)})
        assert len(cases)==6
        if run(d,REPLAY,'replay'):return 1
        measures=json.loads((d/'measures.json').read_text())
        for i,c in enumerate(cases):
            c['original']=measures[0][i]
            c['reopened']=measures[1][i]
            c['status']='EXACT_MATCH' if c['original']==c['reopened'] else 'FAILED'
        delta=measures[2][2][2]-measures[0][2][2]
        cases.append(dict(id='negative_z',delta=delta,status='NUMERICAL_MATCH' if abs(delta-.125)<1e-6 else 'FAILED'))
        failed=sum(c['status']=='FAILED' for c in cases)
        report=dict(reference='Blender 5.2.2 d13f752e3b9c Rigid cache world transforms',native_sha256=hashlib.sha256(exe.read_bytes()).hexdigest(),cases=cases,passed=len(cases)-failed,failed=failed)
        (ROOT/'mapping/codex_w10_rigid_cache_report.json').write_text(json.dumps(report,indent=2))
        print(report)
        return int(bool(failed))
REPLAY=r"""
import bpy,json,shutil
from pathlib import Path
assert bpy.app.build_hash==b'd13f752e3b9c'
d=Path.cwd()
out=[]
for mode in ('original','native','negative'):
    if mode=='native':
        for f in (d/'native').glob('*.bphys'):
            shutil.copyfile(f,d/'blendcache_rigid'/f.name)
    if mode=='negative':
        shutil.copyfile(d/'negative.bphys',d/'blendcache_rigid/ProofRigid_000003_00.bphys')
    bpy.ops.wm.open_mainfile(filepath=str(d/'rigid.blend'))
    s=bpy.context.scene
    pc=s.rigidbody_world.point_cache
    assert pc.is_baked and pc.use_disk_cache
    frames=[]
    for f in range(1,7):
        s.frame_set(f)
        bpy.context.view_layer.update()
        m=bpy.data.objects['Cube'].evaluated_get(bpy.context.evaluated_depsgraph_get()).matrix_world
        frames.append(list(m.translation)+list(m.to_quaternion()))
    out.append(frames)
(d/'measures.json').write_text(json.dumps(out))
"""
if __name__=='__main__':sys.exit(main())
