"""Linked-body collision disabling with overlapping native/Blender rigid point joints."""
import os,sys,subprocess,tempfile,json,math
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2];BLENDER=os.getenv("AETHER_BLENDER",r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe");TARGET=ROOT/"target/codex_w2_volumes"
SRC=r'''
import bpy,sys,json
from pathlib import Path
from mathutils import Vector
assert bpy.app.build_hash==b'd13f752e3b9c';d=Path(sys.argv[-1]);bpy.ops.wm.read_factory_settings(use_empty=True)
s=bpy.context.scene;s.render.fps=24;s.frame_start=1;s.frame_end=30;s.gravity=(0,0,-9.81)
bpy.ops.mesh.primitive_uv_sphere_add(radius=.2,location=(0,0,2.));a=bpy.context.object;bpy.ops.rigidbody.object_add();a.rigid_body.type='PASSIVE';a.rigid_body.collision_shape='SPHERE';a.rigid_body.use_margin=True;a.rigid_body.collision_margin=0.
bpy.ops.mesh.primitive_cube_add(size=2,location=(0,0,1.6));b=bpy.context.object;b.scale=(.1,.1,.3);bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
bpy.ops.rigidbody.object_add();b.rigid_body.collision_shape='BOX';b.rigid_body.use_margin=True;b.rigid_body.collision_margin=0.;b.rigid_body.mass=1.;b.rigid_body.use_deactivation=False
bpy.ops.object.empty_add(location=(0,0,1.9));joint=bpy.context.object;bpy.ops.rigidbody.constraint_add();c=joint.rigid_body_constraint;c.type='POINT';c.object1=a;c.object2=b;c.disable_collisions=True
assert c.disable_collisions
s.rigidbody_world.substeps_per_frame=8;s.rigidbody_world.solver_iterations=30
out=[]
for f in range(1,31):
    s.frame_set(f);bpy.context.view_layer.update();ev=b.evaluated_get(bpy.context.evaluated_depsgraph_get());p=ev.matrix_world.translation;error=(ev.matrix_world@Vector((0.,0.,0.3))-Vector((0.,0.,1.9))).length
    out.append([f,*p,error])
(d/'blender.json').write_text(json.dumps(out))
'''
def main():
    if "--no-build" not in sys.argv:subprocess.run(["cargo","build","--offline","--jobs","2","-p","aether_physics","--target-dir",str(TARGET),"--example","codex_w5_linked_joint"],cwd=ROOT,check=True)
    nat=[list(map(float,x.split())) for x in subprocess.check_output([str(TARGET/"debug/examples/codex_w5_linked_joint.exe")],text=True,timeout=60).splitlines()]
    with tempfile.TemporaryDirectory(prefix="codex_w5_joint_",dir=ROOT/"tests") as tmp:
        d=Path(tmp);p=d/"source.py";p.write_text(SRC)
        subprocess.run([BLENDER,"--background","--factory-startup","--threads","2","--python-exit-code","1","--python",str(p),"--",tmp],check=True,cwd=ROOT,timeout=120)
        ref=json.loads((d/"blender.json").read_text())
    max_com=max(math.dist(a[1:4],b[1:4]) for a,b in zip(nat,ref));ne=max(a[4] for a in nat);be=max(a[4] for a in ref)
    ok=max_com<0.03 and ne<0.02 and be<0.02 and all(a[5]==0 for a in nat)
    report=dict(reference="Blender 5.2.2 d13f752e3b9c",cases=[dict(id="linked_collision_disabled",status="QUALITY_COMPARISON" if ok else "FAILED",max_com_m=max_com,native_anchor_error_m=ne,blender_anchor_error_m=be,native_contacts=sum(p[5] for p in nat),native=nat,blender=ref)],passed=int(ok),failed=int(not ok))
    (ROOT/"mapping/codex_w5_volumes_joint_report.json").write_text(json.dumps(report,indent=2));print({k:v for k,v in report["cases"][0].items() if k not in ["native","blender"]});return int(not ok)
if __name__=="__main__":sys.exit(main())
