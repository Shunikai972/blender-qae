"""Read-only evaluated particles, point clouds and dependency-graph instances."""
import bpy,math
from .mesh import _vec,_matrix,_world

def _page(offset,limit,maximum=256):
    if type(offset) is not int or offset<0 or type(limit) is not int or not 1<=limit<=maximum:raise ValueError("invalid page")

def _finite(x):
    return float(x) if math.isfinite(float(x)) else None

def particle_page(obj,system_name,offset,limit,snapshot_id):
    _page(offset,limit)
    ev=obj.evaluated_get(bpy.context.evaluated_depsgraph_get())
    systems=ev.particle_systems
    if system_name is None:
        rows=[{"name":systems[i].name,"index":i,"type":systems[i].settings.type,
               "count":len(systems[i].particles),"settings_name":systems[i].settings.name}
              for i in range(offset,min(offset+limit,len(systems)))]
        return {"object_uid":obj.session_uid,"snapshot_id":snapshot_id,"stage":"evaluated","systems":rows,"total":len(systems),"offset":offset}
    if not isinstance(system_name,str):raise ValueError("system name required")
    ps=systems.get(system_name)
    if ps is None:raise ValueError("particle system not found")
    total=len(ps.particles);items=[]
    for i in range(offset,min(offset+limit,total)):
        p=ps.particles[i]
        items.append({"index":i,"element_id":f"{snapshot_id}:{obj.session_uid}:evaluated:particle:{ps.name}:{i}",
                      "location_world":_vec(p.location),"velocity_world":_vec(p.velocity),
                      "rotation":_vec(p.rotation),"angular_velocity":_vec(p.angular_velocity),
                      "birth_time":_finite(p.birth_time),"lifetime":_finite(p.lifetime),"die_time":_finite(p.die_time),
                      "size":_finite(p.size),"alive_state":p.alive_state,"exists":bool(p.is_exist),"visible":bool(p.is_visible),
                      "hair_key_count":len(p.hair_keys)})
    return {"snapshot_id":snapshot_id,"object_uid":obj.session_uid,"stage":"evaluated","system":ps.name,"frame":bpy.context.scene.frame_current,
            "total":total,"offset":offset,"next_offset":offset+len(items) if offset+len(items)<total else None,"particles":items,
            "coordinate_units":"Blender world units; evaluated particles at current frame"}

def instance_page(offset,limit,snapshot_id,parent_uid=None):
    _page(offset,limit,128)
    if parent_uid is not None and type(parent_uid) is not int:raise ValueError("invalid parent uid")
    total=0;rows=[]
    for inst in bpy.context.evaluated_depsgraph_get().object_instances:
        if not inst.is_instance:continue
        parent=inst.parent;original_parent=parent.original if parent else None
        uid=original_parent.session_uid if original_parent else None
        if parent_uid is not None and uid!=parent_uid:continue
        i=total;total+=1
        if not offset<=i<offset+limit:continue
        ob=inst.instance_object or inst.object
        original=ob.original if ob else None
        rows.append({"index":i,"element_id":f"{snapshot_id}:instance:{i}",
                     "parent_uid":uid,"parent_name":original_parent.name if original_parent else None,
                     "object_uid":original.session_uid if original else None,"object_name":original.name if original else None,
                     "persistent_id":list(inst.persistent_id),"random_id":inst.random_id,
                     "matrix_world":_matrix(inst.matrix_world),"orco":_vec(inst.orco),"uv":_vec(inst.uv),
                     "show_self":bool(inst.show_self),"show_particles":bool(inst.show_particles)})
    return {"snapshot_id":snapshot_id,"stage":"evaluated","total":total,"offset":offset,"next_offset":offset+len(rows) if offset+len(rows)<total else None,"instances":rows,
            "identity_scope":"persistent_id is Blender dependency graph instance path, not permanent across graph changes"}

def pointcloud_page(obj,stage,offset,limit,snapshot_id):
    _page(offset,limit)
    if stage not in ("source","evaluated"):raise ValueError("invalid stage")
    geometry=None
    if stage=="evaluated":
        target=obj.evaluated_get(bpy.context.evaluated_depsgraph_get());geometry=target.evaluated_geometry();data=geometry.pointcloud
    else:
        if obj.type!="POINTCLOUD":raise ValueError("source object is not a point cloud")
        target=obj;data=obj.data
    if data is None:raise ValueError("point cloud unavailable")
    items=[];total=len(data.points)
    for i in range(offset,min(offset+limit,total)):
        p=data.points[i]
        items.append({"index":i,"element_id":f"{snapshot_id}:{obj.session_uid}:{stage}:pointcloud:{i}",
                      "position_local":_vec(p.co),"position_world":_world(target.matrix_world,p.co),"radius":_finite(p.radius)})
    return {"snapshot_id":snapshot_id,"object_uid":obj.session_uid,"stage":stage,"total":total,"offset":offset,
            "next_offset":offset+len(items) if offset+len(items)<total else None,"points":items}

def particle_summary(obj,system_name,snapshot_id,limit=64,max_speed_world=None):
    """Compact actual evaluated distribution; explicit threshold, no aesthetic guess."""
    _page(0,limit)
    if max_speed_world is not None and (type(max_speed_world) not in (int,float) or not math.isfinite(max_speed_world) or max_speed_world<0):
        raise ValueError("invalid maximum speed")
    ev=obj.evaluated_get(bpy.context.evaluated_depsgraph_get())
    if not isinstance(system_name,str):raise ValueError("system name required")
    ps=ev.particle_systems.get(system_name)
    if ps is None:raise ValueError("particle system not found")
    if len(ps.particles)>1_000_000:raise ValueError("particle scan budget exceeded")
    states={};alive=0;bad=0;fast=0;issues=[];lo=[float("inf")]*3;hi=[float("-inf")]*3
    min_speed=float("inf");max_speed=0.;sum_speed=0.;valid=0
    for i,p in enumerate(ps.particles):
        state=p.alive_state;states[state]=states.get(state,0)+1
        if state!="ALIVE":continue
        alive+=1
        loc=list(p.location);vel=list(p.velocity);speed=math.hypot(*vel)
        kind=None
        if not all(math.isfinite(x) for x in loc+vel) or not math.isfinite(speed):bad+=1;kind="nonfinite"
        else:
            valid+=1;sum_speed+=speed;min_speed=min(min_speed,speed);max_speed=max(max_speed,speed)
            for k in range(3):lo[k]=min(lo[k],loc[k]);hi[k]=max(hi[k],loc[k])
            if max_speed_world is not None and speed>max_speed_world:fast+=1;kind="above_speed_threshold"
        if kind is not None and len(issues)<limit:
            issues.append({"index":i,"element_id":f"{snapshot_id}:{obj.session_uid}:evaluated:particle:{ps.name}:{i}",
                           "kind":kind,"location_world":_vec(loc),"speed_world":_finite(speed)})
    return {"snapshot_id":snapshot_id,"object_uid":obj.session_uid,"system":system_name,"frame":bpy.context.scene.frame_current,
            "particle_count":len(ps.particles),"states":states,"alive_count":alive,"valid_alive_count":valid,
            "bounds_world":[lo,hi] if valid else None,"speed":{"min":min_speed if valid else None,"max":max_speed if valid else None,"mean":sum_speed/valid if valid else None},
            "max_speed_world_threshold":max_speed_world,"nonfinite_alive_count":bad,"above_threshold_count":fast,"issues":issues,
            "coverage":"evaluated particle state at current frame; thresholds are caller-defined, not proof of simulation correctness"}
