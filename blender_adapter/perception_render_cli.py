"""Bounded visual review inside a disposable official Blender subprocess.
No save of the input .blend. The camera, lighting and render settings only exist
in the worker. PNG and structured camera/projection evidence are written locally.
"""
import bpy,json,math,sys,uuid,hashlib
from array import array
from pathlib import Path
from mathutils import Vector
sys.path.insert(0,str(Path(__file__).resolve().parent))
from aether_perception.projection import project_points,visibility_grid
from aether_perception.scene_spatial import _bounds
import perception_shader_probe as shader_probe

_VIEWS={"front":(0,-1,0),"back":(0,1,0),"left":(-1,0,0),"right":(1,0,0),"top":(0,0,1),"bottom":(0,0,-1),"threequarter":(1,-2,1)}

_SURFACE_PASSES=(
    ("Depth","Depth","FLOAT","use_pass_z","depth_world",1),
    ("Position","Position","VECTOR","use_pass_position","position_world",3),
    ("Normal","Normal","VECTOR","use_pass_normal","shading_normal_world",3),
    ("UV","UV","VECTOR","use_pass_uv","uv_render",2),
    ("Diffuse","Diffuse Color","RGBA","use_pass_diffuse_color","diffuse_color_linear",3),
    ("Glossy","Glossy Color","RGBA","use_pass_glossy_color","glossy_color_linear",3),
)

def _surface_files(png_path):
    return [Path(png_path).parent/f"surface{name}.exr" for name,*_ in _SURFACE_PASSES]

def _read_surface_samples(png_path,width,height,mask_report):
    rows=[dict(x) for x in mask_report["sampled_pixels"]]
    for row in rows:
        row.update({key:None for _,_,_,_,key,_ in _SURFACE_PASSES})
    evidence=[]
    for path,(_,_,_,_,key,channels) in zip(_surface_files(png_path),_SURFACE_PASSES):
        if not path.is_file() or path.stat().st_size>32*1024*1024:raise RuntimeError("surface pass missing or oversized")
        with path.open("rb") as f:sha=hashlib.file_digest(f,"sha256").hexdigest()
        image=bpy.data.images.load(str(path),check_existing=False)
        try:
            if list(image.size)!=[width,height] or not image.is_float or image.channels!=4:raise RuntimeError("surface pass layout mismatch")
            data=array("f",[0.0])*(width*height*4);image.pixels.foreach_get(data)
            for row in rows:
                if not row["selected_object_at_pixel"]:continue
                x,y=row["pixel_top_left"];i=4*((height-1-y)*width+x);values=list(data[i:i+channels])
                if all(math.isfinite(v) for v in values):row[key]=values[0] if channels==1 else values
            evidence.append({"pass":key,"sha256":sha,"color_space":image.colorspace_settings.name})
        finally:bpy.data.images.remove(image)
    return {"samples":rows,"pass_evidence":evidence,
            "coverage":"32-bit Cycles render passes at requested integer pixels, gated by binary target index. Passes may differ in antialiasing and edge sampling. UV is active render UV; diffuse/glossy colors are pass components, not direct node socket values. No source-face ID or exact material assignment inferred."}

