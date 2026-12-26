"""Link numerical defects to camera-space pixels and evaluated visibility."""
import bpy,math
from mathutils import Vector
from bpy_extras.object_utils import world_to_camera_view
from .mesh import _vec

def project_points(world_points,snapshot_id,camera_name=None,epsilon=1e-5):
    if not isinstance(world_points,list) or not 1<=len(world_points)<=128:raise ValueError("1..128 world points required")
    if type(epsilon) not in (int,float) or not math.isfinite(epsilon) or epsilon<=0:raise ValueError("positive epsilon required")
    scene=bpy.context.scene
    camera=scene.camera if camera_name is None else scene.objects.get(camera_name)
    if camera is None or camera.type!="CAMERA" or camera.data.type not in ("PERSP","ORTHO"):
        raise ValueError("perspective/orthographic camera required")
    dg=bpy.context.evaluated_depsgraph_get();cam=camera.evaluated_get(dg)
    width=int(scene.render.resolution_x*scene.render.resolution_percentage/100)
    height=int(scene.render.resolution_y*scene.render.resolution_percentage/100)
    rows=[]
    for i,coords in enumerate(world_points):
        if not isinstance(coords,list) or len(coords)!=3 or any(type(v) not in (int,float) or not math.isfinite(v) for v in coords):
            raise ValueError("finite world xyz required")
        p=Vector(coords);ndc=world_to_camera_view(scene,cam,p)
        in_frame=0<=ndc.x<=1 and 0<=ndc.y<=1 and cam.data.clip_start<=ndc.z<=cam.data.clip_end
        origin=cam.matrix_world.translation.copy()
        if cam.data.type=="ORTHO":
            direction=cam.matrix_world.to_quaternion() @ Vector((0,0,-1))
            depth=(p-origin).dot(direction);origin=p-direction*depth
        delta=p-origin;dist=delta.length
        occluded=None;blocker=None
        if in_frame and dist>epsilon:
            direction=delta.normalized()
            hit,loc,normal,index,obj,_=scene.ray_cast(dg,origin,direction,distance=max(0.0,dist-epsilon))
            occluded=bool(hit)
            if hit:
                original=obj.original if obj else None
                blocker={"object_name":original.name if original else None,"object_uid":original.session_uid if original else None,
                         "ray_cast_face_index":index,"position_world":_vec(loc),"distance_world":float((loc-origin).length)}
        rows.append({"query_index":i,"world":coords,"ndc":_vec(ndc),"pixel_full_frame_top_left":[float(ndc.x*width),float((1-ndc.y)*height)],
                     "in_frame":in_frame,"occluded_before_point":occluded,"blocker":blocker})
    return {"snapshot_id":snapshot_id,"camera_uid":camera.session_uid,"camera_name":camera.name,"resolution":[width,height],
            "pixel_coordinates":"full frame, continuous coordinates from top-left; not cropped render",
            "ray_visibility":"evaluated geometric occlusion; ignores shader opacity/transmission and does not guarantee render visibility",
            "points":rows}
