"""Blender Ogawa collection instances, time-varying parent and shape keys."""
import hashlib, json, os, subprocess, tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = os.getenv('AETHER_BLENDER', r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
EXE = Path(os.getenv('AETHER_INSTANCE_EXE', ROOT/'target/codex_w2_volumes/debug/examples/codex_w10_instances.exe')).resolve()
SETUP = r"""
import bpy,sys,json
from pathlib import Path
assert bpy.app.build_hash==b'd13f752e3b9c'
d=Path(sys.argv[-1])
bpy.ops.wm.read_factory_settings(use_empty=True)
s=bpy.context.scene
s.cycles.use_adaptive_sampling=False
s.render.fps=24
col=bpy.data.collections.new('Proto')
s.collection.children.link(col)
mesh=bpy.data.meshes.new('Blade')
mesh.from_pydata([(0,0,0),(2,0,0),(0,1,1),(0,0,3)],[],[(0,1,2),(0,2,3)])
mesh.update()
o=bpy.data.objects.new('Seed',mesh)
col.objects.link(o)
o.location=(1,2,3)
o.shape_key_add(name='Basis')
sk=o.shape_key_add(name='Bend')
sk.data[1].co.z=2
for f,x in [(1,0),(2,.5),(3,1)]:
    sk.value=x
    sk.keyframe_insert('value',frame=f)
for name,delta in [('West',-8),('East',8)]:
    inst=bpy.data.objects.new(name,None)
    s.collection.objects.link(inst)
    inst.instance_type='COLLECTION'
    inst.instance_collection=col
    for f in (1,2,3):
        inst.location=(delta,f,0)
        inst.keyframe_insert('location',frame=f)
s.frame_set(1)
assert 'FINISHED' in bpy.ops.wm.alembic_export(filepath=str(d/'sample.abc'),start=1,end=3,use_instancing=True,as_background_job=False)
bpy.ops.wm.read_factory_settings(use_empty=True)
s=bpy.context.scene
s.cycles.use_adaptive_sampling=False
s.render.fps=24
assert 'FINISHED' in bpy.ops.wm.alembic_import(filepath=str(d/'sample.abc'),as_background_job=False)
out=[]
for frame in (1,2,3):
    s.frame_set(frame)
    bpy.context.view_layer.update()
    deps=bpy.context.evaluated_depsgraph_get()
    for obj in s.objects:
        if obj.type!='MESH':continue
        ev=obj.evaluated_get(deps)
        out.append(dict(frame=frame,name=obj.name,parent=obj.parent.name if obj.parent else None,verts=[list(ev.matrix_world@v.co) for v in ev.data.vertices],polys=[list(p.vertices) for p in ev.data.polygons]))

(d/'blender.json').write_text(json.dumps(out))
"""

def main():
    with tempfile.TemporaryDirectory(prefix="codex_abc_instances_",dir=ROOT/"tests") as tmp:
        d=Path(tmp)
        p=d/'fixture.py'
        p.write_text(SETUP)
        subprocess.run([BLENDER,'--background','--factory-startup','--threads','2','--python-exit-code','1','--python',p,'--',d],cwd=d,check=True,timeout=120)
        actual=subprocess.check_output([EXE,d/'sample.abc'],text=True,timeout=30)
        refs=json.loads((d/'blender.json').read_text())
        by_key={(r['parent'],r['frame']):r for r in refs if r['parent'] in ['West','East']}
        assert len(by_key)==6
        cases=[]
        for line in actual.splitlines():
            path,source,frame,raw=line.split(' ',3)
            key=path.split('/')[1],int(frame)
            ref=by_key.pop(key)
            points,counts,ids=map(json.loads,raw.split('|'))
            same=(source=='/Seed/Blade' and points==ref['verts'] and counts==list(map(len,ref['polys'])) and ids==sum(ref['polys'],[]))
            cases.append(dict(path=path,source=source,frame=int(frame),points=points,counts=counts,indices=ids,reference=ref,status='EXACT_MATCH' if same else 'FAILED'))
        assert not by_key
        failed=sum(c['status']=='FAILED' for c in cases)
        report=dict(reference='Blender 5.2.2 d13f752e3b9c Alembic export and reimport',native_sha256=hashlib.sha256(EXE.read_bytes()).hexdigest(),cases=cases,passed=len(cases)-failed,failed=failed)
        (ROOT/'mapping/codex_w10_instances_report.json').write_text(json.dumps(report,indent=2))
        print(report['passed'], 'passed,', failed, 'failed')
        return int(bool(failed))

if __name__=='__main__':
    raise SystemExit(main())