def _link_surface_candidates(obj,report,snapshot_id,extent):
    """Associate rendered position with a nearest evaluated geometry candidate, not an ID pass."""
    for row in report["samples"]:row["nearest_mesh_face_candidate"]=None
    if obj.type!="MESH" or obj.mode!="OBJECT":
        report["mesh_association"]={"available":False,"reason":"mesh object in Object mode required"};return
    from mathutils.bvhtree import BVHTree
    dg=bpy.context.evaluated_depsgraph_get();ev=obj.evaluated_get(dg);mesh=ev.to_mesh()
    try:
        if mesh is None or not len(mesh.polygons):
            report["mesh_association"]={"available":False,"reason":"evaluated mesh empty"};return
        if len(mesh.vertices)>300000 or len(mesh.polygons)>300000 or len(mesh.loops)>1000000:
            report["mesh_association"]={"available":False,"reason":"evaluated mesh exceeds BVH budget"};return
        source_order_match=(len(obj.modifiers)==0 and len(mesh.vertices)==len(obj.data.vertices) and len(mesh.polygons)==len(obj.data.polygons) and all(tuple(a.vertices)==tuple(b.vertices) for a,b in zip(mesh.polygons,obj.data.polygons)))
        vertices=[ev.matrix_world@v.co for v in mesh.vertices];polys=[tuple(p.vertices) for p in mesh.polygons]
        bvh=BVHTree.FromPolygons(vertices,polys);tol=max(extent*1e-5,1e-6)
        for row in report["samples"]:
            if row["position_world"] is None:continue
            point=Vector(row["position_world"]);loc,normal,index,distance=bvh.find_nearest(point)
            if index is None or distance is None or not math.isfinite(distance):continue
            face=mesh.polygons[index];slot=face.material_index;ids=polys[index];angle=None
            if row["shading_normal_world"] is not None:
                sn=Vector(row["shading_normal_world"])
                if sn.length>1e-8 and normal.length>1e-8:angle=math.degrees(math.acos(max(-1,min(1,sn.normalized().dot(normal.normalized())))))
            row["nearest_mesh_face_candidate"]={"evaluated_face_index":index,"element_id":f"{snapshot_id}:{obj.session_uid}:evaluated:face:{index}",
                "position_world":list(loc),"distance_world":float(distance),"within_near_surface_tolerance":distance<=tol,
                "geometric_normal_world":list(normal),"shading_geometric_angle_degrees":angle,
                "vertex_count":len(ids),"vertex_indices":list(ids[:256]),"vertex_indices_truncated":len(ids)>256,
                "material_slot_index":slot,"material_name":mesh.materials[slot].name if slot<len(mesh.materials) and mesh.materials[slot] else None,
                "source_face_candidate_index":index if source_order_match and distance<=tol else None}
        report["mesh_association"]={"available":True,"snapshot_id":snapshot_id,"object_uid":obj.session_uid,"stage":"evaluated_viewport_depsgraph",
             "near_surface_tolerance_world":tol,"source_order_matches_without_modifiers":source_order_match,
             "coverage":"nearest face candidate to rendered world position; not a face-ID pass, not guaranteed unique; render-time displacement, render-only modifiers and instances can disagree. Source candidate only when no modifiers and ordered polygon vertices match."}
    finally:ev.to_mesh_clear()

