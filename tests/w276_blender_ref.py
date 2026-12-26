
import bpy, bmesh, json, mathutils

def dump(bm, mat_attr=True, uv_layer=None):
    bm.normal_update()
    bm.verts.ensure_lookup_table()
    bm.faces.ensure_lookup_table()
    bm.edges.ensure_lookup_table()
    verts = [[float(v.co.x), float(v.co.y), float(v.co.z)] for v in bm.verts]
    faces = [[v.index for v in f.verts] for f in bm.faces]
    bm.verts.index_update()
    faces = [[v.index for v in f.verts] for f in bm.faces]
    f_mats = [int(f.material_index) for f in bm.faces]
    f_smooth = [bool(f.smooth) for f in bm.faces]
    f_normals = [[float(f.normal.x), float(f.normal.y), float(f.normal.z)] for f in bm.faces]
    area = float(sum(f.calc_area() for f in bm.faces))
    vol = float(bm.calc_volume(signed=True))
    boundary = sum(1 for e in bm.edges if len(e.link_faces) == 1)
    non_man = sum(1 for e in bm.edges if len(e.link_faces) > 2)
    uvs = []
    if uv_layer is not None and uv_layer in bm.loops.layers.uv:
        lay = bm.loops.layers.uv[uv_layer]
        for f in bm.faces:
            uvs.append([[float(l[lay].uv.x), float(l[lay].uv.y)] for l in f.loops])
    return {
        "verts": verts, "faces": faces, "face_mats": f_mats,
        "face_smooth": f_smooth, "face_normals": f_normals, "uvs": uvs,
        "area": area, "volume": vol,
        "boundary_edges": boundary, "non_manifold_edges": non_man,
        "watertight": (boundary == 0 and non_man == 0 and len(bm.faces) > 0),
    }

def skewed_quad():
    bm = bmesh.new()
    pts = [(0,0,0),(3,0,0),(2.2,1.5,0),(-0.4,1.2,0)]
    f = bm.faces.new([bm.verts.new(p) for p in pts])
    f.material_index = 2
    f.smooth = True
    bm.normal_update()
    return bm, f

def concave_l():
    bm = bmesh.new()
    pts = [(0,0,0),(2,0,0),(2,1,0),(1,1,0),(1,2,0),(0,2,0)]
    f = bm.faces.new([bm.verts.new(p) for p in pts])
    f.material_index = 1
    f.smooth = True
    bm.normal_update()
    return bm, f

def asym_box():
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=2.0)
    for v in bm.verts:
        if v.co.x > 0:
            v.co.x *= 1.7
            v.co.z += 0.3
    bm.normal_update()
    return bm

def skewed_grid():
    bm = bmesh.new()
    vs = [bm.verts.new(p) for p in [
        (-1,-1,0),(0.1,-1,0),(1.2,-1,0),
        (-1,0,0),(0.15,0.1,0),(1.1,0.2,0),
        (-1,1,0),(-0.1,1,0),(1,1,0),
    ]]
    for q in [(0,1,4,3),(1,2,5,4),(3,4,7,6),(4,5,8,7)]:
        bm.faces.new([vs[i] for i in q])
    bm.normal_update()
    return bm, vs

out = {"blender_version": bpy.app.version_string, "build_hash": bpy.app.build_hash.decode()}

# 1. Concave 8-gon triangulation
bm = bmesh.new()
pts = [(0,0,0),(3,0,0),(3,1,0),(1,1,0),(1,2,0),(2.5,2,0),(2.5,3,0),(0,3,0)]
f = bm.faces.new([bm.verts.new(p) for p in pts])
bm.normal_update()
bmesh.ops.triangulate(bm, faces=[f], quad_method='SHORT_EDGE', ngon_method='EAR_CLIP')
out["triangulate_concave"] = dump(bm); bm.free()

