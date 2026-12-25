//! Explicit single-mesh contexts; see docs/VALIDATION_CODEX_OPERATORS.md.
use crate::AetherEngine;
use aether_core::AetherError;
use aether_geometry::Mesh;
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub const OPERATORS: &[&str] = &["mesh.uvs_reverse", "mesh.uvs_rotate",
    "object.vertex_group_invert", "object.vertex_group_levels", "object.vertex_group_quantize",
    "object.vertex_group_normalize", "object.vertex_group_clean", "object.shape_key_clear", "object.vertex_group_normalize_all"];

pub fn supports_operator(idname: &str) -> bool { OPERATORS.contains(&idname) }
fn error(s: impl Into<String>) -> AetherError { AetherError::InvalidInput(s.into()) }
fn string<'a>(p: &'a Value,k:&str)->Result<Option<&'a str>,AetherError>{
    p.get(k).map(|v|v.as_str().ok_or_else(||error(format!("{k} must be a string")))).transpose()
}
fn boolean(p:&Value,k:&str,d:bool)->Result<bool,AetherError>{
    p.get(k).map(|v|v.as_bool().ok_or_else(||error(format!("{k} must be boolean")))).unwrap_or(Ok(d))
}
fn number(p:&Value,k:&str,d:f32,min:f32,max:f32)->Result<f32,AetherError>{
    let x = match p.get(k) { None=>d, Some(v)=>v.as_f64().ok_or_else(||error(format!("{k} must be numeric")))? as f32 };
    if x.is_finite() && (min..=max).contains(&x) {Ok(x)} else {Err(error(format!("{k} outside supported RNA range")))}
}
fn check_keys(p:&Value,keys:&[&str])->Result<(),AetherError>{
    for k in p.as_object().ok_or_else(||error("params must be an object"))?.keys() {
        if k != "object" && !keys.contains(&k.as_str()) { return Err(error(format!("Unsupported parameter/context: {k}"))); }
    }
    Ok(())
}
fn selection(p:&Value,k:&str,n:usize,default:BTreeSet<u32>)->Result<BTreeSet<u32>,AetherError>{
    let Some(list)=p.get(k) else {return Ok(default)};
    list.as_array().ok_or_else(||error(format!("{k} must be an index array")))?.iter().map(|v|{
        v.as_u64().filter(|&i|i<n as u64 && i<=u32::MAX as u64).map(|i|i as u32)
            .ok_or_else(||error(format!("Invalid index for {k}")))
    }).collect()
}
pub fn execute(engine:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    if !supports_operator(id){return Err(error(format!("Unhandled operator {id}")))}
    let name=string(p,"object")?.unwrap_or("Cube");
    let stored=engine.scene.selection(name)?;
    let active_group_index=engine.w142.active_vgroup.get(name).copied();
    let locked:BTreeSet<usize>=engine.w142.locked_vgroups.iter().filter(|(ob,_)|ob==name).map(|(_,i)|*i).collect();
    let obj=engine.scene.find_by_name_mut(name).ok_or_else(||AetherError::NotFound(name.into()))?;
    if obj.object_type!="MESH" {return Err(error("A mesh object is required"))}
    let mesh=&mut obj.source_mesh;
    let (changed,affected)=if id.starts_with("mesh.") {
        let rotate=id=="mesh.uvs_rotate";
        check_keys(p,if rotate {&["faces","uv_layer","use_ccw"][..]}else{&["faces","uv_layer"][..]})?;
        let faces=selection(p,"faces",mesh.faces.len(),stored.faces)?;
        if !faces.is_disjoint(&stored.hidden_faces){return Err(error("Selected faces contain a hidden face"))}
        let layer=string(p,"uv_layer")?;
        let ccw=boolean(p,"use_ccw",false)?;
        let uv=match layer {
            Some(n)=>Some(mesh.uv_layers.iter().position(|u|u.name==n).ok_or_else(||error("Unknown UV layer"))?),
            None if mesh.uv_layers.len()>1=>return Err(error("Multiple layers: specify active uv_layer")),
            None => (!mesh.uv_layers.is_empty()).then_some(0),
        };
        let mut changed=0;
        if let Some(i)=uv{
            let uv=&mut mesh.uv_layers[i].face_corner_uvs;
            if uv.len()!=mesh.faces.len() || faces.iter().any(|&f|uv[f as usize].len()!=mesh.faces[f as usize].vertices.len()){
                return Err(error("UV corner/face count does not match mesh"))
            }
            for f in &faces{
                let u=&mut uv[*f as usize];
                if u.len()<2 {continue}
                let differs=if rotate{u.windows(2).any(|w|w[0]!=w[1])}else{!u.iter().eq(u.iter().rev())};
                if differs{
                    if !rotate {u.reverse()}else if ccw {u.rotate_left(1)}else{u.rotate_right(1)}
                    changed+=1;
                }
            }
        }
        (changed,faces.len())
    } else if id=="object.shape_key_clear" {
        clear_keys(mesh,p)?
    } else {
        weights(mesh,id,p,active_group_index,&locked,&stored.hidden_verts)?
    };
    if changed>0{engine.scene.bump_revision(format!("{id} '{name}'"));}
    Ok(json!({"object":name,"op":id,"changed":changed,"affected":affected,"backend":"rust_native"}))
}

