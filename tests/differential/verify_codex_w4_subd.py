"""Real Blender SubD creases, native SubD tags and independent Alembic SDK inspection."""
import os,sys,subprocess,tempfile,json,re
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
BLENDER=os.getenv("AETHER_BLENDER",r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
SDK=ROOT/"upstream/blender/lib/windows_x64"
TARGET=ROOT/"target/codex_w2_volumes"
HEADER=r'''
import bpy,sys,json
from pathlib import Path
assert bpy.app.build_hash==b'd13f752e3b9c'
d=Path(sys.argv[-1]);bpy.ops.wm.read_factory_settings(use_empty=True)
'''
SOURCE=r'''
m=bpy.data.meshes.new("TagPatch");m.from_pydata([(0,0,0),(1,0,0),(1,1,0),(0,1,0)],[],[(0,1,2),(0,2,3)]);m.update()
o=bpy.data.objects.new("TagPatch",m);bpy.context.collection.objects.link(o);o.select_set(True);bpy.context.view_layer.objects.active=o
a=m.attributes.new('crease_edge','FLOAT','EDGE')
for e in m.edges:
    a.data[e.index].value={(0,1):0.5,(0,2):0.25}.get(tuple(sorted(e.vertices)),0.)
a=m.attributes.new('crease_vert','FLOAT','POINT');a.data[3].value=0.75
o.modifiers.new('Cage','SUBSURF')
bpy.ops.wm.alembic_export(filepath=str(d/'reference.abc'),start=1,end=1,as_background_job=False,subdiv_schema=True,apply_subdiv=False)
'''
REOPEN=r'''
bpy.ops.wm.alembic_import(filepath=str(d/'native.abc'),as_background_job=False)
o=next(o for o in bpy.context.scene.objects if o.type=='MESH');m=o.data
a=m.attributes.get('crease_edge');b=m.attributes.get('crease_vert');assert a is not None and b is not None
edges={str(tuple(sorted(e.vertices))):a.data[e.index].value for e in m.edges if a.data[e.index].value>0.0}
verts={str(i):v.value for i,v in enumerate(b.data) if v.value>0.0}
(d/'blender.json').write_text(json.dumps(dict(edges=edges,verts=verts)))
'''
def run(d,s,n):
    p=d/(n+'.py');p.write_text(HEADER+s)
    subprocess.run([BLENDER,"--background","--factory-startup","--threads","2","--python-exit-code","1","--python",str(p),"--",str(d)],cwd=ROOT,check=True,timeout=120)
def main():
    if "--no-build" not in sys.argv:subprocess.run(["cargo","build","--offline","--jobs","2","-p","aether_io","--target-dir",str(TARGET),"--example","codex_w4_subd"],cwd=ROOT,check=True)
    env={**os.environ,"PATH":str(SDK/"imath/bin")+os.pathsep+os.environ.get("PATH","")}
    def sdk(path,prop):
        out=subprocess.check_output([str(SDK/"alembic/bin/abcls.exe"),"-av",str(path)+'/'+prop+'/0'],cwd=ROOT,env=env,text=True,timeout=30)
        out=re.sub(r'\x1b\[[0-9;]*m','',out);return [float(x) for x in re.split(r'[\s,]+',out.strip()) if x]
    with tempfile.TemporaryDirectory(prefix="codex_w4_subd_",dir=ROOT/"tests") as tmp:
        d=Path(tmp);run(d,SOURCE,"source")
        subprocess.run([str(TARGET/"debug/examples/codex_w4_subd.exe"),str(d)],check=True,timeout=30)
        run(d,REOPEN,"reopen")
        nat=json.loads((d/"native.json").read_text());again=json.loads((d/"blender.json").read_text());cases=[]
        for direction in ['reference','native']:
            for key,prop in [('crease_indices','creaseIndices'),('crease_lengths','creaseLengths'),('crease_sharpnesses','creaseSharpnesses'),('corner_indices','cornerIndices'),('corner_sharpnesses','cornerSharpnesses'),('holes','holes')]:
                a=nat[direction][key]
                if not a:continue
                b=sdk(d/(direction+'.abc'),nat[direction+'_path'].strip('/')+'/.geom/.'+prop)
                e=max((abs(x-y) for x,y in zip(a,b)),default=0.)
                cases.append(dict(id=direction+'_'+key,status='EXACT_MATCH' if len(a)==len(b) and e==0 else 'FAILED',native=a,sdk=b,max_error=e))
        for key,spec in [('edges',{'(0, 1)':0.5,'(0, 2)':0.25}),('verts',{'3':0.75})]:
            a=again[key];e=max((abs(a.get(k,1e9)-v) for k,v in spec.items()))
            cases.append(dict(id='Blender_'+key,status='NUMERICAL_MATCH' if a.keys()==spec.keys() and e<=1e-6 else 'FAILED',measured=a,expected=spec,max_error=e))
        report=dict(reference="Blender 5.2.2 d13f752e3b9c + bundled Alembic SDK",cases=cases,passed=sum(c["status"]!="FAILED" for c in cases),failed=sum(c["status"]=="FAILED" for c in cases))
        (ROOT/"mapping/codex_w4_volumes_subd_report.json").write_text(json.dumps(report,indent=2));print(json.dumps(report,indent=2));return int(report["failed"]!=0)
if __name__=="__main__":sys.exit(main())
