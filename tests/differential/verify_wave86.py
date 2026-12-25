"""Blender 5.2.2 LTS differential parity suite for Wave 86 Geometry Nodes, Curves, Camera/BoneInfo, Timeline, GP."""
from live_blender import live, ROOT, report
import json
import subprocess

ref = live("""
from mathutils import Vector

# 1. Open cubic Bezier
bpy.ops.wm.read_factory_settings(use_empty=True)
c = bpy.data.curves.new('Bez', 'CURVE')
c.dimensions = '3D'
s = c.splines.new('BEZIER')
s.bezier_points.add(1)
s.bezier_points[0].co = (0, 0, 0)
s.bezier_points[0].handle_left = (-1, 0, 0)
s.bezier_points[0].handle_right = (1, 2, 0)
s.bezier_points[0].handle_left_type = 'FREE'
s.bezier_points[0].handle_right_type = 'FREE'
s.bezier_points[1].co = (3, 0, 0)
s.bezier_points[1].handle_left = (2, -2, 1)
s.bezier_points[1].handle_right = (4, 0, 0)
s.bezier_points[1].handle_left_type = 'FREE'
s.bezier_points[1].handle_right_type = 'FREE'
s.resolution_u = 8
o = bpy.data.objects.new('Bez', c)
bpy.context.scene.collection.objects.link(o)
deps = bpy.context.evaluated_depsgraph_get()
ev = o.evaluated_get(deps)
m = ev.to_mesh()
bez_pts = [list(v.co) for v in m.vertices]
ev.to_mesh_clear()

# 2. Open rational NURBS (order_u=4, endpoint_u=True)
cn = bpy.data.curves.new('Nurbs', 'CURVE')
cn.dimensions = '3D'
sn = cn.splines.new('NURBS')
sn.points.add(3)
pts = [(0,0,0,1), (1,2,0,2), (2,2,1,1.5), (3,0,0,1)]
for i, p in enumerate(pts):
    sn.points[i].co = p
sn.order_u = 4
sn.use_endpoint_u = True
sn.resolution_u = 8
on = bpy.data.objects.new('Nurbs', cn)
bpy.context.scene.collection.objects.link(on)
deps = bpy.context.evaluated_depsgraph_get()
evn = on.evaluated_get(deps)
mn = evn.to_mesh()
nurbs_pts = [list(v.co) for v in mn.vertices]
evn.to_mesh_clear()

# 3. Camera horizontal FOV (35mm lens, 36mm sensor)
cam = bpy.data.cameras.new('Cam')
cam.lens = 35.0
cam.sensor_width = 36.0
cam.sensor_fit = 'HORIZONTAL'
fov_x = cam.angle_x

# 4. Bone length
arm = bpy.data.armatures.new('Arm')
oa = bpy.data.objects.new('Arm', arm)
bpy.context.scene.collection.objects.link(oa)
bpy.context.view_layer.objects.active = oa
bpy.ops.object.mode_set(mode='EDIT')
b = arm.edit_bones.new('B')
b.head = (1, 2, 3)
b.tail = (4, 6, 3)
bone_len = b.length
bpy.ops.object.mode_set(mode='OBJECT')

# 5. Grease Pencil multi-layer frame hold & merge check (Blender 5.2 GPv3)
gp = bpy.data.grease_pencils.new('GP')
l1 = gp.layers.new('Ink')
f1 = l1.frames.new(1)
f1.drawing.add_strokes(sizes=[2])
st1 = f1.drawing.strokes
st1[0].points[0].position = (0, 0, 0)
st1[0].points[1].position = (1, 0, 0)
l2 = gp.layers.new('Fill')
f2 = l2.frames.new(1)
f2.drawing.add_strokes(sizes=[2])
st2 = f2.drawing.strokes
st2[0].points[0].position = (0, 1, 0)
st2[0].points[1].position = (1, 1, 0)
# Held stroke counts at frame 5
bpy.context.scene.frame_set(5)
held_total = len(l1.current_frame().drawing.strokes) + len(l2.current_frame().drawing.strokes)

print('RESULT:' + json.dumps(dict(
    bezier_pts=bez_pts,
    nurbs_pts=nurbs_pts,
    camera_fov_x=fov_x,
    bone_len=bone_len,
    held_total=held_total,
)))
""")

rust = json.loads(subprocess.check_output(['cargo', 'run', '--quiet', '-p', 'aether_cli', '--example', 'wave86'], cwd=ROOT))

d_bez = max(abs(x - y) for a, b in zip(ref['bezier_pts'], rust['bezier_pts']) for x, y in zip(a, b))
d_nurbs = max(abs(x - y) for a, b in zip(ref['nurbs_pts'], rust['nurbs_pts']) for x, y in zip(a, b))
d_fov = abs(ref['camera_fov_x'] - rust['camera_fov_x'])
d_bone = abs(ref['bone_len'] - rust['bone_len'])

checks = {
    'bezier_open_eval': (len(ref['bezier_pts']) == len(rust['bezier_pts']) and d_bez < 1e-5, dict(n=len(rust['bezier_pts']), max_err=d_bez)),
    'nurbs_rational_order4': (len(ref['nurbs_pts']) == len(rust['nurbs_pts']) and d_nurbs < 1e-5, dict(n=len(rust['nurbs_pts']), max_err=d_nurbs)),
    'camera_info_fov_x': (d_fov < 1e-6, dict(blender=ref['camera_fov_x'], rust=rust['camera_fov_x'], err=d_fov)),
    'bone_info_length': (d_bone < 1e-6, dict(blender=ref['bone_len'], rust=rust['bone_len'], err=d_bone)),
    'timeline_cache_seek': (
        rust['timeline_f6'] == [3.0, -1.5, 6.0] and rust['timeline_f3'] == [1.5, -0.75, 3.0] and rust['timeline_cached'] >= 7,
        dict(f6=rust['timeline_f6'], f3=rust['timeline_f3'], cached=rust['timeline_cached']),
    ),
    'bishop_frame_orthonormal': (rust['max_ortho_err'] < 1e-9, dict(max_ortho_err=rust['max_ortho_err'])),
    'gp_multilayer_hold_merge': (rust['gp_merged_strokes'] == ref['held_total'], dict(blender=ref['held_total'], rust=rust['gp_merged_strokes'])),
}
report(86, checks)
