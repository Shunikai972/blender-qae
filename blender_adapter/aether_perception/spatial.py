"""Read-only world-space nearest-surface queries for Blender mesh objects."""
import math
import bpy
from mathutils.bvhtree import BVHTree


def nearest_surface(obj, stage, world_points, snapshot_id):
    """Return one result per point; empty/no-hit fields are None."""
    if stage not in ('source','evaluated'):raise ValueError('invalid stage')
    if obj.type != 'MESH' or obj.mode != 'OBJECT':
        raise ValueError("obj must be a MESH in OBJECT mode")
    if not isinstance(world_points, (list, tuple)) or not 1 <= len(world_points) <= 64:
        raise ValueError("world_points must contain 1..64 xyz lists")
    points = []
    for point in world_points:
        if not isinstance(point, (list, tuple)) or len(point) != 3:
            raise ValueError("each point must be an xyz list")
        try:
            if any(type(v) not in (int,float) for v in point):raise ValueError('invalid coordinate type')
            p = tuple(float(v) for v in point)
        except (TypeError, ValueError, OverflowError):
            raise ValueError("point coordinates must be finite numbers")
        if not all(math.isfinite(v) for v in p):
            raise ValueError("point coordinates must be finite numbers")
        points.append(p)
    evaluated=None;mesh=obj.data;target=obj
    if stage=="evaluated":
        evaluated=obj.evaluated_get(bpy.context.evaluated_depsgraph_get());target=evaluated;mesh=evaluated.to_mesh()
    try:
        if mesh is None:
            verts, polys = [], []
        else:
            if (len(mesh.vertices) > 300000 or len(mesh.polygons) > 300000
                    or len(mesh.loops) > 1000000):
                raise ValueError("mesh exceeds BVH caps")
            matrix = target.matrix_world
            verts = [matrix @ v.co for v in mesh.vertices]
            polys = [tuple(p.vertices) for p in mesh.polygons]
        bvh = BVHTree.FromPolygons(verts, polys) if verts and polys else None
        results = []
        for p in points:
            hit = bvh.find_nearest(p) if bvh is not None else (None, None, None, None)
            location, normal, face_index, distance = hit
            results.append({
                "input_world": list(p),
                "position_world": list(location) if location is not None else None,
                "distance": distance,
                "face_index": face_index,
                "element_id": (f"{snapshot_id}:{obj.session_uid}:{stage}:face:{face_index}"
                               if face_index is not None else None),
                "normal_world": list(normal) if normal is not None else None,
            })
        return {"snapshot_id":snapshot_id,"object_uid":obj.session_uid,"stage":stage,"distance_unsigned":True,"coordinate_units":"Blender world units","hits":results}
    finally:
        if evaluated is not None and mesh is not None:
            evaluated.to_mesh_clear()