# 2. Quad split ShortEdge / LongEdge
for name, qm in [("triangulate_quad_short", "SHORT_EDGE"), ("triangulate_quad_long", "LONG_EDGE")]:
    bm, f = skewed_quad()
    bmesh.ops.triangulate(bm, faces=[f], quad_method=qm, ngon_method='EAR_CLIP')
    out[name] = dump(bm); bm.free()

# 3. Inset individual
for label, maker, t, d, even, rel in [
    ("inset_l_even_false", concave_l, 0.2, 0.05, False, False),
    ("inset_l_even_true", concave_l, 0.2, 0.05, True, False),
    ("inset_skew_even_false", skewed_quad, 0.25, 0.0, False, False),
    ("inset_skew_even_true", skewed_quad, 0.25, 0.0, True, False),
    ("inset_skew_relative", skewed_quad, 0.1, 0.05, True, True),
]:
    bm, f = maker()
    bmesh.ops.inset_individual(bm, faces=[f], thickness=t, depth=d, use_even_offset=even, use_relative_offset=rel)
    out[label] = dump(bm); bm.free()

# 4. Poke modes
for label, cm, off, rel in [
    ("poke_median", "MEAN", 0.2, False),
    ("poke_weighted", "MEAN_WEIGHTED", 0.2, True),
    ("poke_bounds", "BOUNDS", 0.15, False),
]:
    bm = bmesh.new()
    f = bm.faces.new([bm.verts.new(p) for p in [(0,0,0),(4,0,0),(2.5,1,0),(0.5,1,0)]])
    bm.normal_update()
    bmesh.ops.poke(bm, faces=[f], offset=off, center_mode=cm, use_relative_offset=rel)
    out[label] = dump(bm); bm.free()

# 5. Extrude region cube (+Z face, remove internal original face as mesh.extrude_region_move does)
bm = bmesh.new()
bmesh.ops.create_cube(bm, size=2.0)
bm.normal_update()
top = [f for f in bm.faces if f.normal.z > 0.9][0]
ret = bmesh.ops.extrude_face_region(bm, geom=[top])
vs = [g for g in ret["geom"] if isinstance(g, bmesh.types.BMVert)]
bmesh.ops.translate(bm, verts=vs, vec=(0,0,1))
bmesh.ops.delete(bm, geom=[top], context='FACES_ONLY')
out["extrude_region_cube"] = dump(bm); bm.free()

# 6. Extrude discrete open skewed quad + UVs
bm, f = skewed_quad()
lay = bm.loops.layers.uv.new("UVMap")
uv0 = [(0.0,0.0),(1.0,0.0),(0.8,0.7),(0.1,0.9)]
for l, uv in zip(f.loops, uv0):
    l[lay].uv = uv
nrm = f.normal.copy()
ret = bmesh.ops.extrude_discrete_faces(bm, faces=[f])
for nf in ret["faces"]:
    bmesh.ops.translate(bm, verts=nf.verts, vec=nrm * 1.0)
out["extrude_discrete_open"] = dump(bm, uv_layer="UVMap"); bm.free()

# 7. Extrude discrete 2 adjacent faces of cube
bm = bmesh.new()
bmesh.ops.create_cube(bm, size=2.0)
bm.normal_update()
f_pz = [f for f in bm.faces if f.normal.z > 0.9][0]
f_px = [f for f in bm.faces if f.normal.x > 0.9][0]
ret = bmesh.ops.extrude_discrete_faces(bm, faces=[f_pz, f_px])
for nf in ret["faces"]:
    nf.normal_update()
    bmesh.ops.translate(bm, verts=nf.verts, vec=nf.normal * 0.5)
out["extrude_discrete_cube2"] = dump(bm); bm.free()

