"""Real bpy rigid-body and cloth evaluation versus explicit native numerical methods."""
import subprocess,os,sys,json,tempfile,math
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
BLENDER=os.getenv("AETHER_BLENDER",r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
TARGET=ROOT/"target/codex_w2_volumes"
SRC=r'''
import bpy,sys,json
from pathlib import Path
assert bpy.app.build_hash==b'd13f752e3b9c'
d=Path(sys.argv[-1]);bpy.ops.object.select_all(action='SELECT');bpy.ops.object.delete(use_global=False)
s=bpy.context.scene;s.render.fps=24;s.frame_start=1;s.frame_end=40
s.gravity=(0,0,-9.81)
bpy.ops.mesh.primitive_cube_add(size=2,location=(0,0,-0.1))
floor=bpy.context.object;floor.scale=(5,5,0.1);bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
bpy.ops.rigidbody.object_add();floor.rigid_body.type='PASSIVE';floor.rigid_body.collision_shape='BOX';floor.rigid_body.restitution=1.;floor.rigid_body.friction=0.
floor.rigid_body.use_margin=True;floor.rigid_body.collision_margin=0.0
bpy.ops.mesh.primitive_uv_sphere_add(radius=0.5,location=(0,0,3.))
ball=bpy.context.object;bpy.ops.rigidbody.object_add();ball.rigid_body.collision_shape='SPHERE';ball.rigid_body.restitution=0.8;ball.rigid_body.friction=0.0;ball.rigid_body.linear_damping=0.0;ball.rigid_body.angular_damping=0.0;ball.rigid_body.use_deactivation=False
ball.rigid_body.use_margin=True;ball.rigid_body.collision_margin=0.0
s.rigidbody_world.substeps_per_frame=8;s.rigidbody_world.solver_iterations=50
rigid=[]
for f in range(1,41):
    s.frame_set(f);bpy.context.view_layer.update();b=ball.evaluated_get(bpy.context.evaluated_depsgraph_get());rigid.append(list(b.matrix_world.translation))
# Independent scene to avoid stale rigid cache.
bpy.ops.wm.read_factory_settings(use_empty=True)
s=bpy.context.scene;s.render.fps=24;s.frame_start=1;s.frame_end=20;s.gravity=(0,0,-9.81)
verts=[(x/3,y/3,1.5) for y in range(4) for x in range(4)]
faces=[]
for y in range(3):
    for x in range(3):
        i=y*4+x;faces.extend([(i,i+1,i+5),(i,i+5,i+4)])
m=bpy.data.meshes.new('Patch');m.from_pydata(verts,[],faces);m.update()
o=bpy.data.objects.new('Patch',m);s.collection.objects.link(o);bpy.context.view_layer.objects.active=o;o.select_set(True)
g=o.vertex_groups.new(name='pins');g.add([0,4,8,12],1.,'REPLACE')
c=o.modifiers.new('Cloth','CLOTH');c.settings.vertex_group_mass='pins';c.settings.quality=8;c.settings.mass=1.0;c.settings.tension_stiffness=15.;c.settings.compression_stiffness=15.;c.settings.shear_stiffness=15.;c.settings.bending_stiffness=0.5;c.collision_settings.use_collision=False;c.collision_settings.use_self_collision=False
c.point_cache.frame_start=1;c.point_cache.frame_end=20
cloth=[]
for f in range(1,21):
    s.frame_set(f);bpy.context.view_layer.update();ev=o.evaluated_get(bpy.context.evaluated_depsgraph_get());cloth.append([list(v.co) for v in ev.data.vertices])
(d/'blender.json').write_text(json.dumps({'rigid':rigid,'cloth':cloth}))
'''
def main():
    if "--no-build" not in sys.argv:
        subprocess.run(["cargo","build","--offline","--jobs","2","-p","aether_physics","--target-dir",str(TARGET),"--example","codex_w2_physics"],cwd=ROOT,check=True)
    b=subprocess.check_output([str(TARGET/"debug/examples/codex_w2_physics.exe")],text=True,timeout=60)
    native=json.loads(b)
    with tempfile.TemporaryDirectory(prefix="codex_w2_physics_",dir=ROOT/"tests") as tmp:
        d=Path(tmp);p=d/"probe.py";p.write_text(SRC)
        subprocess.run([BLENDER,"--background","--factory-startup","--python-exit-code","1","--python",str(p),"--",str(d)],check=True,timeout=120)
        ref=json.loads((d/"blender.json").read_text())
    cases=[]
    def case(name,ok,details,kind="NUMERICAL_MATCH"):
        cases.append(dict(id=name,status=kind if ok else "FAILED",details=details))
    z=lambda r:[p[2] for p in r["rigid"]]
    zr,zn=z(ref),z(native)
    pre=max(abs(x-y) for x,y in zip(zr[:12],zn[:12]))
    case("rigid_freefall",pre<=0.035,dict(frames=[1,12],max_abs_m=pre,tolerance_m=0.035))
    def bounce(q):
        at=min(range(len(q)),key=lambda i:q[i]);return dict(min_z=q[at],minimum_frame=at+1,post_bounce_height=max(q[at:]),penetration=max(0.,0.5-q[at]))
    br,bn=bounce(zr),bounce(zn)
    case("rigid_bounce_quality",br["penetration"]<=0.10 and bn["penetration"]<=1e-8 and br["post_bounce_height"]>1.0 and bn["post_bounce_height"]>1.0 and abs(br["minimum_frame"]-bn["minimum_frame"])<=2,dict(blender=br,native=bn,trajectory_max_abs_m=max(abs(x-y) for x,y in zip(zr,zn))),"QUALITY_COMPARISON")
    def cloth(q):
        pins=[0,4,8,12]
        pin_drift=max(math.dist(frame[p],q[0][p]) for frame in q for p in pins)
        center=lambda f:sum(f[p][2] for p in range(16) if p not in pins)/12
        return dict(pin_drift_m=pin_drift,initial_free_z=center(q[0]),final_free_z=center(q[-1]),minimum_z=min(v[2] for f in q for v in f))
    cr,cn=cloth(ref["cloth"]),cloth(native["cloth"])
    case("cloth_pins_and_gravity",cr["pin_drift_m"]<0.015 and cn["pin_drift_m"]<1e-8 and cr["final_free_z"]<cr["initial_free_z"]-0.1 and cn["final_free_z"]<cn["initial_free_z"]-0.1,dict(blender=cr,native=cn,final_vertex_rms_m=math.sqrt(sum(math.dist(p,q)**2 for p,q in zip(ref["cloth"][-1],native["cloth"][-1]))/16)),"QUALITY_COMPARISON")
    report=dict(reference="Blender 5.2.2 d13f752e3b9c",cases=cases,raw=dict(blender=ref,native=native),failed=sum(c["status"]=="FAILED" for c in cases))
    (ROOT/"mapping/codex_w2_volumes_physics_report.json").write_text(json.dumps(report,indent=2));print(json.dumps(cases,indent=2))
    return int(report["failed"]!=0)
if __name__=="__main__":sys.exit(main())