"""Pixel-to-scene geometric ray queries in the same full-frame camera coordinates."""
def raycast_pixels(pixel_xy,snapshot_id,camera_name=None):
    if not isinstance(pixel_xy,list) or not 1<=len(pixel_xy)<=128:raise ValueError("1..128 pixel coordinates required")
    scene=bpy.context.scene
    camera=scene.camera if camera_name is None else scene.objects.get(camera_name)
    if camera is None or camera.type!="CAMERA" or camera.data.type not in ("PERSP","ORTHO"):
        raise ValueError("perspective/orthographic camera required")
    dg=bpy.context.evaluated_depsgraph_get();cam=camera.evaluated_get(dg)
    width=int(scene.render.resolution_x*scene.render.resolution_percentage/100)
    height=int(scene.render.resolution_y*scene.render.resolution_percentage/100)
    # view_frame is the actual camera-framing rectangle in local camera coordinates.
    corners=cam.data.view_frame(scene=scene)
    lo=[min(p[i] for p in corners) for i in range(3)]
    hi=[max(p[i] for p in corners) for i in range(3)]
    matrix=cam.matrix_world.normalized();rot=matrix.to_3x3()
    results=[]
    for i,xy in enumerate(pixel_xy):
        if not isinstance(xy,list) or len(xy)!=2 or any(type(v) not in (int,float) or not math.isfinite(v) for v in xy):
            raise ValueError("pixel coordinate must be finite x/y")
        x,y=xy
        if not (0<=x<width and 0<=y<height):raise ValueError("pixel outside full frame")
        local=Vector((lo[0]+x/width*(hi[0]-lo[0]),lo[1]+(1-y/height)*(hi[1]-lo[1]),lo[2]))
        if cam.data.type=="PERSP":
            ld=local.normalized();origin=matrix.translation;direction=(rot@ld).normalized();cos=-ld.z
            if cos<=0:raise ValueError("invalid perspective ray")
            start=cam.data.clip_start/cos;end=cam.data.clip_end/cos
        else:
            origin=matrix@Vector((local.x,local.y,0));direction=(rot@Vector((0,0,-1))).normalized()
            start=cam.data.clip_start;end=cam.data.clip_end
        ray_origin=origin+direction*start
        hit,loc,normal,index,obj,_=scene.ray_cast(dg,ray_origin,direction,distance=end-start)
        r={"pixel_full_frame_top_left":xy,"query_index":i,"hit":bool(hit),"object_uid":None,"object_name":None,
           "position_world":None,"normal_world":None,"ray_cast_face_index":None,"distance_world":None}
        if hit:
            ref=obj.original if obj else None
            r.update(object_uid=ref.session_uid if ref else None,object_name=ref.name if ref else None,
                     position_world=_vec(loc),normal_world=_vec(normal),ray_cast_face_index=index,
                     distance_world=float((loc-origin).length))
        results.append(r)
    return {"snapshot_id":snapshot_id,"camera_uid":camera.session_uid,"resolution":[width,height],"hits":results,
            "pixel_coordinates":"full frame continuous top-left; use x+0.5,y+0.5 for pixel center",
            "coverage":"first geometric ray hit, not rendered visibility; ray_cast face index is Blender's reported index and is not assumed to be evaluated face ID"}


def visibility_grid(snapshot_id,camera_name=None,columns=24,rows=24):
    """Sample geometric first-hit object IDs over full-frame cell centers.
    Not render segmentation: opacity, transmission, volumes and antialiasing are ignored.
    """
    if any(type(n) is not int or not 1<=n<=64 for n in (columns,rows)) or columns*rows>4096:
        raise ValueError("grid budget exceeded (64 x 64 max)")
    scene=bpy.context.scene
    camera=scene.camera if camera_name is None else scene.objects.get(camera_name)
    if camera is None or camera.type!="CAMERA":raise ValueError("camera required")
    width=int(scene.render.resolution_x*scene.render.resolution_percentage/100)
    height=int(scene.render.resolution_y*scene.render.resolution_percentage/100)
    if width<=0 or height<=0:raise ValueError("invalid render dimensions")
    pixels=[[(x+.5)*width/columns,(y+.5)*height/rows] for y in range(rows) for x in range(columns)]
    hits=[]
    for i in range(0,len(pixels),128):
        result=raycast_pixels(pixels[i:i+128],snapshot_id,camera_name)
        hits.extend(result["hits"])
    # Integer index table makes the mask compact and maps directly to scoped UIDs.
    keys=sorted({(h["object_uid"],h["object_name"]) for h in hits if h["hit"] and h["object_uid"] is not None})
    table={key:i+1 for i,key in enumerate(keys)}
    ids=[table.get((h["object_uid"],h["object_name"]),0) if h["hit"] else 0 for h in hits]
    counts={}
    for i in ids:counts[i]=counts.get(i,0)+1
    total=columns*rows
    return {"snapshot_id":snapshot_id,"camera_uid":camera.session_uid,"resolution":[width,height],"grid":[columns,rows],
            "object_table":[{"label":table[k],"object_uid":k[0],"object_name":k[1],"sample_count":counts[table[k]],"fraction":counts[table[k]]/total} for k in keys],
            "labels":[ids[y*columns:(y+1)*columns] for y in range(rows)],
            "background_count":counts.get(0,0),"background_fraction":counts.get(0,0)/total,
            "coverage":"uniform samples at cell centers, geometric first-hit only, approximate image region coverage; not rendered visibility or exact pixel segmentation"}
