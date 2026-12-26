import math
import bpy
from mathutils import Vector
from mathutils.bvhtree import BVHTree
from .curves import curve_page

def attachment_page(obj, stage, offset, limit, snapshot_id, max_distance_world):
    if stage not in ('source', 'evaluated'): raise ValueError('invalid stage')
    if type(offset) is not int or offset < 0: raise ValueError('invalid offset')
    if type(limit) is not int or not 1 <= limit <= 128: raise ValueError('invalid limit')
    if isinstance(max_distance_world, bool) or not isinstance(max_distance_world, (int, float)) or not math.isfinite(max_distance_world) or max_distance_world < 0: raise ValueError('invalid distance')
    if getattr(obj, 'type', None) != 'CURVES': raise TypeError('expected CURVES')
    surface = getattr(obj.data, 'surface', None)
    if surface is None: return {'status': 'unavailable', 'reason': 'missing_surface'}
    if surface.type != 'MESH' or surface.mode == 'EDIT': return {'status':'unavailable','reason':'surface_not_object_mode_mesh'}
    evaluated_surface = None
    mesh = None
    try:
        if stage == 'source':
            mesh = surface.data
            matrix = surface.matrix_world
        else:
            depsgraph = bpy.context.evaluated_depsgraph_get()
            evaluated_surface = surface.evaluated_get(depsgraph)
            mesh = evaluated_surface.to_mesh()
            matrix = evaluated_surface.matrix_world
        if mesh is None: return {'status': 'unavailable', 'reason': 'missing_surface_mesh'}
        if len(mesh.vertices) > 300000 or len(mesh.polygons) > 300000 or len(mesh.loops)>1_000_000: return {'status': 'unavailable', 'reason': 'surface_count_cap'}
        if len(mesh.vertices)==0 or len(mesh.polygons)==0: return {'status':'unavailable','reason':'empty_surface'}
        vertices = [matrix @ v.co for v in mesh.vertices]
        polygons = [tuple(p.vertices) for p in mesh.polygons]
        bvh = BVHTree.FromPolygons(vertices, polygons, all_triangles=False)
        page = curve_page(obj, stage, offset, limit, snapshot_id, point_limit=1)
        strands = page.get('strands', page.get('items', [])) if isinstance(page, dict) else page
        results = []
        for strand in strands:
            item = {'strand_scope_id': strand.get('scope_id'), 'scope_id': strand.get('scope_id'),
                    'surface_uid': surface.session_uid, 'surface_name': surface.name,
                    'expected_max_distance_world': max_distance_world, 'coordinate_units': 'Blender world units'}
            try: hit = bvh.find_nearest(Vector(strand['root_world']))
            except (KeyError, TypeError, ValueError): hit = None
            if hit is None or hit[0] is None:
                item.update(status='unknown', surface_face_index=None, closest_world_position=None, distance_world=None)
            else:
                closest, _normal, face_index, distance = hit
                item.update(status='within_tolerance' if distance <= max_distance_world else 'outside_tolerance',
                            surface_face_index=face_index, closest_world_position=list(closest), distance_world=distance, distance_unsigned=True)
            results.append(item)
        if isinstance(page, dict):
            out = dict(page)
            out['attachments'] = results
            out['surface_stage']=stage
            return out
        return results
    finally:
        if evaluated_surface is not None: evaluated_surface.to_mesh_clear()
