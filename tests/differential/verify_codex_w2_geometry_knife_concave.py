"""Blender BMesh multi-chord plane bisect on a planar concave U polygon."""
from codex_common import ROOT,HASH,blender
import subprocess,tempfile,pathlib,os,sys,json
REF=r"""
import bmesh
bpy.ops.wm.read_factory_settings(use_empty=True)
m=bpy.data.meshes.new("U");m.from_pydata([(0,0,0),(4,0,0),(4,4,0),(3,4,0),(3,1,0),(1,1,0),(1,4,0),(0,4,0)],[],[list(range(8))]);m.update()
bm=bmesh.new();bm.from_mesh(m)
bmesh.ops.bisect_plane(bm,geom=list(bm.verts)+list(bm.edges)+list(bm.faces),dist=1e-8,plane_co=(0,2,0),plane_no=(0,1,0))
bm.verts.index_update();out['result']=dict(p=[list(v.co)for v in bm.verts],f=[[v.index for v in f.verts]for f in bm.faces],area=sum(f.calc_area()for f in bm.faces),euler=len(bm.verts)-len(bm.edges)+len(bm.faces))
bm.free()
"""
with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='w2_knife_')as tmp:
 b=blender(pathlib.Path(tmp),REF)['result']
 if '--hold-link'in sys.argv:input('Reference ready. Enter to build.')
 subprocess.run(['cargo','build','--profile','test','--offline','--target-dir','target/codex_w2_geometry','-p','aether_bmesh','--example','codex_w2_knife_concave'],cwd=ROOT,check=True)
 a=json.loads(subprocess.check_output([ROOT/'target/codex_w2_geometry/debug/examples'/('codex_w2_knife_concave'+('.exe' if os.name=='nt' else ''))],cwd=ROOT,text=True,encoding='utf8'))
def signature(m):return sorted(tuple(sorted(tuple(m['p'][i])for i in f))for f in m['f'])
ok=signature(a)==signature(b) and abs(a['area']-b['area'])<=1e-6 and a['euler']==b['euler']
r=dict(blender='5.2.2 LTS',hash=HASH,status='NUMERICAL_MATCH'if ok else 'FAILED',max_abs_error=abs(a['area']-b['area']),tolerance=1e-6,native=a,blender_result=b,limitations='Planar simple concave face and two chords; coplanar runs remain explicit context.')
(ROOT/'mapping/codex_w2_geometry_knife_concave.json').write_text(json.dumps(r,indent=2))
print(r['status'],len(a['f']),len(b['f']),r['max_abs_error']);sys.exit(int(not ok))
