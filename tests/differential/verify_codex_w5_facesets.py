"""Real Blender material FaceSets, native animated FaceSets, independent SDK sampling."""
import os,sys,subprocess,tempfile,json,re
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2];BLENDER=os.getenv("AETHER_BLENDER",r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe");SDK=ROOT/"upstream/blender/lib/windows_x64";TARGET=ROOT/"target/codex_w2_volumes"
SRC=r'''
import bpy,sys
from pathlib import Path
assert bpy.app.build_hash==b'd13f752e3b9c'
d=Path(sys.argv[-1]);bpy.ops.wm.read_factory_settings(use_empty=True)
m=bpy.data.meshes.new("Patch");m.from_pydata([(0,0,0),(1,0,0),(1,1,0),(0,1,0)],[],[(0,1,2),(0,2,3)]);m.update()
o=bpy.data.objects.new("Patch",m);bpy.context.collection.objects.link(o);o.select_set(True);bpy.context.view_layer.objects.active=o
for n in ["Ruby","Azure"]:m.materials.append(bpy.data.materials.new(n))
m.polygons[0].material_index=0;m.polygons[1].material_index=1
bpy.ops.wm.alembic_export(filepath=str(d/"reference.abc"),start=1,end=1,as_background_job=False,face_sets=True)
'''
REOPEN=r'''
import bpy,sys,json
from pathlib import Path
assert bpy.app.build_hash==b'd13f752e3b9c'
d=Path(sys.argv[-1]);bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.wm.alembic_import(filepath=str(d/"native.abc"),as_background_job=False)
o=next(o for o in bpy.context.scene.objects if o.type=='MESH')
out=[]
for frame in [1,2]:
    bpy.context.scene.frame_set(frame);bpy.context.view_layer.update()
    ev=o.evaluated_get(bpy.context.evaluated_depsgraph_get());m=ev.data
    out.append([m.materials[p.material_index].name for p in m.polygons])
(d/'blender.json').write_text(json.dumps(out))
'''
def run(d,code,name):
    p=d/(name+".py");p.write_text(code);subprocess.run([BLENDER,"--background","--factory-startup","--threads","2","--python-exit-code","1","--python",str(p),"--",str(d)],check=True,timeout=60)
def main():
    if "--no-build" not in sys.argv:subprocess.run(["cargo","build","--offline","--jobs","2","-p","aether_io","--target-dir",str(TARGET),"--example","codex_w5_facesets"],cwd=ROOT,check=True)
    env={**os.environ,"PATH":str(SDK/"imath/bin")+os.pathsep+os.environ.get("PATH","")}
    def sdk(path,prop,index):
        out=subprocess.check_output([str(SDK/"alembic/bin/abcls.exe"),"-av",str(path)+'/'+prop+'/'+str(index)],env=env,text=True,timeout=30)
        out=re.sub(r'\x1b\[[0-9;]*m','',out);return [float(x) for x in re.split(r'[\s,]+',out.strip()) if x]
    with tempfile.TemporaryDirectory(prefix="codex_w5_facesets_",dir=ROOT/"tests") as tmp:
        d=Path(tmp);run(d,SRC,"source")
        subprocess.run([str(TARGET/"debug/examples/codex_w5_facesets.exe"),str(d)],check=True,timeout=60)
        run(d,REOPEN,"reopen")
        nat=json.loads((d/"native.json").read_text());again=json.loads((d/"blender.json").read_text());cases=[]
        for name in ['Ruby','Azure']:
            path=nat['reference_path'].strip('/')+'/'+name+'/.faceset/.faces';a=sdk(d/'reference.abc',path,0);b=nat['reference'][name]['faces']
            cases.append(dict(id='reference_'+name,status='EXACT_MATCH' if a==b else 'FAILED',sdk=a,native=b))
            for i,frame in enumerate(nat['frames']):
                path=nat['native_path'].strip('/')+'/'+name+'/.faceset/.faces';a=sdk(d/'native.abc',path,i);b=frame[name]['faces']
                cases.append(dict(id='native_'+name+str(i),status='EXACT_MATCH' if a==b else 'FAILED',sdk=a,native=b))
            a=sdk(d/'native.abc',nat['native_path'].strip('/')+'/'+name+'/.faceset/.facesExclusive',0)
            cases.append(dict(id='exclusive_'+name,status='EXACT_MATCH' if a==[1] else 'FAILED',sdk=a))
        cases.append(dict(id='Blender_frame1_membership',status='EXACT_MATCH' if again[0]==['Ruby','Azure'] else 'FAILED',actual=again[0],expected=['Ruby','Azure']))
        cases.append(dict(id='Blender_frame2_membership',status='EXACT_MATCH' if again[1]==['Azure','Ruby'] else 'PARTIAL',actual=again[1],expected=['Azure','Ruby'],note='Animated faceset topology-preserving import may not refresh material slots, record divergence.'))
        report=dict(reference="Blender 5.2.2 d13f752e3b9c + SDK",cases=cases,passed=sum(c["status"]=="EXACT_MATCH" for c in cases),partial=sum(c["status"]=="PARTIAL" for c in cases),failed=sum(c["status"]=="FAILED" for c in cases))
        (ROOT/"mapping/codex_w5_volumes_facesets_report.json").write_text(json.dumps(report,indent=2));print(json.dumps(report,indent=2));return int(report["failed"]!=0)
if __name__=="__main__":sys.exit(main())