def _link_curve_candidates(obj,report,snapshot_id,extent):
    """Nearest evaluated control polyline segment, not a per-strand render ID."""
    if obj.type!="CURVES":return
    for row in report["samples"]:row["nearest_curve_segment_candidate"]=None
    if obj.mode!="OBJECT":report["curve_association"]={"available":False,"reason":"Object mode required"};return
    ev=obj.evaluated_get(bpy.context.evaluated_depsgraph_get());geometry=ev.evaluated_geometry();data=geometry.curves
    if data is None:report["curve_association"]={"available":False,"reason":"evaluated curves component missing"};return
    points,curves=data.points,data.curves;valid=[r for r in report["samples"] if r["position_world"] is not None]
    if len(points)>100000 or len(curves)>50000 or max(1,len(valid))*len(points)>1000000:
        report["curve_association"]={"available":False,"reason":"nearest segment query budget exceeded"};return
    source=obj.data;source_order_match=(len(obj.modifiers)==0 and len(points)==len(source.points) and len(curves)==len(source.curves) and all(a.first_point_index==b.first_point_index and a.points_length==b.points_length for a,b in zip(curves,source.curves)))
    mat=ev.matrix_world;basis=mat.to_3x3();axes=[basis.col[i].copy() for i in range(3)];lengths=[a.length for a in axes];scale=lengths[0]
    uniform=scale>1e-10 and max(lengths)-min(lengths)<=scale*1e-6 and all(abs(axes[i].normalized().dot(axes[j].normalized()))<=1e-6 for i in range(3) for j in range(i))
    world=[mat@p.position for p in points];tol=max(extent*1e-5,1e-6)
    segments=[]
    for ci,curve in enumerate(curves):
        start,n=curve.first_point_index,curve.points_length
        if start<0 or n<0 or start+n>len(points):raise RuntimeError("invalid evaluated curve point range")
        for pi in range(start,start+n-1):
            a,b=world[pi],world[pi+1];delta=b-a;denom=delta.length_squared
            if denom<=1e-20:continue
            segments.append((ci,pi,a,delta,denom))
    if not segments:report["curve_association"]={"available":False,"reason":"no nondegenerate control segments"};return
    for row in valid:
        p=Vector(row["position_world"]);best_by_curve={}
        for ci,pi,a,d,denom in segments:
            t=max(0.0,min(1.0,(p-a).dot(d)/denom));near=a+t*d;dist=(p-near).length_squared
            if math.isfinite(dist) and (ci not in best_by_curve or dist<best_by_curve[ci][0]):best_by_curve[ci]=(dist,pi,t,near)
        ranked=sorted(best_by_curve.items(),key=lambda x:x[1][0]);
        if not ranked:continue
        ci,(squared,pi,t,near)=ranked[0];distance=math.sqrt(squared);second=math.sqrt(ranked[1][1][0]) if len(ranked)>1 else None
        radius=(1-t)*points[pi].radius+t*points[pi+1].radius
        if not math.isfinite(radius):radius=None
        world_radius=float(radius*scale) if radius is not None and uniform else None
        ambiguous=second is not None and second-distance<=tol
        row["nearest_curve_segment_candidate"]={"evaluated_curve_index":ci,"curve_scope_id":f"{snapshot_id}:{obj.session_uid}:evaluated:curve:{ci}",
            "global_point_indices":[pi,pi+1],"point_scope_ids":[f"{snapshot_id}:{obj.session_uid}:evaluated:point:{i}" for i in (pi,pi+1)],"segment_t":float(t),
            "centerline_world":list(near),"distance_to_centerline_world":distance,"interpolated_radius_local":radius,"radius_world_if_uniform":world_radius,
            "second_strand_distance_world":second,"ambiguous_nearest_strand":ambiguous,
            "within_radius_plus_tolerance":distance<=world_radius+tol if world_radius is not None else None,
            "source_curve_candidate_index":ci if source_order_match and not ambiguous and world_radius is not None and distance<=world_radius+tol else None}
    report["curve_association"]={"available":True,"snapshot_id":snapshot_id,"object_uid":obj.session_uid,"stage":"evaluated_viewport_curves","segments":len(segments),
        "near_tie_tolerance_world":tol,"source_order_matches_without_modifiers":source_order_match,
        "coverage":"nearest evaluated control polyline segment to rendered position; not strand ID pass; spline interpolation, varying radius, overlapping hair, render-only geometry and instances can disagree. World radius provided only for uniform orthogonal transform; source candidate requires no modifiers and matched control ranges."}

