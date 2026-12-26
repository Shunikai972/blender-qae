"""Direct six-frame vertex and volume comparison. Fixed tolerances; records failures."""
import json, tempfile, subprocess, math
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
BLENDER=Path(r'C:\Program Files\Blender Foundation\Blender 5.2\blender.exe')
OUT=ROOT/'mapping/codex_cloth_angular_parity_report.json'
SCRIPT=r"""
import json,bpy,bmesh
def vtx(mesh):return [list(v.co) for v in mesh.vertices]
rest=None;cases=[]
for p in [0.,3.,-3.]:
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.mesh.primitive_cube_add(size=2.0)
    sc=bpy.context.scene
    ob=bpy.context.active_object
    sc.gravity=(0.,0.,-9.81 if p==0 else 0.)
    sc.frame_start=1;sc.frame_end=6
    m=ob.modifiers.new('cloth','CLOTH');s=m.settings;s.use_pressure=True;s.uniform_pressure_force=p
    s.pressure_factor=1.;s.mass=1.;s.tension_stiffness=15.;s.compression_stiffness=15.;s.shear_stiffness=15.;s.bending_stiffness=.5;s.air_damping=1.;s.quality=5
    m.point_cache.frame_start=1;m.point_cache.frame_end=6
    if rest is None:
        mesh=ob.data;mesh.calc_loop_triangles()
        rest=dict(verts=vtx(mesh),faces=[list(x.vertices) for x in mesh.polygons],edges=[list(x.vertices) for x in mesh.edges],tris=[list(x.vertices) for x in mesh.loop_triangles],
                  bend=s.bending_stiffness,tension=s.tension_stiffness,compression=s.compression_stiffness,shear=s.shear_stiffness,bend_d=s.bending_damping,
                  tension_d=s.tension_damping,compression_d=s.compression_damping,shear_d=s.shear_damping,mass=s.mass,quality=s.quality,air=s.air_damping,time_scale=s.time_scale,bending_model=s.bending_model,
                  density=s.fluid_density,collision=m.collision_settings.use_collision,self_collision=m.collision_settings.use_self_collision)
    run=[]
    for f in range(1,7):
        sc.frame_set(f);ev=ob.evaluated_get(bpy.context.evaluated_depsgraph_get());mesh=ev.to_mesh()
        try:
            bm=bmesh.new();bm.from_mesh(mesh)
            try:
                # Match original reported BM volume, and additionally compare vertices directly.
                run.append(dict(verts=vtx(mesh),volume=bm.calc_volume(signed=True)))
            finally:bm.free()
        finally:ev.to_mesh_clear()
    cases.append(run)
print('CODEX_CLOTH '+json.dumps(dict(rest=rest,cases=cases,build=bpy.app.build_hash.decode(),version=bpy.app.version_string)))
"""
def main():
    tmp=None
    try:
        with tempfile.NamedTemporaryFile('w',dir=ROOT/'tests',prefix='codex_cloth_raw_',suffix='.py',encoding='utf-8',delete=False) as ff:
            tmp=Path(ff.name);ff.write(SCRIPT)
        line=subprocess.check_output([str(BLENDER),'--background','--factory-startup','--python-exit-code','1','--python',str(tmp)],cwd=ROOT,text=True,errors='replace')
    finally:
        if tmp:tmp.unlink(missing_ok=True)
    b=json.loads(next(x[len('CODEX_CLOTH '):] for x in line.splitlines() if x.startswith('CODEX_CLOTH ')))
    assert b['build']=='d13f752e3b9c' and b['version']=='5.2.2 LTS'
    r=b['rest'];assert r['bending_model']=='ANGULAR' and not r['self_collision']
    cp=subprocess.run(['cargo','run','--locked','--offline','-j','1','--target-dir','target/codex_geom_phys','-p','aether_physics','--example','codex_cloth_angular'],cwd=ROOT,check=True,input=json.dumps(r),capture_output=True,text=True,errors='replace')
    runs=[json.loads(line) for line in cp.stdout.splitlines() if line.strip()]
    assert len(runs)==6
    native_volumes=[s['native_volume'] for s in runs[:3]]
    runs=[s['frames'] for s in runs]
    ablation={str(p):max(math.dist(v,w) for a,frame in zip(rows,ref,strict=True) for v,w in zip(a,frame['verts'],strict=True)) for p,rows,ref in zip([0.,3.,-3.],runs[3:],b['cases'],strict=True)}
    cases=[]
    for pressure,aa,bb in zip([0.,3.,-3.],runs[:3],b['cases'],strict=True):
        errors=[max(math.dist(v,w) for v,w in zip(a,ref['verts'],strict=True)) for a,ref in zip(aa,bb,strict=True)]
        # Evaluate BM volumes on the Rust coordinates as well, not a possibly
        # different triangulation of a deformed, non-planar quad.
        cases.append(dict(pressure=pressure,max_vertex_error_m=max(errors),frame_vertex_error_m=errors,rust_vertices=aa,blender_vertices=[f['verts'] for f in bb],reference_bmesh_volume=[f['volume'] for f in bb]))
    volume_script="import bpy,bmesh,json\nfrom mathutils import Vector\nR="+repr(r['faces'])+"\nrows="+repr([c['rust_vertices'] for c in cases])+"""
out=[]
for run in rows:
 vals=[]
 for verts in run:
  bm=bmesh.new()
  try:
   vs=[bm.verts.new(Vector(v)) for v in verts]
   for face in R:bm.faces.new([vs[i] for i in face])
   vals.append(bm.calc_volume(signed=True))
  finally:bm.free()
 out.append(vals)
print('MEASURE_CLOTH '+json.dumps(out))
"""
    tmp=None
    try:
        with tempfile.NamedTemporaryFile('w',dir=ROOT/'tests',prefix='codex_cloth_measure_',suffix='.py',encoding='utf-8',delete=False) as ff:
            tmp=Path(ff.name);ff.write(volume_script)
        log=subprocess.check_output([str(BLENDER),'--background','--factory-startup','--python-exit-code','1','--python',str(tmp)],cwd=ROOT,text=True,errors='replace')
    finally:
        if tmp:tmp.unlink(missing_ok=True)
    bmvol=json.loads(next(x[len('MEASURE_CLOTH '):] for x in log.splitlines() if x.startswith('MEASURE_CLOTH ')))
    for c,vol,native in zip(cases,bmvol,native_volumes,strict=True):
        c['rust_bmesh_volume']=vol;c['frame_volume_error_m3']=[abs(a-b) for a,b in zip(vol,c['reference_bmesh_volume'],strict=True)]
        c['native_signed_panel_volume']=native
        c['frame_native_volume_error_m3']=[None if x is None else abs(x-y) for x,y in zip(native,c['reference_bmesh_volume'],strict=True)]
        c['max_volume_error_m3']=None if any(x is None for x in native) else max(c['frame_native_volume_error_m3'])
        c['max_bmesh_evaluation_error_m3']=max(c['frame_volume_error_m3'])
        c['status']='PASS' if c['max_volume_error_m3'] is not None and c['max_volume_error_m3']<=1e-5 and c['max_bmesh_evaluation_error_m3']<=1e-5 and c['max_vertex_error_m']<=1e-5 else 'FAIL'
    report=dict(build=b['build'],version=b['version'],source_geometry_and_settings=r,cases=cases,tighter_cg_ablation_max_vertex_error_m=ablation,cargo_warnings=[s for s in cp.stderr.splitlines() if s.lstrip().startswith('warning:')],volume_tolerance_m3=1e-5,vertex_tolerance_m=1e-5,passed=sum(c['status']=='PASS' for c in cases),failed=sum(c['status']=='FAIL' for c in cases))
    OUT.write_text(json.dumps(report,indent=2),encoding='utf-8')
    print([(c['pressure'],c['status'],c['max_vertex_error_m'],c['max_volume_error_m3']) for c in cases])
    return int(report['failed']!=0 or bool(report['cargo_warnings']))
if __name__=='__main__':raise SystemExit(main())

