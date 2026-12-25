"""Blender 5.2.2 LTS differential parity suite for Waves 89-90 (FCurve extrapolation/cycles, NLA blend, Sculpt brushes)."""
from live_blender import live, ROOT, report
import json
import subprocess

ref = live("""
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add()
o = bpy.context.object
o.location = (2.0, 0.0, 0.0)
o.keyframe_insert('location', index=0, frame=1)
o.location = (12.0, 0.0, 0.0)
o.keyframe_insert('location', index=0, frame=11)
act = o.animation_data.action
# Blender 5.2 slotted action channelbag
slot = o.animation_data.action_slot
cb = act.layers[0].strips[0].channelbag(slot)
fc = cb.fcurves[0]
for kp in fc.keyframe_points:
    kp.interpolation = 'LINEAR'
fc.extrapolation = 'LINEAR'
lin_pre = fc.evaluate(-4.0)
lin_post = fc.evaluate(21.0)
mod = fc.modifiers.new('CYCLES')
cyc_post = fc.evaluate(16.0)

# NLA blend (influence=0.5)
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add()
o2 = bpy.context.object
o2.location = (0.0, 0.0, 0.0); o2.keyframe_insert('location', index=0, frame=1)
o2.location = (10.0, 0.0, 0.0); o2.keyframe_insert('location', index=0, frame=11)
a1 = o2.animation_data.action
a2 = a1.copy()
cb2 = a2.layers[0].strips[0].channelbag(a2.slots[0])
for kp in cb2.fcurves[0].keyframe_points:
    kp.interpolation = 'LINEAR'
    kp.co.y += 4.0
    kp.handle_left.y += 4.0
    kp.handle_right.y += 4.0
for kp in a1.layers[0].strips[0].channelbag(a1.slots[0]).fcurves[0].keyframe_points:
    kp.interpolation = 'LINEAR'
o2.animation_data.action = None
t1 = o2.animation_data.nla_tracks.new()
s1 = t1.strips.new('Base', 1, a1)
s1.action_slot = a1.slots[0]
t2 = o2.animation_data.nla_tracks.new()
s2 = t2.strips.new('Overlay', 1, a2)
s2.action_slot = a2.slots[0]
s2.use_animated_influence = True
s2.influence = 0.5
s2.keyframe_insert('influence', frame=6)
bpy.context.scene.frame_set(6)
nla_f6 = list(o2.location)

print('RESULT:' + json.dumps(dict(
    lin_pre=lin_pre,
    lin_post=lin_post,
    cyc_post=cyc_post,
    nla_f6=nla_f6,
)))
""")

rust = json.loads(subprocess.check_output(['cargo', 'run', '--quiet', '-p', 'aether_cli', '--example', 'wave89_90'], cwd=ROOT))

checks = {
    'fcurve_linear_extrap_pre': (abs(ref['lin_pre'] - rust['lin_pre']) < 1e-6, dict(blender=ref['lin_pre'], rust=rust['lin_pre'])),
    'fcurve_linear_extrap_post': (abs(ref['lin_post'] - rust['lin_post']) < 1e-6, dict(blender=ref['lin_post'], rust=rust['lin_post'])),
    'fcurve_cycles_repeat': (abs(ref['cyc_post'] - rust['cyc_post']) < 1e-6, dict(blender=ref['cyc_post'], rust=rust['cyc_post'])),
    'nla_strip_influence_blend': (max(abs(a - b) for a, b in zip(ref['nla_f6'], rust['nla_f6'])) < 1e-6, dict(blender=ref['nla_f6'], rust=rust['nla_f6'])),
    'sculpt_11_brushes_active': (
        all(v['affected'] > 0 and v['vol'] > 0.0 for v in rust['brushes'].values()) and rust['brushes']['grab']['top_z'] > 1.1 and rust['brushes']['flatten']['top_z'] < 1.0,
        rust['brushes'],
    ),
}
report(89, checks)
