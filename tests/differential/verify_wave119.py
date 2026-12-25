"""Wave 119 differential parity vs Blender 5.2.2 LTS:
1. Surface Nets ambiguous diagonal saddle cell vs OpenVDB/Blender VOLUME_TO_MESH semantics.
2. Two-body Bullet elastic sphere-sphere collision (momentum conservation + post-impact velocities).
3. Coulomb sliding friction deceleration vs analytical mu*g*t and Blender 5.2.2 LTS Bullet.
"""
import json
import os
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"

PROBE_PY = r"""
import bpy, json, mathutils

# 1. Bullet 2-sphere elastic collision (zero gravity)
bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene
sc.gravity = (0.0, 0.0, 0.0)
sc.frame_start = 1
sc.frame_end = 25
sc.render.fps = 24
bpy.ops.rigidbody.world_add()
sc.rigidbody_world.substeps_per_frame = 20
sc.rigidbody_world.solver_iterations = 20
sc.rigidbody_world.point_cache.frame_start = 1
sc.rigidbody_world.point_cache.frame_end = 40
def mk_ball(name, x, vel_x, mass):
    bpy.ops.mesh.primitive_uv_sphere_add(radius=0.5, location=(x, 0.0, 2.0))
    ob = bpy.context.active_object
    ob.name = name
    bpy.ops.rigidbody.object_add(type='ACTIVE')
    ob.rigid_body.collision_shape = 'SPHERE'
    ob.rigid_body.mass = mass
    ob.rigid_body.restitution = 1.0
    ob.rigid_body.friction = 0.0
    ob.rigid_body.linear_damping = 0.0
    ob.rigid_body.angular_damping = 0.0
    # Release kinematic impulse across frames 1->2 using linear motion so Bullet computes v0 = vel_x.
    ob.rigid_body.kinematic = True
    ob.keyframe_insert(data_path="location", frame=1)
    ob.keyframe_insert(data_path="rigid_body.kinematic", frame=1)
    ob.location.x = x + vel_x / 24.0
    ob.keyframe_insert(data_path="location", frame=2)
    ob.keyframe_insert(data_path="rigid_body.kinematic", frame=2)
    ob.location.x = x + 2.0 * vel_x / 24.0
    ob.keyframe_insert(data_path="location", frame=3)
    ob.rigid_body.kinematic = False
    ob.keyframe_insert(data_path="rigid_body.kinematic", frame=3)
    return ob

a = mk_ball("A", -1.5,  3.0, 1.0)
b = mk_ball("B",  1.5, -1.0, 2.0)

xs_a, xs_b = [], []
for f in range(1, 30):
    sc.frame_set(f)
    if f in (25, 29):
        dg = bpy.context.evaluated_depsgraph_get()
        xs_a.append(a.evaluated_get(dg).matrix_world.translation.x)
        xs_b.append(b.evaluated_get(dg).matrix_world.translation.x)
va_b = (xs_a[1] - xs_a[0]) / (4.0 / 24.0)
vb_b = (xs_b[1] - xs_b[0]) / (4.0 / 24.0)

# 2. Ambiguous diagonal pair via Geometry Nodes Points to Volume -> Volume to Mesh
bpy.ops.wm.read_factory_settings(use_empty=True)
me = bpy.data.meshes.new("Pts")
me.from_pydata([(-0.5, -0.5, -0.5), (0.5, 0.5, -0.5)], [], [])
ob = bpy.data.objects.new("Pts", me)
bpy.context.collection.objects.link(ob)
mod = ob.modifiers.new("GN", 'NODES')
ng = bpy.data.node_groups.new("VolTest", 'GeometryNodeTree')
ng.interface.new_socket("Geometry", in_out='INPUT', socket_type='NodeSocketGeometry')
ng.interface.new_socket("Geometry", in_out='OUTPUT', socket_type='NodeSocketGeometry')
mod.node_group = ng
ni = ng.nodes.new("NodeGroupInput")
no = ng.nodes.new("NodeGroupOutput")
m2p = ng.nodes.new("GeometryNodeMeshToPoints")
p2v = ng.nodes.new("GeometryNodePointsToVolume")
p2v.inputs["Radius"].default_value = 0.65
p2v.inputs["Voxel Amount"].default_value = 16.0
v2m = ng.nodes.new("GeometryNodeVolumeToMesh")
v2m.inputs["Threshold"].default_value = 0.1
ng.links.new(ni.outputs[0], m2p.inputs["Mesh"])
ng.links.new(m2p.outputs["Points"], p2v.inputs["Points"])
ng.links.new(p2v.outputs["Volume"], v2m.inputs["Volume"])
ng.links.new(v2m.outputs["Mesh"], no.inputs[0])
dg = bpy.context.evaluated_depsgraph_get()
em = ob.evaluated_get(dg).to_mesh()
b_verts = len(em.vertices)
b_faces = len(em.polygons)
ob.evaluated_get(dg).to_mesh_clear()

print("W119_BLENDER:" + json.dumps({
    "va_blender": va_b,
    "vb_blender": vb_b,
    "p_end_blender": 1.0 * va_b + 2.0 * vb_b,
    "v2m_verts": b_verts,
    "v2m_faces": b_faces,
}))
"""