def _configure_target_mask(scene,obj,png_path,surface_pixels=None,shader_probes=None):
    """Real Cycles Object Index pass, binary target membership, not alpha matte."""
    layer=bpy.context.view_layer
    # Set every object in the scene (including potentially hidden sources) to zero,
    # then assign one to the exact selected object. Linked/read-only data fails closed.
    for other in bpy.data.objects:
        value=1 if other==obj else 0
        if other.pass_index!=value:other.pass_index=value
        if other.pass_index!=value:raise RuntimeError("could not isolate target object index")
    layer.use_pass_object_index=True
    if surface_pixels:
        for _,_,_,attr,_,_ in _SURFACE_PASSES:setattr(layer,attr,True)
        if any(p.exists() or p.is_symlink() for p in _surface_files(png_path)):raise ValueError("surface pass output already exists")
    plans=shader_probe.prepare(layer,obj,shader_probes,png_path) if shader_probes else None
    # A new group replaces the disposable scene's original compositor. No original
    # scene output nodes are executed; only this explicit beauty + mask output.
    group=bpy.data.node_groups.new("AETHER target mask","CompositorNodeTree")
    scene.compositing_node_group=group
    rl=group.nodes.new("CompositorNodeRLayers");rl.layer=layer.name
    idmask=group.nodes.new("CompositorNodeIDMask")
    idmask.inputs["Index"].default_value=1;idmask.inputs["Anti-Alias"].default_value=False
    group.links.new(rl.outputs["Object Index"],idmask.inputs["ID value"])
    group.interface.new_socket(name="Image",in_out="OUTPUT",socket_type="NodeSocketColor")
    output=group.nodes.new("NodeGroupOutput");group.links.new(rl.outputs["Image"],output.inputs["Image"])
    f=group.nodes.new("CompositorNodeOutputFile");f.directory=str(Path(png_path).parent.resolve());f.file_name="object-mask"
    f.format.media_type="IMAGE";f.format.file_format="PNG";f.format.color_mode="BW";f.format.color_depth="8";f.save_as_render=False
    f.file_output_items.new("FLOAT","target");group.links.new(idmask.outputs["Alpha"],f.inputs["target"])
    if surface_pixels:
        surface=group.nodes.new("CompositorNodeOutputFile");surface.directory=str(Path(png_path).parent.resolve());surface.file_name="surface"
        surface.format.media_type="IMAGE";surface.format.file_format="OPEN_EXR";surface.format.color_mode="RGB";surface.format.color_depth="32";surface.save_as_render=False
        for name,socket,typ,_,_,_ in _SURFACE_PASSES:
            surface.file_output_items.new(typ,name);group.links.new(rl.outputs[socket],surface.inputs[name])
        if plans:shader_probe.wire(group,rl,surface,plans)
    scene.render.use_compositing=True;scene.render.use_multiview=False
    mask=Path(png_path).parent/"object-masktarget.png"
    if mask.exists():raise ValueError("mask output already exists")
    return mask,layer,plans


def _read_target_mask(path,width,height,layer,projection,surface_pixels=None):
    if not path.is_file() or path.stat().st_size>8*1024*1024:raise RuntimeError("target mask missing or oversized")
    image=bpy.data.images.load(str(path),check_existing=False)
    try:
        if list(image.size)!=[width,height]:raise RuntimeError("mask resolution mismatch")
        data=array("f",[0.0])*(width*height*4);image.pixels.foreach_get(data)
        n=0;x0=width;x1=-1;y0=height;y1=-1
        for i,v in enumerate(data[::4]):
            if not math.isfinite(v) or min(abs(v),abs(v-1.0))>1e-5:raise RuntimeError("expected binary object-index mask")
            if v>.5:
                x=i%width;y=height-1-i//width;n+=1;x0=min(x0,x);x1=max(x1,x);y0=min(y0,y);y1=max(y1,y)
        membership=[]
        if projection:
            for point in projection["points"]:
                x,y=point["pixel_full_frame_top_left"]
                inside=point["in_frame"] and 0<=x<width and 0<=y<height
                ix,iy=(math.floor(x),math.floor(y)) if inside else (None,None)
                membership.append({"query_index":point["query_index"],"pixel_top_left":[ix,iy] if inside else None,
                                   "selected_object_at_pixel":bool(data[4*((height-1-iy)*width+ix)]>.5) if inside else None,
                                   "point_geometrically_occluded":point["occluded_before_point"]})
        with path.open("rb") as f:sha=hashlib.file_digest(f,"sha256").hexdigest()
        return {"sha256":sha,"projected_point_membership":membership,"sampled_pixels":[{"pixel_top_left":[x,y],"selected_object_at_pixel":bool(data[4*((height-1-y)*width+x)]>.5)} for x,y in (surface_pixels or [])],"pixels":n,"fraction":n/(width*height),"resolution":[width,height],
                "bounding_box_pixels_inclusive_top_left":[x0,y0,x1,y1] if n else None,
                "alpha_threshold":layer.pass_alpha_threshold,"view_layer":layer.name,
                "coverage":"Cycles Object Index pass, binary selected-object membership, anti-aliasing off; not an alpha matte, material ID, or mesh-face mapping; instances sharing selected source identity may be included"}
    finally:bpy.data.images.remove(image)


