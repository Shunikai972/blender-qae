"""Machine-readable discoverability for the bounded perception protocol."""
S=lambda t,default=None,required=False:{"type":t,"required":required,**({"default":default} if default is not None else {})}
OBJECT={"object_uid":S("integer"),"object_name":S("string")}
PAGING={"offset":S("integer",0),"limit":S("integer",64)}
STAGE={"stage":{**S("string","evaluated"),"enum":["source","evaluated"]}}
def m(desc,args=None,scope=None):
    return {"description":desc,"arguments":args or {},"scope":scope or "read-only official Blender snapshot"}
def obj(desc,args=None,stage=False,scope=None):
    return m(desc,{**OBJECT,**(STAGE if stage else {}),**(args or {})},scope)
METHODS={
 "scene.list":m("Object UID, type, world matrix and modifier stack page.",PAGING),
 "scene.bounds":m("Evaluated world AABB and size for geometry objects.",PAGING),
 "scene.nearby":obj("Broad-phase AABB lower-bound gap, not collision.",{"radius_world":S("number",1),"limit":S("integer",64),"visible_only":S("boolean",False)}),
 "mesh.page":obj("Vertices/edges/faces/corners; exact snapshot-local indices and optional signatures.",{**PAGING,"domain":{**S("string","face"),"enum":["vertex","edge","face","corner"]},"include_topology_signature":S("boolean",False)},True),
 "mesh.attributes":obj("Named attributes and their values, domain-aware.",{**PAGING,"attribute":S("string")},True),
 "mesh.weights":obj("Vertex group weights.",PAGING),
 "mesh.nearest":obj("Nearest evaluated/source surface to explicit world points, unsigned.",{"world_points":S("array",required=True)},True),
 "mesh.neighborhood":obj("Face edge-adjacent neighborhood.",{**PAGING,"face_index":S("integer",required=True)},True),
 "mesh.shape_keys":obj("Authored shape keys, selected coordinates and relative deltas.",{**PAGING,"key_name":S("string")}),
 "mesh.shape_state":obj("Non-Basis relative shape coordinate fingerprint.",{"key_name":S("string",required=True)}),
 "mesh.components":obj("Connected components and optional component vertex page.",{**PAGING,"component_id":S("integer")},True),
 "mesh.topology_report":obj("Edge incidence, winding, loose/degenerate geometry, boundaries conditional on profile.",{**PAGING,"expect_closed":S("boolean",False),"edge_epsilon":S("number",1e-8),"area_epsilon":S("number",1e-12)},True),
 "mesh.material_audit":obj("Localized material assignment/image/UV graph findings.",{"limit":S("integer",64)},True),
 "mesh.edge_profile":obj("Adjacent world geometric face-normal angles, material and crease context.",{**PAGING,"min_angle_degrees":S("number",45)},True),
 "mesh.self_intersections":obj("Bounded nonadjacent triangle intersection pairs, coplanar not guaranteed.",{"limit":S("integer",64)},True),
 "mesh.uv_overlaps":obj("Positive UV triangle overlaps, intentional stacking possible.",{"layer_name":S("string"),"limit":S("integer",64),"area_epsilon":S("number",1e-10)},True),
 "mesh.texture_corners":obj("Direct flat UV corner-to-image texel, not shader output.",{"face_index":S("integer",required=True),"node_name":S("string",required=True),"limit":S("integer",64)}),
 "mesh.qa":obj("Selected topology/material/self-intersection/UV checks with explicit coverage.",{"profile":{**S("string","generic"),"enum":["generic","closed_surface","open_surface","hair_card"]},"checks":S("array"),"limit":S("integer",32),"edge_epsilon":S("number",1e-8),"area_epsilon":S("number",1e-12),"uv_area_epsilon":S("number",1e-10)},True),
 "curves.page":obj("Hair/curve scoped strands and individual control points, root/tip/radius.",{**PAGING,"point_offset":S("integer",0),"point_limit":S("integer",64),"include_signature":S("boolean",False)},True),
 "curves.attachment":obj("Nearest actual bound support for each strand root.",{**PAGING,"max_distance_world":S("number",.001)},True),
 "material.page":obj("Material graph node/socket/connectivity page.",{**PAGING,"slot":S("integer",0)}),
 "material.trace":obj("Upstream graph dependency trace, not evaluated appearance.",{"slot":S("integer",0),"node_name":S("string",required=True),"socket_identifier":S("string",required=True),"max_depth":S("integer",8)}),
 "material.image_samples":obj("Already local loaded/embedded pixel buffer samples, zero-based x/y.",{"slot":S("integer",0),"node_name":S("string",required=True),"pixel_xy":S("array",required=True)}),
 "material.socket_state":obj("Fingerprint and selected numeric socket default.",{"slot":S("integer",0),"node_name":S("string",required=True),"socket_identifier":S("string",required=True)}),
 "material.image_state":obj("Image pixel buffer fingerprint.",{"slot":S("integer",0),"node_name":S("string",required=True)}),
 "geometry_nodes.page":obj("Modifier group nodes, connections and inputs.",{**PAGING,"modifier_name":S("string",required=True)}),
 "rig.page":obj("Bone hierarchy and pose/rest transforms.",PAGING,True),
 "particles.page":obj("Evaluated particle system/list or individual particle records.",{**PAGING,"system_name":S("string")}),
 "particles.summary":obj("Evaluated lifetime/speed/position summary at current frame.",{"system_name":S("string",required=True),"limit":S("integer",64),"max_speed_world":S("number")}),
 "particles.settings_state":obj("Authored emitter setting fingerprint, not simulated outcome.",{"system_name":S("string",required=True)}),
 "instances.page":m("Dependency-graph instances and transforms.",{**PAGING,"parent_uid":S("integer")}),
 "pointcloud.page":obj("Individual evaluated/source pointcloud points.",PAGING,True),
 "camera.project":m("World points projected into full-frame camera coordinates.",{"world_points":S("array",required=True),"camera_name":S("string"),"epsilon":S("number",1e-5)}),
 "camera.raycast_pixels":m("First geometric ray hit for full-frame pixel samples.",{"pixel_xy":S("array",required=True),"camera_name":S("string")}),
 "camera.visibility_grid":m("Approximate first-hit geometric object mask, not render segmentation.",{"camera_name":S("string"),"columns":S("integer",24),"rows":S("integer",24)}),
 "perception.methods":m("Discover protocol methods and field names, optional exact method detail.",{"name":S("string"),**PAGING}),
}
# Methods whose authored-data default differs from the general evaluated default.
for _name in ("mesh.page","mesh.attributes","mesh.components","mesh.neighborhood","mesh.uv_overlaps","curves.page","curves.attachment"):
    METHODS[_name]["arguments"]["stage"]={**STAGE["stage"],"default":"source"}

def describe(name=None,offset=0,limit=64):
    if name is not None:
        if not isinstance(name,str) or name not in METHODS:raise ValueError("unknown perception method")
        return {"method":name,**METHODS[name]}
    if type(offset) is not int or offset<0 or type(limit) is not int or not 1<=limit<=128:raise ValueError("invalid methods page")
    names=sorted(METHODS);rows=[{"method":n,"description":METHODS[n]["description"]} for n in names[offset:offset+limit]]
    return {"total":len(names),"offset":offset,"next_offset":offset+len(rows) if offset+len(rows)<len(names) else None,"methods":rows,"object_selector":"object_uid or exact object_name; object UID is session-local"}
