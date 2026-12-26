
import bpy, json, mathutils

out = {"blender_version": bpy.app.version_string, "build_hash": bpy.app.build_hash.decode()}

bpy.ops.wm.read_factory_settings(use_empty=True)

# --- 1. RNA dynamic array shapes, clamping, readonly, non-finite, enum flags, pointers ---
me = bpy.data.meshes.new("CubeMesh")
me.from_pydata([(-1,-1,-1),(1,-1,-1),(1,1,-1),(-1,1,-1),(-1,-1,1),(1,-1,1),(1,1,1),(-1,1,1)], [],
               [(0,3,2,1),(4,5,6,7),(0,1,5,4),(2,3,7,6),(1,2,6,5),(3,0,4,7)])
obj = bpy.data.objects.new("Obj", me)
col = bpy.data.collections.new("Col")
bpy.context.scene.collection.children.link(col)
col.objects.link(obj)
mat = bpy.data.materials.new("Mat")
mat.diffuse_color = (-0.2, 0.3, 1.5, 0.7)
obj.location = (1.3, -2.7, 0.15)
obj.scale = (2.0, 0.5, 1.25)
bev = obj.modifiers.new("Bev", 'BEVEL')
bev.width = 0.27
bev.segments = 2000
bev.offset_type = 'WIDTH'
bpy.context.scene.tool_settings.snap_elements = {'VERTEX', 'EDGE'}

def rejects(fn):
    try:
        fn()
        return False
    except Exception:
        return True

out["rna"] = {
    "location": list(obj.location),
    "scale": list(obj.scale),
    "diffuse_color": list(mat.diffuse_color),
    "bevel_width": float(bev.width),
    "bevel_segments": int(bev.segments),
    "bevel_offset_type": str(bev.offset_type),
    "snap_elements": sorted(list(bpy.context.scene.tool_settings.snap_elements)),
    "matrix_world_readonly": bool(obj.bl_rna.properties["matrix_world"].is_readonly),
    "matrix_world_array_len": int(obj.bl_rna.properties["matrix_world"].array_length),
    "location_array_len": int(obj.bl_rna.properties["location"].array_length),
    "diffuse_color_array_len": int(mat.bl_rna.properties["diffuse_color"].array_length),
    "offset_type_is_enum_flag": bool(bev.bl_rna.properties["offset_type"].is_enum_flag),
    "snap_elements_is_enum_flag": bool(bpy.context.scene.tool_settings.bl_rna.properties["snap_elements"].is_enum_flag),
    "reject_short_arr": rejects(lambda: setattr(obj, "location", (1.0, 2.0))),
    "reject_long_arr": rejects(lambda: setattr(obj, "location", (1.0, 2.0, 3.0, 4.0))),
    "reject_readonly": rejects(lambda: setattr(obj, "type", "CAMERA")),
    "reject_bad_ptr": rejects(lambda: setattr(obj, "parent", me)),
    "reject_bad_col": rejects(lambda: col.objects.link(mat)),
    "reject_bad_flag": rejects(lambda: setattr(bpy.context.scene.tool_settings, "snap_elements", {'VERTEX', '__BAD__'})),
}

# --- 2. Scene parenting keep-world inverse (3-level non-uniform scale + rotation) ---
gp = bpy.data.objects.new("GP", None)
pa = bpy.data.objects.new("Parent", None)
ch = bpy.data.objects.new("Child", me)
col.objects.link(gp)
col.objects.link(pa)
col.objects.link(ch)
gp.location = (1.5, -0.5, 2.0)
gp.rotation_euler = (0.3, -0.4, 0.7)
gp.scale = (1.8, 0.7, 1.2)
pa.location = (-2.0, 1.0, 0.5)
pa.rotation_euler = (-0.2, 0.5, 1.1)
pa.scale = (0.8, 1.5, 0.6)
ch.location = (0.7, 1.3, -0.8)
ch.rotation_euler = (0.4, 0.1, -0.6)
ch.scale = (1.1, 0.9, 1.4)
bpy.context.view_layer.update()

ch_world_before = ch.matrix_world.copy()
pa_world = pa.matrix_world.copy()
gp_world = gp.matrix_world.copy()

# Reparent pa -> gp keeping world (shear-free? gp has non-uniform scale + rot; check raw matrix_parent_inverse formula!)
ch.parent = pa
ch.matrix_parent_inverse = pa_world.inverted()
bpy.context.view_layer.update()
ch_world_after_p1 = ch.matrix_world.copy()

# Now reparent ch from pa to gp keeping world (explicit matrix_parent_inverse = gp_world^-1 * pa_world * old_inv)
old_inv = ch.matrix_parent_inverse.copy()
ch.parent = gp
ch.matrix_parent_inverse = gp_world.inverted() @ pa_world @ old_inv
bpy.context.view_layer.update()
ch_world_after_p2 = ch.matrix_world.copy()

def mat_flat(m):
    return [float(m[r][c]) for r in range(4) for c in range(4)]

out["scene"] = {
    "ch_world_before": mat_flat(ch_world_before),
    "ch_world_after_p1": mat_flat(ch_world_after_p1),
    "ch_world_after_p2": mat_flat(ch_world_after_p2),
    "ch_parent_inv_p2": mat_flat(ch.matrix_parent_inverse),
}

# --- 3. Shared mesh users ---
ch2 = bpy.data.objects.new("ChildCopy", me)
col.objects.link(ch2)
users_linked = int(me.users)
ch2.data = ch2.data.copy()
users_after_single = int(me.users)
out["shared_mesh"] = {
    "users_linked": users_linked,
    "users_after_single": users_after_single,
}

print("BLENDER_JSON:" + json.dumps(out))