def render_review(spec,png_path):
    if not isinstance(spec,dict):raise ValueError("review spec must be object")
    if set(spec)-{"object_name","width","height","view","engine","samples","studio","focus_world","extent_world","world_points","visibility_grid","target_mask","surface_pixels","shader_probes"}:
        raise ValueError("unsupported review option")
    name=spec.get("object_name")
    if not isinstance(name,str) or not name:raise ValueError("object_name required")
    scene=bpy.context.scene
    obj=scene.objects.get(name)
    if obj is None or obj.type not in ("MESH","CURVES","CURVE","POINTCLOUD","SURFACE","FONT","META"):
        raise ValueError("review target geometry unavailable")
    width=spec.get("width",512);height=spec.get("height",512);samples=spec.get("samples",8)
    if any(type(v) is not int for v in (width,height,samples)) or not 64<=width<=1024 or not 64<=height<=1024 or not 1<=samples<=64:
        raise ValueError("resolution/samples outside review budget")
    engine=spec.get("engine","CYCLES")
    if engine not in ("CYCLES","BLENDER_WORKBENCH"):raise ValueError("review engine not supported")
    target_mask=spec.get("target_mask",False)
    if type(target_mask) is not bool or (target_mask and engine!="CYCLES"):raise ValueError("target_mask requires Cycles and boolean")
    surface_pixels=spec.get("surface_pixels")
    if surface_pixels is not None:
        if not target_mask or not isinstance(surface_pixels,list) or not 1<=len(surface_pixels)<=128 or any(not isinstance(p,list) or len(p)!=2 or any(type(v) is not int for v in p) or not (0<=p[0]<width and 0<=p[1]<height) for p in surface_pixels):raise ValueError("surface_pixels requires target_mask and 1..128 in-frame integer pixel pairs")
    shader_probes=spec.get("shader_probes")
    if shader_probes is not None and (not surface_pixels or not isinstance(shader_probes,list) or not 1<=len(shader_probes)<=8):raise ValueError("shader_probes requires surface_pixels and 1..8 selectors")
    studio=spec.get("studio",True)
    if type(studio) is not bool:raise ValueError("studio must be boolean")
    bpy.context.view_layer.update()
    box=_bounds(obj,bpy.context.evaluated_depsgraph_get())
    if box is None:raise ValueError("target bounds unavailable")
    center=Vector((.5*(box[0][i]+box[1][i]) for i in range(3)));extent=max(Vector(box[1])-Vector(box[0]))
    focus=spec.get("focus_world")
    if focus is not None:
        if not isinstance(focus,list) or len(focus)!=3 or any(type(v) not in (int,float) or not math.isfinite(v) for v in focus):raise ValueError("invalid focus")
        center=Vector(focus)
    if "extent_world" in spec:
        extent=spec["extent_world"]
        if type(extent) not in (int,float) or not math.isfinite(extent) or extent<=0:raise ValueError("positive review extent required")
    extent=max(extent,1e-4)
    if not math.isfinite(extent) or extent>1e5 or any(not math.isfinite(float(x)) for x in center):raise ValueError("invalid scene scale")
    view=spec.get("view","threequarter")
    if view not in _VIEWS:raise ValueError("unknown review view")
    direction=Vector(_VIEWS[view]).normalized()
    camera_data=bpy.data.cameras.new("AETHER review camera");camera=bpy.data.objects.new("AETHER review camera",camera_data);scene.collection.objects.link(camera)
    camera.location=center+direction*extent*3
    camera.rotation_euler=(center-camera.location).to_track_quat("-Z","Y").to_euler()
    camera_data.type="ORTHO";camera_data.ortho_scale=extent*1.65*max(1.0,width/height,height/width)
    camera_data.clip_start=max(extent*.0001,1e-5);camera_data.clip_end=max(extent*20,10)
    scene.camera=camera
    scene.render.engine=engine
    if engine=="CYCLES":
        scene.cycles.device="CPU";scene.cycles.samples=samples
        if studio:
            for j,(d,power) in enumerate((((1,-2,2),450),((-2,-1,1),250),((0,2,2),400))):
                l=bpy.data.lights.new(f"AETHER review light {j}",type="AREA");l.energy=power*extent*extent;l.shape="DISK";l.size=extent
                light=bpy.data.objects.new(l.name,l);scene.collection.objects.link(light)
                light.location=center+Vector(d).normalized()*extent*2.5
                light.rotation_euler=(center-light.location).to_track_quat("-Z","Y").to_euler()
            world=bpy.data.worlds.new("AETHER review world");world.color=(.055,.055,.055);scene.world=world
    scene.render.resolution_x=width;scene.render.resolution_y=height;scene.render.resolution_percentage=100
    scene.render.use_border=False;scene.render.use_crop_to_border=False;scene.render.image_settings.file_format="PNG"
    scene.render.image_settings.color_mode="RGB";scene.render.image_settings.color_depth="8";scene.render.filepath=str(png_path)
    scene.render.use_file_extension=False;scene.render.film_transparent=False
    scene.render.use_compositing=False;scene.render.use_sequencer=False
    bpy.context.view_layer.update()
    if Path(png_path).exists():raise ValueError("review output already exists")
    points=spec.get("world_points")
    locations=None
    snapshot=str(uuid.uuid4())
    if points is not None:locations=project_points(points,snapshot,camera_name=camera.name)
    grid=None
    if "visibility_grid" in spec:
        dims=spec["visibility_grid"]
        if not isinstance(dims,list) or len(dims)!=2:raise ValueError("visibility_grid must be [columns,rows]")
        grid=visibility_grid(snapshot,camera.name,dims[0],dims[1])
    mask_path,mask_layer,plans=_configure_target_mask(scene,obj,png_path,surface_pixels,shader_probes) if target_mask else (None,None,None)
    try:
        if target_mask:bpy.ops.render.render(write_still=True,layer=mask_layer.name)
        else:bpy.ops.render.render(write_still=True)
        mask_report=_read_target_mask(mask_path,width,height,mask_layer,locations,surface_pixels) if target_mask else None
        surface_report=_read_surface_samples(png_path,width,height,mask_report) if surface_pixels else None
        if surface_report:
            _link_surface_candidates(obj,surface_report,snapshot,extent)
            _link_curve_candidates(obj,surface_report,snapshot,extent)
            if plans:surface_report["shader_probes"]=shader_probe.read(png_path,width,height,surface_report,plans)
    finally:
        if surface_pixels:
            for path in _surface_files(png_path):
                if path.is_file():path.unlink()
        if plans:
            for path in shader_probe.files(png_path,len(plans)):
                if path.is_file():path.unlink()
    if not Path(png_path).is_file():raise RuntimeError("review renderer did not produce image")
    with Path(png_path).open("rb") as f:sha=hashlib.file_digest(f,"sha256").hexdigest()
    return {"image_sha256":sha,"snapshot_id":snapshot,"backend":"blender_official","blender_version":bpy.app.version_string,
            "object_name":obj.name,"object_uid":obj.session_uid,"frame":scene.frame_current+scene.frame_subframe,
            "camera_matrix_world":[list(row) for row in camera.matrix_world],
            "camera_type":"ORTHO","orthographic_scale":camera_data.ortho_scale,"resolution":[width,height],
            "focus_world":list(center),"extent_world":extent,"view":view,"engine":engine,"samples":samples,
            "studio_lights_added":studio and engine=="CYCLES","projection":locations,"visibility_grid":grid,"target_mask":mask_report,"surface_samples":surface_report,
            "coverage":"disposable review camera and optional added studio lights; not original scene camera or an artistic verdict"}

def main():
    args=sys.argv[sys.argv.index("--")+1:]
    if len(args)!=3:raise ValueError("spec, PNG, report required")
    src,png,report=map(Path,args)
    if src.stat().st_size>65536:raise ValueError("spec budget exceeded")
    if report.exists():raise ValueError("report already exists")
    spec=json.loads(src.read_text(encoding="utf-8-sig"))
    result=render_review(spec,png)
    with report.open("x",encoding="utf8") as f:json.dump(result,f,allow_nan=False)
    print("AETHER_REVIEW_RENDER_READY")
if __name__=="__main__":main()