fn clear_keys(mesh:&mut Mesh,p:&Value)->Result<(usize,usize),AetherError>{
    check_keys(p,&["slider_bounds"])?;
    if mesh.shape_keys.is_empty(){return Err(error("Object has no shape keys"))}
    let mut values=vec![0.0f32;mesh.shape_keys.len()];
    if let Some(bounds)=p.get("slider_bounds"){
        let bounds=bounds.as_object().ok_or_else(||error("slider_bounds must map key names to [min,max]"))?;
        for (name,pair) in bounds{
            let i=mesh.shape_keys.iter().position(|k|k.name==*name).ok_or_else(||error("Unknown shape key"))?;
            let a=pair.as_array().filter(|a|a.len()==2).ok_or_else(||error("Expected [min,max]"))?;
            let mut range=[0f32;2];
            for (r,val) in range.iter_mut().zip(a) {
                *r=val.as_f64().ok_or_else(||error("Invalid slider bound"))? as f32;
            }
            if range.iter().any(|v|!v.is_finite()) || range[0]>range[1]{return Err(error("Invalid slider range"))}
            values[i]=0f32.clamp(range[0],range[1]);
        }
    }
    let count=values.len();let mut changed=0;
    for (key,value) in mesh.shape_keys.iter_mut().zip(values){
        if key.value!=value{key.value=value;changed+=1;}
    }
    Ok((changed,count))
}
fn weights(mesh:&mut Mesh,id:&str,p:&Value,active_index:Option<usize>,locked:&BTreeSet<usize>,hidden:&BTreeSet<u32>)->Result<(usize,usize),AetherError>{
    let op=id.strip_prefix("object.vertex_group_").ok_or_else(||error("Invalid group identifier"))?;
    let mut keys=vec!["active_group","vertices"];
    if op!="normalize"{keys.push("group_select_mode");}
    match op{
        "normalize_all"=>keys.push("lock_active"),
        "invert"=>keys.extend(["auto_assign","auto_remove"]),
        "clean"=>keys.extend(["limit","keep_single"]),
        "levels"=>keys.extend(["offset","gain"]),
        "quantize"=>keys.push("steps"),
        _=>{}
    }
    check_keys(p,&keys)?;
    let n=mesh.vertices.len();
    if n>u32::MAX as usize{return Err(error("Mesh exceeds representable vertex indices"))}
    let groups=&mut mesh.vertex_groups;
    if groups.is_empty(){return Err(error("Object has no vertex groups"))}
    let active=string(p,"active_group")?;
    let specified=active.map(|nm|groups.iter().position(|g|g.name==nm).ok_or_else(||error("Unknown active_group"))).transpose()?;
    let active_index=specified.or(active_index.filter(|&i|i<groups.len())).or((groups.len()==1).then_some(0));
    let scope=string(p,"group_select_mode")?.unwrap_or(if op=="normalize_all" {"ALL"}else{"ACTIVE"});
    if op=="normalize_all" && scope!="ALL"{return Err(error("normalize_all requires ALL or unimplemented bone subset context"))}
    let indexes:Vec<usize>=match scope {
        "ACTIVE"=>vec![active_index.ok_or_else(||error("Multiple groups: specify active_group"))?],
        "ALL"=>(0..groups.len()).collect(),
        _=>return Err(error("Bone/armature-dependent group subsets require additional context")),
    };
    let defaults=if p.get("vertices").is_none(){(0..n as u32).collect()}else{BTreeSet::new()};
    let selected=selection(p,"vertices",n,defaults)?;
    if p.get("vertices").is_some() && !selected.is_disjoint(hidden){return Err(error("Selected vertices contain a hidden vertex"))}
    let assign=boolean(p,"auto_assign",true)?;
    let remove=boolean(p,"auto_remove",true)?;
    let keep=boolean(p,"keep_single",false)?;
    let limit=number(p,"limit",0.,0.,1.)?;
    let offset=number(p,"offset",0.,-1.,1.)?;
    let gain=number(p,"gain",1.,0.,f32::MAX)?;
    let steps=match p.get("steps"){None=>4,Some(v)=>v.as_u64().filter(|s|(1..=1000).contains(s)).ok_or_else(||error("steps must be integer 1..1000"))?} as f32;
    // Validate before mutation. Missing membership and a zero weight are distinct.
    let mut members=vec![0usize;n];
    for g in groups.iter() {
        let mut seen=BTreeSet::new();
        for &(v,w) in &g.weights {
            if v as usize>=n || !seen.insert(v) || !w.is_finite() || !(0.0..=1.0).contains(&w){return Err(error("Invalid sparse weights"))}
            members[v as usize]+=1;
        }
    }
    if op=="normalize_all" {
        let mut locked=locked.clone();
        if boolean(p,"lock_active",true)? {
            locked.insert(active_index.ok_or_else(||error("Multiple groups: specify active_group when lock_active"))?);
        }
        if (0..groups.len()).all(|i|locked.contains(&i)){return Err(error("All groups are locked"))}
        let mut sums=vec![[0.0f32;2];n];
        for (i,g) in groups.iter().enumerate(){
            let slot=if locked.contains(&i){0}else{1};
            for &(v,w) in &g.weights{if selected.contains(&v){sums[v as usize][slot]+=w;}}
        }
        // Subnormal sums may overflow the float32 scale in Blender. Rust/JSON cannot
        // represent an indeterminate 0*infinity; refuse atomically instead of inventing weights.
        if selected.iter().any(|&v|{
            let [l,r]=sums[v as usize];
            members[v as usize]>1 && r>0.0 && !((1.0-l).max(0.0)/r).is_finite()
        }){return Err(error("Unrepresentable float32 normalize_all scale"))}
        let mut changed=0;
        for (i,g) in groups.iter_mut().enumerate(){
            if locked.contains(&i){continue}
            for (v,w) in &mut g.weights{
                if !selected.contains(v){continue}
                let ix=*v as usize;
                let [lock,regular]=sums[ix];
                let available=(1.0-lock).max(0.0);
                let new=if members[ix]==1{1.0}else if regular<=0.0{*w}
                    else if available==0.0 {0.0}else{(*w*(available/regular)).clamp(0.0,1.0)};
                if new!=*w{*w=new;changed+=1;}
            }
        }
        return Ok((changed,selected.len()))
    }
    if keep && indexes.len()>1 {
        // Per-vertex insertion order, needed to break a tie, is not persisted in Mesh.
        let mut survivors=members.clone();
        for &idx in &indexes{
            for &(v,w) in &groups[idx].weights{if selected.contains(&v) && w<=limit{survivors[v as usize]-=1}}
        }
        if selected.iter().any(|&v|members[v as usize]>1 && survivors[v as usize]==0) {
            return Err(error("keep_single tie requires per-vertex membership order"))
        }
    }
    let affected=selected.len();
    let mut changed=0;
    for idx in indexes {
        let g=&mut groups[idx];
        let max=g.weights.iter().filter(|(v,_)|selected.contains(v)).map(|&(_,w)|w).fold(0.,f32::max);
        let mut missing=if op=="invert"&&assign{selected.clone()}else{BTreeSet::new()};
        g.weights.retain_mut(|(v,w)|{
            if !selected.contains(v){return true}
            missing.remove(v);
            let old=*w;
            let new=match op{
                "levels"=>(gain*(old+offset)).clamp(0.,1.),
                "quantize"=>((old*steps+0.5).floor()/steps).clamp(0.,1.),
                "normalize" if max>0.=>old/max,
                "invert"=>1.-old,
                _=>old,
            };
            if (op=="clean" && old<=limit && (!keep || members[*v as usize]>1)) || (op=="invert" && remove && new==0.) {
                members[*v as usize]-=1; changed+=1; return false
            }
            if new!=old{*w=new;changed+=1}
            true
        });
        for v in missing{g.weights.push((v,1.)); changed+=1;}
    }
    Ok((changed,affected))
}
