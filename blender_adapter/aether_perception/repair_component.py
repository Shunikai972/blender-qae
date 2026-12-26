"""Move one explicit disconnected source mesh island using the vertex guard."""
import math,bpy
from mathutils import Vector
from .repair import move_source_vertices

def move_component(obj,expected_session_id,expected_topology_signature,expected_position_signature,component_id,expected_vertex_count,world_delta,max_displacement_world):
    if obj.type!="MESH" or obj.mode!="OBJECT":raise ValueError("object-mode mesh required")
    if type(component_id) is not int or not 0<=component_id<len(obj.data.vertices):raise ValueError("invalid component id")
    if type(expected_vertex_count) is not int or not 1<=expected_vertex_count<=4096:raise ValueError("invalid expected component count")
    if not isinstance(world_delta,list) or len(world_delta)!=3 or any(type(x) not in (int,float) or not math.isfinite(x) for x in world_delta):raise ValueError("finite world delta required")
    if len(obj.data.vertices)>500000 or len(obj.data.edges)>1000000:raise ValueError("component budget exceeded")
    if type(max_displacement_world) not in (int,float) or not math.isfinite(max_displacement_world) or max_displacement_world<0 or Vector(world_delta).length>max_displacement_world+1e-7:raise ValueError("world displacement budget exceeded")
    # Mesh source edges carry polygon connectivity.
    adj={}
    for e in obj.data.edges:
        a,b=e.vertices;adj.setdefault(a,[]).append(b);adj.setdefault(b,[]).append(a)
    seen={component_id};todo=[component_id]
    while todo:
        for i in adj.get(todo.pop(),[]):
            if i not in seen:
                seen.add(i);todo.append(i)
                if len(seen)>4096:raise ValueError("component point budget exceeded")
    if min(seen)!=component_id or len(seen)!=expected_vertex_count:raise ValueError("component identity/count mismatch")
    bpy.context.view_layer.update()
    matrix=obj.matrix_world.to_3x3()
    if abs(matrix.determinant())<1e-12:raise ValueError("singular world transform")
    delta=matrix.inverted()@Vector(world_delta)
    vertices=obj.data.vertices
    changes=[{"index":i,"old":list(vertices[i].co),"new":list(vertices[i].co+delta)} for i in sorted(seen)]
    result=move_source_vertices(obj,expected_session_id,expected_topology_signature,expected_position_signature,changes,max_displacement_world,_max_changes=4096)
    result["component_id"]=component_id
    return result
