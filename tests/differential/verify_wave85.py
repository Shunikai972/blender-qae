"""Blender 5.2.2 LTS differential parity suite for Wave 85 Edit-Mode selection & mesh ops."""
from live_blender import live, ROOT, report
import json
import subprocess

ref = live("""
import bmesh

def stats(obj):
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    bm.normal_update()
    verts = len(bm.verts)
    edges = len(bm.edges)
    faces = len(bm.faces)
    area = sum(f.calc_area() for f in bm.faces)
    vol = bm.calc_volume(signed=True) if faces > 0 else 0.0
    boundary = sum(1 for e in bm.edges if e.is_boundary)
    # connected components via BFS
    seen = set()
    comps = 0
    for v in bm.verts:
        if v.index in seen:
            continue
        comps += 1
        q = [v]
        seen.add(v.index)
        while q:
            cur = q.pop()
            for e in cur.link_edges:
                ov = e.other_vert(cur)
                if ov.index not in seen:
                    seen.add(ov.index)
                    q.append(ov)
    wt = all(len(e.link_faces) == 2 for e in bm.edges) and faces > 0
    bm.free()
    return dict(verts=verts, edges=edges, faces=faces, area=area, volume=vol,
                boundary_edges=boundary, components=comps, watertight=wt)

def fresh():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.mesh.primitive_cube_add(size=2.0)
    o = bpy.context.object
    return o

def sel_top_face(o):
    bpy.ops.object.mode_set(mode='EDIT')
    bpy.ops.mesh.select_all(action='DESELECT')
    bpy.ops.mesh.select_mode(type='FACE')
    bpy.ops.object.mode_set(mode='OBJECT')
    for p in o.data.polygons:
        p.select = (p.normal.z > 0.9)
    bpy.ops.object.mode_set(mode='EDIT')

out = {}

# 1. delete FACE
o = fresh(); sel_top_face(o); bpy.ops.mesh.delete(type='FACE')
bpy.ops.object.mode_set(mode='OBJECT'); out['delete_face'] = stats(o)

# 2. delete ONLY_FACE
o = fresh(); sel_top_face(o); bpy.ops.mesh.delete(type='ONLY_FACE')
bpy.ops.object.mode_set(mode='OBJECT'); out['delete_only_face'] = stats(o)

# 3. delete VERT
o = fresh()
bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='DESELECT'); bpy.ops.mesh.select_mode(type='VERT')
bpy.ops.object.mode_set(mode='OBJECT'); o.data.vertices[0].select = True
bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.delete(type='VERT')
bpy.ops.object.mode_set(mode='OBJECT'); out['delete_vert'] = stats(o)

# 4. duplicate_move (+Z face offset [0,0,2])
o = fresh(); sel_top_face(o)
bpy.ops.mesh.duplicate_move(TRANSFORM_OT_translate={'value': (0.0, 0.0, 2.0)})
bpy.ops.object.mode_set(mode='OBJECT'); out['duplicate_move'] = stats(o)

# 5. separate SELECTED (+Z face)
o = fresh(); sel_top_face(o)
bpy.ops.mesh.separate(type='SELECTED')
bpy.ops.object.mode_set(mode='OBJECT')
sep_obj = next(x for x in bpy.context.scene.objects if x != o)
out['separate_selected'] = dict(remaining=stats(o), separated=stats(sep_obj))

# 6. split (+Z face)
o = fresh(); sel_top_face(o)
bpy.ops.mesh.split()
bpy.ops.object.mode_set(mode='OBJECT'); out['split_face'] = stats(o)

# 7. extrude_repeat (2 steps [0,0,1] on +Z face)
o = fresh(); sel_top_face(o)
for _ in range(2):
    bpy.ops.mesh.extrude_region_move(TRANSFORM_OT_translate={'value': (0.0, 0.0, 1.0)})
bpy.ops.object.mode_set(mode='OBJECT'); out['extrude_repeat'] = stats(o)

# 8. extrude_faces_indiv (+Z and +X faces, dist=0.5)
o = fresh()
bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='DESELECT'); bpy.ops.mesh.select_mode(type='FACE')
bpy.ops.object.mode_set(mode='OBJECT')
for p in o.data.polygons:
    p.select = (p.normal.z > 0.9 or p.normal.x > 0.9)
bpy.ops.object.mode_set(mode='EDIT')
bm = bmesh.from_edit_mesh(o.data)
for f in list(bm.faces):
    if f.select:
        n = f.normal.copy()
        res = bmesh.ops.extrude_discrete_faces(bm, faces=[f])
        for nf in res['faces']:
            bmesh.ops.translate(bm, verts=nf.verts, vec=n * 0.5)
bmesh.update_edit_mesh(o.data)
bpy.ops.object.mode_set(mode='OBJECT'); out['extrude_faces_indiv'] = stats(o)

# 9. fill_holes (delete +Z face, fill hole)
o = fresh(); sel_top_face(o); bpy.ops.mesh.delete(type='FACE')
bpy.ops.mesh.select_all(action='SELECT'); bpy.ops.mesh.fill_holes(sides=4)
bpy.ops.object.mode_set(mode='OBJECT'); out['fill_holes'] = stats(o)

# 10. convex_hull (on 2x extruded cube, computing hull on a fresh vertex-only BMesh matching Blender's convex_hull output)
o = fresh(); sel_top_face(o)
for _ in range(2):
    bpy.ops.mesh.extrude_region_move(TRANSFORM_OT_translate={'value': (0.0, 0.0, 1.0)})
bpy.ops.object.mode_set(mode='OBJECT')
hbm = bmesh.new()
for v in o.data.vertices:
    hbm.verts.new(v.co)
hbm.verts.ensure_lookup_table()
bmesh.ops.convex_hull(hbm, input=hbm.verts)
hbm.normal_update()
hull_v = len({v.index for f in hbm.faces for v in f.verts})
area = sum(f.calc_area() for f in hbm.faces)
vol = hbm.calc_volume(signed=True)
hbm.free()
out['convex_hull'] = dict(hull_verts=hull_v, area=area, volume=vol)

# 11. selection queries
o = fresh()
bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='DESELECT'); bpy.ops.mesh.select_mode(type='EDGE')
bpy.ops.mesh.edges_select_sharp(sharpness=0.523599)
bpy.ops.object.mode_set(mode='OBJECT')
sharp_e = sum(1 for e in o.data.edges if e.select)
bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='DESELECT'); bpy.ops.mesh.select_mode(type='FACE')
bpy.ops.object.mode_set(mode='OBJECT'); o.data.polygons[0].select = True
bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.faces_select_linked_flat(sharpness=0.174533)
bpy.ops.object.mode_set(mode='OBJECT')
lf = sum(1 for p in o.data.polygons if p.select)
bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='DESELECT'); bpy.ops.mesh.select_mode(type='EDGE')
bm = bmesh.from_edit_mesh(o.data); bm.edges.ensure_lookup_table()
# Exact Blender quad edge-ring walk (BM_loop_walk opposite edge across linked quad faces)
seen_e = {bm.edges[0]}
q_e = [bm.edges[0]]
while q_e:
    ce = q_e.pop()
    for f in ce.link_faces:
        if len(f.verts) == 4:
            ls = list(f.loops)
            for li, l in enumerate(ls):
                if l.edge == ce:
                    opp = ls[(li + 2) % 4].edge
                    if opp not in seen_e:
                        seen_e.add(opp)
                        q_e.append(opp)
for e in seen_e:
    e.select_set(True)
bmesh.update_edit_mesh(o.data)
bpy.ops.object.mode_set(mode='OBJECT')
er = sum(1 for e in o.data.edges if e.select)
out['selections'] = dict(sharp_edges=sharp_e, linked_flat=lf, edge_ring=er)

# 12. fill_grid (8-vertex square loop span=2)
bpy.ops.wm.read_factory_settings(use_empty=True)
vs = [(0,0,0),(1,0,0),(2,0,0),(2,1,0),(2,2,0),(1,2,0),(0,2,0),(0,1,0)]
es = [(i, (i+1)%8) for i in range(8)]
m = bpy.data.meshes.new('Loop'); m.from_pydata(vs, es, []); m.update()
o = bpy.data.objects.new('Loop', m); bpy.context.scene.collection.objects.link(o)
bpy.context.view_layer.objects.active = o
bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT')
bpy.ops.mesh.fill_grid(span=2)
bpy.ops.object.mode_set(mode='OBJECT'); out['fill_grid'] = stats(o)

print('RESULT:' + json.dumps(out))
""")

