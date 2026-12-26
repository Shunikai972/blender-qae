"""Read-only, bounded official Blender perception package for AETHER.

A snapshot UUID identifies one capture batch. Blender session_uid identifies an
object only within the running Blender session; element indices are meaningful
only inside the snapshot and source/evaluated domain. No stable element identity
across topology changes is implied. No scene mutations or arbitrary execution.
"""
from __future__ import annotations
import math
import json
import uuid
import bpy

SCHEMA_VERSION = "aether.blender.perception.v1"
SESSION_ID = str(uuid.uuid4())

def _finite(v):
    return float(v) if math.isfinite(float(v)) else None

def _page_int(value, name, maximum=None):
    if type(value) is not int or value < 0 or (maximum is not None and value > maximum):
        raise ValueError(f"{name} must be a nonnegative integer within the supported range")
    return value

def _object(request):
    uid, name = request.get("object_uid"), request.get("object_name")
    if uid is not None and type(uid) is not int:
        raise ValueError("object_uid must be integer")
    if name is not None and (not isinstance(name,str) or not name):
        raise ValueError("object_name must be a nonempty string")
    if uid is None and name is None:
        raise ValueError("object_uid or exact object_name is required")
    found = [o for o in bpy.context.scene.objects if (uid is None or o.session_uid == uid) and (name is None or o.name == name)]
    if len(found) != 1:
        raise ValueError("object not uniquely found in current scene/session")
    return found[0]

def scene_page(snapshot_id, offset=0, limit=64):
    offset = _page_int(offset, "offset")
    limit = _page_int(limit, "limit",256)
    if limit == 0:
        raise ValueError("limit must be positive")
    objects = sorted(bpy.context.scene.objects,key=lambda o:o.session_uid)
    rows=[]
    for o in objects[offset:offset+limit]:
        rows.append({"object_uid":o.session_uid,"name":o.name,"type":o.type,
                     "parent_uid":o.parent.session_uid if o.parent else None,
                     "data_uid":getattr(o.data,"session_uid",None),
                     "matrix_world":[[_finite(v) for v in r] for r in o.matrix_world],
                     "modifier_stack":[{"index":i,"name":m.name,"type":m.type,"show_viewport":bool(m.show_viewport),"show_render":bool(m.show_render)} for i,m in enumerate(o.modifiers)][:128],
                     "modifier_count":len(o.modifiers)})
    return {"snapshot_id":snapshot_id,"total":len(objects),"offset":offset,
            "next_offset":offset+len(rows) if offset+len(rows)<len(objects) else None,"objects":rows}

