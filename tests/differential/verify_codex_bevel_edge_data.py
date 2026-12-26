"""Strict differential: topology and edge flags are compared after positional bijection."""
import json, tempfile, subprocess, math
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
BLENDER=Path(r'C:\Program Files\Blender Foundation\Blender 5.2\blender.exe')
OUT=ROOT/'mapping/codex_bevel_edge_data_parity_report.json'
POS_TOLERANCE=1e-5
SCRIPT=r"""
import bpy,bmesh,json
for selected in ['all','single','corner','loop']:
 for seg in [1,2,3]:
  for mark_seam,mark_sharp in [(False,False),(True,False),(False,True),(True,True)]:
   bpy.ops.wm.read_factory_settings(use_empty=True)
   bpy.ops.mesh.primitive_cube_add(size=2)
   mesh=bpy.context.object.data
   bm=bmesh.new();bm.from_mesh(mesh)
   es=list(bm.edges)
   def pair(e,p,q):return set(tuple(v.co) for v in e.verts)=={p,q}
   chosen=[e for e in es if selected=='all' or selected=='single' and pair(e,(-1,-1,-1),(-1,-1,1)) or selected=='corner' and any(tuple(v.co)==(-1,-1,-1) for v in e.verts) or selected=='loop' and all(v.co.z==-1 for v in e.verts)]
   for e in es:
    e.seam=pair(e,(-1,-1,-1),(-1,-1,1)) or pair(e,(-1,-1,-1),(-1,1,-1)) or pair(e,(1,1,-1),(1,1,1))
    e.smooth=not(pair(e,(-1,-1,-1),(1,-1,-1)) or pair(e,(-1,-1,-1),(-1,1,-1)))
   for f in bm.faces:f.smooth=True
   bmesh.ops.bevel(bm,geom=chosen,offset=.2,offset_type='OFFSET',profile=.5,segments=seg,clamp_overlap=True,affect='EDGES',mark_seam=mark_seam,mark_sharp=mark_sharp)
   bm.verts.index_update();bm.faces.index_update()
   out=dict(build=bpy.app.build_hash.decode(),version=bpy.app.version_string,selected=selected,seg=seg,mark_seam=mark_seam,mark_sharp=mark_sharp,
       verts=[list(v.co) for v in bm.verts],faces=[[v.index for v in f.verts] for f in bm.faces],
       seam=[[v.index for v in e.verts] for e in bm.edges if e.seam],sharp=[[v.index for v in e.verts] for e in bm.edges if not e.smooth])
   print('CASE '+json.dumps(out));bm.free()
"""
def main():
    tmp=None
    try:
        with tempfile.NamedTemporaryFile('w',dir=ROOT/'tests',prefix='codex_bevel_',suffix='.py',encoding='utf-8',delete=False) as ff:tmp=Path(ff.name);ff.write(SCRIPT)
        line=subprocess.check_output([str(BLENDER),'--background','--factory-startup','--python-exit-code','1','--python',str(tmp)],cwd=ROOT,text=True,errors='replace')
    finally:
        if tmp:tmp.unlink(missing_ok=True)
    ref=[json.loads(s[5:]) for s in line.splitlines() if s.startswith('CASE ')]
    assert len(ref)==48 and all(x['build']=='d13f752e3b9c' and x['version']=='5.2.2 LTS' for x in ref)
    cp=subprocess.run(['cargo','run','--locked','--offline','-j','1','--target-dir','target/codex_geom_phys','-p','aether_bmesh','--example','codex_bevel_edge_data'],cwd=ROOT,capture_output=True,text=True,errors='replace')
    if cp.returncode:print(cp.stderr);return cp.returncode
    rust=[json.loads(s) for s in cp.stdout.splitlines() if s.strip()]
    cases=[]
    def sorted_sets(rows,remap):return {tuple(sorted(remap[x] for x in face)) for face in rows}
    for r,b in zip(rust,ref,strict=True):
        keys=['selected','seg','mark_seam','mark_sharp'];assert all(r[k]==b[k] for k in keys)
        row={k:b[k] for k in keys};row.update(rust_counts=[len(r['verts']),len(r['faces'])],blender_counts=[len(b['verts']),len(b['faces'])])
        remap={i:min(range(len(b['verts'])),key=lambda j:math.dist(v,b['verts'][j])) for i,v in enumerate(r['verts'])}
        err=max(max(math.dist(r['verts'][i],b['verts'][j]) for i,j in remap.items()),
                max(min(math.dist(v,w) for w in r['verts']) for v in b['verts']))
        bijection=len(set(remap.values()))==len(b['verts'])==len(r['verts']) and err<=POS_TOLERANCE
        row.update(max_vertex_error=err,bijective_geometry=bijection)
        ident={i:i for i in range(len(b['verts']))}
        row['face_connectivity_exact']=bijection and sorted_sets(r['faces'],remap)==sorted_sets(b['faces'],ident)
        for key in ['seam','sharp']:
            a=sorted_sets(r[key],remap);expected=sorted_sets(b[key],ident)
            row[key]=dict(rust=len(r[key]),blender=len(b[key]),exact=bijection and a==expected,
                          missing=list(sorted(expected-a)) if bijection else None,extra=list(sorted(a-expected)) if bijection else None)
        row['status']='PASS' if row['face_connectivity_exact'] and row['seam']['exact'] and row['sharp']['exact'] else 'FAIL'
        cases.append(row)
    report=dict(build=ref[0]['build'],version=ref[0]['version'],tolerance_m=POS_TOLERANCE,cases=cases,
        passed=sum(c['status']=='PASS' for c in cases),failed=sum(c['status']=='FAIL' for c in cases),
        cargo_warnings=[s for s in cp.stderr.splitlines() if s.lstrip().startswith('warning:')],scope='Geometry bijection, unordered face topology, Boolean seam/sharp edge layers. No UV coordinates/harden normals.')
    with OUT.open('w',encoding='utf-8') as f:json.dump(report,f,indent=2)
    print([(c['selected'],c['seg'],c['mark_seam'],c['mark_sharp'],c['status'],c['rust_counts'],c['blender_counts'],c['seam']['exact'],c['sharp']['exact']) for c in cases])
    return int(report['failed']!=0 or bool(report['cargo_warnings']))
if __name__=='__main__':raise SystemExit(main())