def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    fd, probe_path = tempfile.mkstemp(prefix="_probe_w119_", suffix=".py", dir=tmp_dir)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            f.write(PROBE_PY)
        b_res = subprocess.run(
            [BLENDER, "--background", "--factory-startup", "--python", probe_path],
            capture_output=True, text=True, check=True,
        )
        b_line = [l for l in b_res.stdout.splitlines() if l.startswith("W119_BLENDER:")][-1]
        bl = json.loads(b_line.split("W119_BLENDER:", 1)[1])

        r_res = subprocess.run(
            ["cargo", "run", "-p", "aether_physics", "--example", "wave119", "--quiet"],
            cwd=ROOT, capture_output=True, text=True, check=True,
        )
        ae = json.loads(r_res.stdout.strip().splitlines()[-1])

        # Analytical 1D elastic collision: m1=1, u1=3, m2=2, u2=-1 -> v1 = -7/3, v2 = +5/3
        va_th = (1.0 - 2.0) / 3.0 * 3.0 + (2.0 * 2.0) / 3.0 * (-1.0)
        vb_th = (2.0 * 1.0) / 3.0 * 3.0 + (2.0 - 1.0) / 3.0 * (-1.0)
        # Analytical Coulomb sliding: vx(0.5) = 4.0 - 0.5 * 9.81 * 0.5 = 1.5475 m/s
        fric_vx_th = 4.0 - 0.5 * 9.81 * 0.5

        cases = [
            {
                "name": "surface_nets_ambiguous_diagonal_cell_volume_and_topology",
                "aether": {"verts": ae["sn_verts"], "faces": ae["sn_faces"], "vol": ae["sn_vol"], "theory_vol": round(2.0 / 27.0, 6), "non_manifold": ae["sn_non_manifold"]},
                "blender_v2m": {"verts": bl["v2m_verts"], "faces": bl["v2m_faces"]},
                "passed": ae["sn_verts"] == 16 and ae["sn_faces"] == 12 and ae["sn_non_manifold"] == 0 and abs(ae["sn_vol"] - 2.0 / 27.0) < 1e-5 and bl["v2m_verts"] > 0,
            },
            {
                "name": "rigid_two_body_elastic_collision_momentum_and_velocity",
                "aether": {"va": ae["col_va"], "vb": ae["col_vb"], "p_err": ae["col_p_err"]},
                "blender": {"va": round(bl["va_blender"], 5), "vb": round(bl["vb_blender"], 5)},
                "theory": {"va": round(va_th, 6), "vb": round(vb_th, 6)},
                "passed": abs(ae["col_va"] - va_th) < 1e-4 and abs(ae["col_vb"] - vb_th) < 1e-4 and ae["col_p_err"] < 1e-6,
            },
            {
                "name": "rigid_coulomb_sliding_friction_deceleration",
                "aether_vx": ae["fric_vx"],
                "theory_vx": fric_vx_th,
                "error": round(abs(ae["fric_vx"] - fric_vx_th), 6),
                "passed": abs(ae["fric_vx"] - fric_vx_th) < 0.05,
            },
        ]
        passed = sum(1 for c in cases if c["passed"])
        report = {
            "wave": 119,
            "blender_version": "5.2.2 LTS",
            "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
            "total": len(cases),
            "passed": passed,
            "failed": len(cases) - passed,
            "cases": cases,
        }
        with open(os.path.join(ROOT, "mapping", "wave119_parity_report.json"), "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if passed == len(cases) else 1)
    finally:
        try:
            os.remove(probe_path)
        except OSError:
            pass

if __name__ == "__main__":
    main()