# 8. Bridge loops
bm = bmesh.new()
a = [bm.verts.new(p) for p in [(0,0,0),(1,0,0),(1,1,0),(0,1,0)]]
b = [bm.verts.new(p) for p in [(0.2,0.9,2),(1.1,0.8,2),(1.0,-0.1,2),(0.1,0.0,2)]]
ea = [bm.edges.new((a[i], a[(i+1)%4])) for i in range(4)]
eb = [bm.edges.new((b[i], b[(i+1)%4])) for i in range(4)]
bmesh.ops.bridge_loops(bm, edges=ea+eb)
out["bridge_loops"] = dump(bm); bm.free()

# 9. Bisect plane clear_outer
bm = asym_box()
bmesh.ops.bisect_plane(bm, geom=bm.verts[:]+bm.edges[:]+bm.faces[:], dist=1e-4,
    plane_co=(0.1,0,0), plane_no=(1.0,0.35,0.15), use_snap_center=True, clear_outer=True, clear_inner=False)
out["bisect_clear_outer"] = dump(bm); bm.free()

# 10. Symmetrize X & -X
for name, d in [("symmetrize_x", "X"), ("symmetrize_neg_x", "-X")]:
    bm = asym_box()
    bmesh.ops.symmetrize(bm, input=bm.verts[:]+bm.edges[:]+bm.faces[:], direction=d, dist=1e-4)
    out[name] = dump(bm); bm.free()

# 11. Dissolve edge & vert on skewed 2x2 grid
bm, vs = skewed_grid()
e_mid = [e for e in bm.edges if {e.verts[0].index, e.verts[1].index} == {1, 4} or {vs[1], vs[4]} == set(e.verts)][0]
bmesh.ops.dissolve_edges(bm, edges=[e_mid])
out["dissolve_edge"] = dump(bm); bm.free()

bm, vs = skewed_grid()
bmesh.ops.dissolve_verts(bm, verts=[vs[4]])
out["dissolve_vert"] = dump(bm); bm.free()

# 12. Recalc normals closed two + open bowl
bm = bmesh.new()
ret1 = bmesh.ops.create_cube(bm, size=1.0)
for f in bm.faces:
    f.normal_flip()
ret2 = bmesh.ops.create_cube(bm, size=1.0)
for v in ret2["verts"]:
    v.co.x *= 1.2; v.co.y *= 0.8; v.co.x += 4.0
for f in bm.faces:
    if all(v in ret2["verts"] for v in f.verts) and f.normal.z < -0.9:
        f.normal_flip(); break
bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])
out["recalc_closed_two"] = dump(bm); bm.free()

bm = bmesh.new()
vs = [bm.verts.new(p) for p in [(-1,-1,0.5),(1,-1,0.5),(1,1,0.5),(-1,1,0.5),(-0.4,-0.4,0),(0.4,-0.4,0),(0.4,0.4,0),(-0.4,0.4,0)]]
for q in [(4,7,6,5),(0,4,5,1),(1,5,6,2),(2,6,7,3),(3,7,4,0)]:
    bm.faces.new([vs[i] for i in q])
bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])
out["recalc_open_bowl"] = dump(bm); bm.free()

# 13. Merge doubles
bm = bmesh.new()
bmesh.ops.create_cube(bm, size=2.0)
bm.verts.new((1.0 + 1e-5, 1.0, 1.0))
bm.verts.new((-1.0, -1.0 + 2e-5, -1.0))
bmesh.ops.remove_doubles(bm, verts=bm.verts[:], dist=1e-3)
out["merge_doubles"] = dump(bm); bm.free()

# 14. Diagonal knife bisect through opposite cube corners
bm = bmesh.new()
bmesh.ops.create_cube(bm, size=2.0)
bmesh.ops.bisect_plane(bm, geom=bm.verts[:]+bm.edges[:]+bm.faces[:], dist=1e-6,
    plane_co=(0,0,0), plane_no=(1,-1,0), use_snap_center=True, clear_outer=False, clear_inner=False)
out["knife_diag_cube"] = dump(bm); bm.free()

print("BLENDER_JSON:" + json.dumps(out))