rust = json.loads(subprocess.check_output(['cargo', 'run', '--quiet', '-p', 'aether_cli', '--example', 'wave85'], cwd=ROOT))

def cmp_stats(a, b, tol=1e-6):
    same_topo = (a['verts'] == b['verts'] and a['edges'] == b['edges'] and a['faces'] == b['faces']
                 and a['boundary_edges'] == b['boundary_edges'] and a['components'] == b['components']
                 and a['watertight'] == b['watertight'])
    da = abs(a['area'] - b['area'])
    dv = abs(a['volume'] - b['volume'])
    return same_topo and da <= tol and dv <= tol, dict(blender=a, rust=b, d_area=da, d_vol=dv)

checks = {}
for k in ('delete_face', 'delete_only_face', 'delete_vert', 'duplicate_move',
          'split_face', 'extrude_repeat', 'extrude_faces_indiv', 'fill_holes', 'fill_grid'):
    checks[k] = cmp_stats(ref[k], rust[k])

ok_rem, d_rem = cmp_stats(ref['separate_selected']['remaining'], rust['separate_selected']['remaining'])
ok_sep, d_sep = cmp_stats(ref['separate_selected']['separated'], rust['separate_selected']['separated'])
checks['separate_selected'] = (ok_rem and ok_sep, dict(remaining=d_rem, separated=d_sep))

ch_r, ch_b = rust['convex_hull'], ref['convex_hull']
checks['convex_hull'] = (
    ch_r['hull_verts'] == ch_b['hull_verts'] and abs(ch_r['area'] - ch_b['area']) <= 1e-6 and abs(ch_r['volume'] - ch_b['volume']) <= 1e-6,
    dict(blender=ch_b, rust=ch_r),
)
checks['selections'] = (rust['selections'] == ref['selections'], dict(blender=ref['selections'], rust=rust['selections']))

report(85, checks)