def capture(requests):
    """Run a bounded read-only batch on the main Blender thread, same snapshot."""
    if not isinstance(requests,list) or not 1<=len(requests)<=64:
        raise ValueError("request batch must have 1..64 entries")
    if any(not isinstance(r,dict) for r in requests):
        raise ValueError("request entries must be objects")
    if bpy.context.mode=="OBJECT":
        bpy.context.view_layer.update()
    snapshot_id=str(uuid.uuid4())
    results=[]
    response_bytes=0
    for r in requests:
        method=r.get("method")
        try:
            if method=="perception.methods":
                from .schema import describe
                data=describe(r.get("name"),r.get("offset",0),r.get("limit",64))
            elif method=="scene.list":
                data=scene_page(snapshot_id,r.get("offset",0),r.get("limit",64))
            elif method=="scene.bounds":
                from .scene_spatial import scene_bounds
                data=scene_bounds(snapshot_id,r.get("offset",0),r.get("limit",64))
            elif method=="scene.nearby":
                from .scene_spatial import nearby
                data=nearby(_object(r),snapshot_id,r.get("radius_world",1.0),r.get("limit",64),r.get("visible_only",False))
            elif method=="mesh.page":
                from .mesh import mesh_page
                data=mesh_page(_object(r),r.get("stage","source"),r.get("domain","face"),r.get("offset",0),r.get("limit",64),snapshot_id,r.get("include_topology_signature",False))
            elif method=="curves.page":
                from .curves import curve_page
                data=curve_page(_object(r),r.get("stage","source"),r.get("offset",0),r.get("limit",16),snapshot_id,r.get("point_offset",0),r.get("point_limit",64),r.get("include_signature",False))
            elif method=="curves.attachment":
                from .attachment import attachment_page
                data=attachment_page(_object(r),r.get("stage","source"),r.get("offset",0),r.get("limit",16),snapshot_id,r.get("max_distance_world",0.001))
            elif method=="mesh.attributes":
                from .attributes import mesh_attribute_page
                data=mesh_attribute_page(_object(r),r.get("stage","source"),r.get("attribute"),r.get("offset",0),r.get("limit",64),snapshot_id)
            elif method=="mesh.weights":
                from .attributes import vertex_weights_page
                data=vertex_weights_page(_object(r),r.get("offset",0),r.get("limit",64),snapshot_id)
            elif method=="rig.page":
                from .rig import armature_page
                data=armature_page(_object(r),r.get("stage","evaluated"),r.get("offset",0),r.get("limit",64),snapshot_id)
            elif method=="mesh.nearest":
                from .spatial import nearest_surface
                data=nearest_surface(_object(r),r.get("stage","evaluated"),r.get("world_points"),snapshot_id)
            elif method=="mesh.neighborhood":
                from .neighborhood import face_neighborhood
                data=face_neighborhood(_object(r),r.get("stage","source"),r.get("face_index"),r.get("offset",0),r.get("limit",64),snapshot_id)
            elif method=="mesh.shape_keys":
                from .shapes import shape_key_page
                data=shape_key_page(_object(r),r.get("key_name"),r.get("offset",0),r.get("limit",64),snapshot_id)
            elif method=="material.image_samples":
                from .images import image_samples
                data=image_samples(_object(r),r.get("slot",0),r.get("node_name"),r.get("pixel_xy"),snapshot_id)
            elif method=="geometry_nodes.page":
                from .gn import geometry_nodes_page
                data=geometry_nodes_page(_object(r),r.get("modifier_name"),r.get("offset",0),r.get("limit",64),snapshot_id)
            elif method=="material.trace":
                from .material_trace import material_trace
                data=material_trace(_object(r),r.get("slot",0),r.get("node_name"),r.get("socket_identifier"),snapshot_id,r.get("max_depth",8))
            elif method=="particles.page":
                from .particles import particle_page
                data=particle_page(_object(r),r.get("system_name"),r.get("offset",0),r.get("limit",64),snapshot_id)
            elif method=="instances.page":
                from .particles import instance_page
                data=instance_page(r.get("offset",0),r.get("limit",64),snapshot_id,r.get("parent_uid"))
            elif method=="pointcloud.page":
                from .particles import pointcloud_page
                data=pointcloud_page(_object(r),r.get("stage","evaluated"),r.get("offset",0),r.get("limit",64),snapshot_id)
            elif method=="camera.project":
                from .projection import project_points
                data=project_points(r.get("world_points"),snapshot_id,r.get("camera_name"),r.get("epsilon",1e-5))
            elif method=="camera.visibility_grid":
                from .projection import visibility_grid
                data=visibility_grid(snapshot_id,r.get("camera_name"),r.get("columns",24),r.get("rows",24))
            elif method=="camera.raycast_pixels":
                from .projection import raycast_pixels
                data=raycast_pixels(r.get("pixel_xy"),snapshot_id,r.get("camera_name"))
            elif method=="mesh.uv_overlaps":
                from .uv_overlap import uv_overlaps
                data=uv_overlaps(_object(r),r.get("stage","source"),r.get("layer_name"),snapshot_id,r.get("limit",64),r.get("area_epsilon",1e-10))
            elif method=="mesh.topology_report":
                from .topology_report import topology_report
                data=topology_report(_object(r),r.get("stage","evaluated"),snapshot_id,r.get("expect_closed",False),r.get("edge_epsilon",1e-8),r.get("area_epsilon",1e-12),r.get("offset",0),r.get("limit",64))
            elif method=="mesh.qa":
                from .qa import mesh_qa
                data=mesh_qa(_object(r),r.get("stage","evaluated"),snapshot_id,r.get("profile","generic"),r.get("checks"),r.get("limit",32),r.get("edge_epsilon",1e-8),r.get("area_epsilon",1e-12),r.get("uv_area_epsilon",1e-10))
            elif method=="mesh.edge_profile":
                from .surface_profile import edge_profile
                data=edge_profile(_object(r),r.get("stage","evaluated"),snapshot_id,r.get("min_angle_degrees",45.0),r.get("offset",0),r.get("limit",64))
            elif method=="mesh.self_intersections":
                from .self_intersection import self_intersections
                data=self_intersections(_object(r),r.get("stage","evaluated"),snapshot_id,r.get("limit",64))
            elif method=="mesh.texture_corners":
                from .texture_corners import texture_corners
                data=texture_corners(_object(r),r.get("face_index"),r.get("node_name"),snapshot_id,r.get("limit",64))
            elif method=="mesh.components":
                from .components import component_page
                data=component_page(_object(r),r.get("stage","source"),r.get("offset",0),r.get("limit",64),snapshot_id,r.get("component_id"))
            elif method=="material.socket_state":
                from .material_repair import socket_state
                data=socket_state(_object(r),r.get("slot",0),r.get("node_name"),r.get("socket_identifier"),snapshot_id)
            elif method=="material.image_state":
                from .image_repair import image_state
                data=image_state(_object(r),r.get("slot",0),r.get("node_name"),snapshot_id)
            elif method=="mesh.shape_state":
                from .shape_repair import state
                data=state(_object(r),r.get("key_name"),snapshot_id)
            elif method=="particles.summary":
                from .particles import particle_summary
                data=particle_summary(_object(r),r.get("system_name"),snapshot_id,r.get("limit",64),r.get("max_speed_world"))
            elif method=="particles.settings_state":
                from .particle_repair import settings_state
                data=settings_state(_object(r),r.get("system_name"),snapshot_id)
            elif method=="mesh.material_audit":
                from .material_audit import material_audit
                data=material_audit(_object(r),r.get("stage","source"),snapshot_id,r.get("limit",64))
            elif method=="material.page":
                from .materials import material_page
                data=material_page(_object(r),r.get("slot",0),r.get("offset",0),r.get("limit",64),snapshot_id)
            else:
                raise ValueError("unsupported method; no arbitrary Python execution")
            if isinstance(data,dict): data["session_id"]=SESSION_ID
            size=len(json.dumps(data,allow_nan=False,ensure_ascii=False).encode("utf-8"))
            if size > 1_048_576 or response_bytes+size > 4_194_304:
                raise ValueError("response budget exceeded; request a smaller page")
            response_bytes+=size
            results.append({"method":method,"ok":True,"data":data})
        except (ValueError,TypeError,RuntimeError,AttributeError,IndexError) as exc:
            results.append({"method":method,"ok":False,"error":str(exc)})
    sc=bpy.context.scene
    return {"schema":SCHEMA_VERSION,"backend":"blender_official","blender_version":bpy.app.version_string,
            "build_hash":bpy.app.build_hash.decode("utf8","replace"),"snapshot_id":snapshot_id,
            "session_id":SESSION_ID,"frame":sc.frame_current+sc.frame_subframe,"units":{"system":sc.unit_settings.system,"scale_length":sc.unit_settings.scale_length},
            "identity_scope":"session_uid + snapshot_id; indices not stable across geometry edits",
            "results":results}
