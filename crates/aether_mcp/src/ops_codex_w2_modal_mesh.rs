//! Explicit mesh edit selection and checked A1 modal previews. No gesture or
//! rail discovery is simulated; actual native source mesh commits atomically.
use crate::AetherEngine;
use aether_core::{AetherError,ObjectId};
use aether_geometry::{Mesh,MeshSelection,SelectMode};
use aether_bmesh::modal_w2::{loop_cut,knife_plane,vertex_slide,edge_slide,EdgeSlideOptions,EditPreview};
use serde_json::{json,Value};
use std::collections::{BTreeMap,BTreeSet};

pub const OPERATORS:&[&str]=&["mesh.loopcut","mesh.loopcut_slide","mesh.bisect","mesh.knife_bisect","transform.vert_slide","transform.edge_slide"];
pub fn supports_operator(id:&str)->bool{OPERATORS.contains(&id)}
#[derive(Clone,Debug,Default)]
pub struct ModalContext{active:Option<ObjectId>}
impl ModalContext{pub fn clear(&mut self){self.active=None;}}
fn err(s:impl Into<String>)->AetherError{AetherError::InvalidInput(s.into())}
fn keys(p:&Value,allowed:&[&str])->Result<(),AetherError>{
    for k in p.as_object().ok_or_else(||err("Expected explicit mesh edit object"))?.keys(){
        if !allowed.contains(&k.as_str()){return Err(err(format!("Unsupported mesh edit parameter {k}")))}
    }Ok(())
}
fn mesh_object(e:&AetherEngine,name:&str)->Result<ObjectId,AetherError>{
    let mut rows=e.scene.objects.values().filter(|o|o.name==name);
    let o=rows.next().ok_or_else(||err("Mesh edit object absent"))?;
    if rows.next().is_some()||o.object_type!="MESH"||o.source_mesh.faces.is_empty()||!o.modifiers.is_empty()||e.scene.mesh_users(o.mesh_id)!=1{
        return Err(err("Unique explicit unmodified single-user mesh required"))
    }
    Ok(o.id)
}
fn active(e:&AetherEngine,p:&Value,required:bool)->Result<ObjectId,AetherError>{
    let cx=&e.w142.w2_modal_mesh;
    let id=if let Some(v)=p.get("object"){mesh_object(e,v.as_str().ok_or_else(||err("Explicit object name required"))?)?}
        else if let Some(id)=cx.active{mesh_object(e,&e.scene.objects.get(&id).ok_or_else(||err("Stale active edit mesh"))?.name)?}
        else{return Err(err("No headless implementation: explicit native edit mesh context required"))};
    if required&&(cx.active!=Some(id)||e.w142.object_mode!="EDIT"){return Err(err("Explicit EDIT object context not active"))}
    Ok(id)
}
fn verify_indices(sel:&MeshSelection,m:&Mesh)->Result<(),AetherError>{
    if sel.verts.iter().chain(&sel.hidden_verts).any(|&v|v as usize>=m.vertices.len())
        ||sel.edges.iter().chain(&sel.hidden_edges).any(|&v|v as usize>=m.edges.len())
        ||sel.faces.iter().chain(&sel.hidden_faces).any(|&v|v as usize>=m.faces.len()){
        return Err(err("Selection indices outside current source mesh"))
    }
    if sel.active_vert.is_some_and(|v|!sel.verts.contains(&v))||sel.active_face.is_some_and(|v|!sel.faces.contains(&v))
        ||!sel.hidden_verts.is_disjoint(&sel.verts)||!sel.hidden_edges.is_disjoint(&sel.edges)||!sel.hidden_faces.is_disjoint(&sel.faces){
        return Err(err("Active/hidden/selected edit state inconsistent"))
    }
    for &edge in &sel.edges{
        if m.edges[edge as usize].iter().any(|v|!sel.verts.contains(v)){return Err(err("Selected edge requires selected endpoint vertices"))}
    }
    for &face in &sel.faces{
        if m.faces[face as usize].vertices.iter().any(|v|!sel.verts.contains(v)){return Err(err("Selected face requires selected vertices"))}
    }
    Ok(())
}
fn get_sel(e:&AetherEngine,id:ObjectId)->Result<MeshSelection,AetherError>{
    let m=&e.scene.objects[&id].source_mesh;
    let s=e.scene.edit_selections.get(&id).cloned().ok_or_else(||err("Explicit mesh edit selection absent"))?;
    verify_indices(&s,m)?;
    if !s.hidden_verts.is_empty()||!s.hidden_edges.is_empty()||!s.hidden_faces.is_empty(){
        return Err(err("Hidden edit geometry requires additional native selection context"))
    }
    Ok(s)
}
fn publish(e:&mut AetherEngine,id:ObjectId,next:Mesh,sel:MeshSelection,label:&str)->Result<bool,AetherError>{
    verify_indices(&sel,&next)?;
    let o=&e.scene.objects[&id];let mesh_id=o.mesh_id;let name=o.name.clone();
    if e.scene.mesh_users(mesh_id)!=1{return Err(err("Edit mesh ownership changed"))}
    let oldm=serde_json::to_value(&o.source_mesh).map_err(|e|err(e.to_string()))?;
    let newm=serde_json::to_value(&next).map_err(|e|err(e.to_string()))?;
    let olds=serde_json::to_value(e.scene.edit_selections.get(&id)).map_err(|e|err(e.to_string()))?;
    let news=serde_json::to_value(&sel).map_err(|e|err(e.to_string()))?;
    if oldm==newm&&olds==news{return Ok(false)}
    let mut staged=e.scene.clone();staged.edit_shared_mesh(mesh_id,|m|{*m=next;Ok(())})?;
    staged.set_selection(&name,sel)?;
    if !e.tx.is_active(){e.tx.begin(label,&e.scene)?;e.tx.commit(&staged)?;}
    e.scene=staged;Ok(true)
}
fn selection_tool_set(e:&mut AetherEngine,p:&Value)->Result<Value,AetherError>{
    keys(p,&["object","selection"])?;
    if e.tx.is_active(){return Err(err("Edit context switch cannot mix with scene transaction"))}
    if e.w139.sculpt_mode||!matches!(e.w142.object_mode.as_str(),"OBJECT"|"EDIT"|""){return Err(err("Exit conflicting object/sculpt mode before entering native edit context"))}
    let id=active(e,p,false)?;
    let s=&p["selection"];keys(s,&["mode","verts","edges","faces","hidden_verts","hidden_edges","hidden_faces","active_vert","active_face"])?;
    let sel:MeshSelection=serde_json::from_value(s.clone()).map_err(|e|err(e.to_string()))?;
    let m=e.scene.objects[&id].source_mesh.clone();verify_indices(&sel,&m)?;
    let changed=publish(e,id,m,sel,"Explicit mesh edit selection")?;
    e.w142.w2_modal_mesh.active=Some(id);e.w142.object_mode="EDIT".into();
    Ok(json!({"object_id":id.0,"changed":changed,"mode":"EDIT","backend":"rust_native"}))
}
pub fn tool(e:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    if id=="mesh.edit_context_set"{return selection_tool_set(e,p)}
    if id=="mesh.edit_context_inspect"{
        keys(p,&["object"])?;
        let oid=active(e,p,true)?;
        let ob=&e.scene.objects[&oid];
        return Ok(json!({"object_id":oid.0,"mode":"EDIT","selection":e.scene.edit_selections.get(&oid),
            "vertices":ob.source_mesh.vertices.len(),"edges":ob.source_mesh.edges.len(),"faces":ob.source_mesh.faces.len(),"backend":"rust_native"}))
    }
    Err(err("Unknown checked mesh edit tool"))
}
fn index(v:&Value)->Result<u32,AetherError>{v.as_u64().and_then(|v|u32::try_from(v).ok()).ok_or_else(||err("Explicit valid element index"))}
fn vec3(v:&Value)->Result<[f64;3],AetherError>{
    let a=v.as_array().filter(|v|v.len()==3).ok_or_else(||err("Explicit 3-component plane vector"))?;
    let mut r=[0.;3];for i in 0..3{r[i]=a[i].as_f64().filter(|v|v.is_finite()).ok_or_else(||err("Invalid plane vector"))?}
    Ok(r)
}
fn loop_preview(m:&Mesh,p:&Value)->Result<EditPreview,AetherError>{
    keys(p,&["object","edge","edge_index","number_cuts","fractions","smoothness","falloff","object_index","mesh_select_mode_init"])?;
    if p.get("smoothness").is_some_and(|v|v.as_f64()!=Some(0.0))||p.get("falloff").is_some_and(|v|v.as_str()!=Some("INVERSE_SQUARE"))
        ||p.get("object_index").is_some_and(|v|!matches!(v.as_i64(),Some(-1|0)))||
        p.get("mesh_select_mode_init").is_some_and(|v|v.as_bool()!=Some(false)){
        return Err(err("Loopcut smoothness/multi-object/selection-mode gesture unsupported"))
    }
    let seed=if let Some(v)=p.get("edge"){
        if p.get("edge_index").is_some(){return Err(err("Conflicting loopcut seed specifications"))}
        let a=v.as_array().filter(|v|v.len()==2).ok_or_else(||err("Explicit 2-vertex seed edge required"))?;
        [index(&a[0])?,index(&a[1])?]
    }else{
        let ix=index(&p["edge_index"])? as usize;*m.edges.get(ix).ok_or_else(||err("Seed edge index out of bounds"))?
    };
    let n=match p.get("number_cuts"){None=>1,Some(v)=>v.as_u64().filter(|n|(1..=128).contains(n)).ok_or_else(||err("Invalid loopcut count"))? as usize};
    let cuts=if let Some(v)=p.get("fractions"){
        let a=v.as_array().filter(|v|v.len()==n).ok_or_else(||err("Fraction/count mismatch"))?;
        a.iter().map(|v|v.as_f64().filter(|v|v.is_finite()).ok_or_else(||err("Invalid cut fraction"))).collect::<Result<Vec<_>,_>>()?
    }else{(1..=n).map(|i|i as f64/(n+1) as f64).collect()};
    loop_cut(m,seed,&cuts).map_err(err)
}
fn cut_selection(r:&EditPreview)->MeshSelection{
    let mut sel=MeshSelection{mode:SelectMode::Edge,..Default::default()};
    sel.verts.extend(r.inserted_vertices.iter().copied());
    let canon=|a:u32,b:u32|[a.min(b),a.max(b)];
    let cut:BTreeSet<_>=r.inserted_edges.iter().map(|e|canon(e[0],e[1])).collect();
    for (i,&[a,b]) in r.mesh.edges.iter().enumerate(){if cut.contains(&canon(a,b)){sel.edges.insert(i as u32);sel.verts.insert(a);sel.verts.insert(b);}}
    sel
}
fn plane_preview(m:&Mesh,p:&Value,sel:&MeshSelection)->Result<EditPreview,AetherError>{
    keys(p,&["object","plane_co","plane_no","threshold","use_fill","clear_inner","clear_outer"])?;
    for k in ["use_fill","clear_inner","clear_outer"]{if p.get(k).is_some_and(|v|v.as_bool()!=Some(false)){return Err(err("Fill/delete-side bisect context not implemented"));}}
    if sel.verts.len()!=m.vertices.len()||sel.faces.len()!=m.faces.len(){return Err(err("Plane cut subset requires all source geometry selected"))}
    let eps=match p.get("threshold"){None=>1e-4,Some(v)=>v.as_f64().filter(|v|v.is_finite()&&*v>=0.).ok_or_else(||err("Invalid plane epsilon"))?};
    knife_plane(m,vec3(&p["plane_co"])?,vec3(&p["plane_no"])?,eps).map_err(err)
}
fn boolp(p:&Value,k:&str,default:bool)->Result<bool,AetherError>{
    match p.get(k){None=>Ok(default),Some(v)=>v.as_bool().ok_or_else(||err(format!("{k} must be Boolean")))}
}
fn slide(e:&mut AetherEngine,idname:&str,id:ObjectId,p:&Value,sel:MeshSelection)->Result<Value,AetherError>{
    keys(p,&["object","rails","value","use_even","flipped","use_clamp","active_vertex","unclamped_side","single_side","mirror","snap","correct_uv"])?;
    if boolp(p,"mirror",false)?||boolp(p,"snap",false)?||boolp(p,"single_side",false)?{return Err(err("Mouse/mirror/snap/single-side context unsupported"))}
    let m=&e.scene.objects[&id].source_mesh;
    if !m.shape_keys.is_empty()||(!m.uv_layers.is_empty()&&boolp(p,"correct_uv",true)?){return Err(err("Source shape key or UV correction context unsupported for explicit slide"))}
    let kind=if idname=="transform.edge_slide"{SelectMode::Edge}else{SelectMode::Vert};
    if sel.mode!=kind{return Err(err("Slide selection mode does not match operator"))}
    let rails:BTreeMap<u32,[Option<u32>;2]>=serde_json::from_value(p.get("rails").cloned().ok_or_else(||err("Explicit incident slide rails required"))?)
        .map_err(|x|err(format!("Invalid native slide rails: {x}")))?;
    let selected:BTreeSet<_>=rails.keys().copied().collect();
    if selected!=sel.verts||selected.is_empty()||rails.values().flatten().flatten().any(|v|selected.contains(v)){
        return Err(err("Rails must cover exactly selected vertices and address unselected incident endpoints"))
    }
    if kind==SelectMode::Edge{
        let endpoints:BTreeSet<_>=sel.edges.iter().flat_map(|&i|m.edges[i as usize]).collect();
        if endpoints!=selected{return Err(err("Edge slide rails must match selected edge endpoints"))}
    }
    let factor=p.get("value").and_then(Value::as_f64).filter(|v|v.is_finite()&&v.abs()<=100.0)
        .ok_or_else(||err("Explicit finite bounded slide value required"))?;
    let clamp=boolp(p,"use_clamp",true)?;let even=boolp(p,"use_even",false)?;let flipped=boolp(p,"flipped",false)?;
    let next=if kind==SelectMode::Edge{
        let v=if let Some(x)=p.get("active_vertex"){index(x)?}else{sel.active_vert.ok_or_else(||err("Explicit active slide vertex required"))?};
        if sel.active_vert.is_some_and(|x|x!=v){return Err(err("Active slide vertex conflicts with selection"))}
        let side=match p.get("unclamped_side"){None=>0,Some(v)=>v.as_u64().filter(|v|*v<=1).ok_or_else(||err("Invalid slide side"))? as usize};
        edge_slide(m,&rails,EdgeSlideOptions{factor,even,flipped,clamp,active_vertex:v,unclamped_side:side}).map_err(err)?
    }else if sel.active_vert.is_some() && rails.values().all(|pair| matches!(pair, [Some(_), None])) {
        // With a single chosen rail Blender extrapolates along its axis.
        // Never reinterpret the second rail of an older two-sided request.
        use aether_bmesh::modal_w2::{transform_vertex_slide,VertSlideOptions};
        if p.get("unclamped_side").is_some(){
            return Err(err("Vertex slide has no edge-slide side selector"));
        }
        let active_vertex=sel.active_vert.ok_or_else(||err("Explicit active vertex required for single-rail slide"))?;
        if let Some(value)=p.get("active_vertex"){
            if index(value)?!=active_vertex{return Err(err("Explicit vertex slide active vertex conflicts with context"))}
        }
        let destinations=rails.iter().map(|(&v,pair)|(v,pair[0].unwrap())).collect();
        transform_vertex_slide(m,&destinations,VertSlideOptions{
            factor,even,flipped,clamp,active_vertex
        }).map_err(err)?
    }else{
        if !(0.0..=1.0).contains(&factor){
            return Err(err("Only proven proportional vertex slide factor [0,1] supported; signed extrapolation/clamp differs from Blender"))
        }
        if even||flipped||p.get("unclamped_side").is_some(){return Err(err("Even/flipped vertex slide context not represented"))}
        if let Some(v)=p.get("active_vertex"){let vi=index(v)?;if sel.active_vert!=Some(vi){return Err(err("Explicit vertex slide active vertex conflicts with context"))}}
        if factor>0.0&&rails.values().any(|rs|rs[0].is_none()){return Err(err("Explicit positive vertex rail required"))}
        // Public explicit rail schema is [positive,negative] for both
        // operators. The legacy A1 vertex kernel indexes positive as pair[1].
        let ordered:BTreeMap<_,_>=rails.iter().map(|(&v,rs)|(v,[rs[1],rs[0]])).collect();
        vertex_slide(m,&ordered,factor,clamp).map_err(err)?
    };
    let changed=publish(e,id,next,sel,"Explicit native slide")?;
    Ok(json!({"op":idname,"object_id":id.0,"changed":changed,"status":"FINISHED","backend":"rust_native",
        "limits":"Explicit actual mesh selection and incident rails; no mouse projection or rail discovery"}))
}
pub fn execute(e:&mut AetherEngine,idname:&str,p:&Value)->Result<Value,AetherError>{
    if !supports_operator(idname){return Err(err("Unsupported checked edit op"))}
    let id=active(e,p,true)?;let sel=get_sel(e,id)?;
    if matches!(idname,"transform.vert_slide"|"transform.edge_slide"){return slide(e,idname,id,p,sel)}
    let m=&e.scene.objects[&id].source_mesh;
    let r=match idname{
        "mesh.loopcut"=>loop_preview(m,p)?,
        "mesh.loopcut_slide"=>{
            keys(p,&["object","MESH_OT_loopcut","TRANSFORM_OT_edge_slide"])?;
            let tr=p.get("TRANSFORM_OT_edge_slide").ok_or_else(||err("Explicit loopcut macro transform required"))?;
            keys(tr,&["value"])?;
            if tr["value"].as_f64()!=Some(0.0){return Err(err("Only explicit zero slide macro supported; provide native cut fractions for non-midpoint cuts"))}
            loop_preview(m,p.get("MESH_OT_loopcut").ok_or_else(||err("Explicit macro cut required"))?)?
        },
        "mesh.bisect"|"mesh.knife_bisect"=>plane_preview(m,p,&sel)?,
        _=>return Err(err("Unsupported checked topology op"))
    };
    let pins=r.inserted_vertices.clone();let cuts=r.inserted_edges.clone();
    let next_sel=cut_selection(&r);let changed=publish(e,id,r.mesh,next_sel,"Explicit native mesh cut")?;
    Ok(json!({"op":idname,"object_id":id.0,"inserted_vertices":pins,"inserted_edges":cuts,"changed":changed,
        "status":"FINISHED","backend":"rust_native","limits":"Explicit seed/plane native geometry cut and selected new geometry, no modal mouse parity"}))
}


pub fn context_schema()->Value{
    let indices=json!({"type":"array","items":{"type":"integer","minimum":0}});
    let optional=json!({"type":["integer","null"],"minimum":0});
    let selection=json!({"type":"object","required":["mode","verts","edges","faces","hidden_verts","hidden_edges","hidden_faces","active_vert","active_face"],
        "properties":{"mode":{"enum":["VERT","EDGE","FACE"]},"verts":indices,"edges":indices,"faces":indices,
        "hidden_verts":indices,"hidden_edges":indices,"hidden_faces":indices,"active_vert":optional,"active_face":optional}});
    json!({"type":"object","required":["object","selection"],"properties":{"object":{"type":"string"},"selection":selection}})
}
