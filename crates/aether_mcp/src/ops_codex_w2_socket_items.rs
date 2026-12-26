//! Native ordered dynamic socket editor on A3's actual catalog Graph.
//! A collection is part of the only editor graph representation, not a second
//! list of fake counters. Stable Graph wire identifiers remain unchanged.
use crate::AetherEngine;
use aether_core::AetherError;
use aether_nodes::{CatalogValue,catalog_graph::{Graph,Op,Binding,Wire,Kind,SocketItemCollection,ItemMove}};
use serde::{Deserialize,Serialize};
use serde_json::{json,Value};
use std::collections::{BTreeMap,BTreeSet};

pub const OPERATORS:&[&str]=&[
    "node.closure_input_item_move","node.closure_output_item_move","node.closure_to_list_item_move",
    "node.evaluate_closure_input_item_move","node.evaluate_closure_output_item_move","node.field_to_grid_item_move",
    "node.field_to_list_item_move","node.foreach_geometry_element_zone_generation_item_move",
    "node.foreach_geometry_element_zone_input_item_move","node.foreach_geometry_element_zone_main_item_move",
    "node.sample_attribute_items_item_move"];
pub fn supports_operator(id:&str)->bool{OPERATORS.contains(&id)}
pub fn explicit_history(id:&str,p:&Value)->bool{
    matches!(id,"ed.undo"|"ed.redo")&&p.get("editor").and_then(Value::as_str)==Some("SOCKET_ITEMS")
}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct BoundCollection{owner:String,collection:String,items:SocketItemCollection}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct EditorGraph{
    graph:Graph,
    /// Unlinked sockets still have types even though the eval Graph only stores
    /// bindings (literal or wire) for populated inputs.
    input_types:BTreeMap<String,BTreeMap<String,Kind>>,
    collections:Vec<BoundCollection>,
    pairs:BTreeMap<String,String>,
    active_node:String,
}
#[derive(Clone,Debug)]
struct Step{before:Option<EditorGraph>,after:Option<EditorGraph>}
#[derive(Clone,Debug,Default)]
pub struct SocketEditorSession{
    graphs:BTreeMap<String,EditorGraph>,
    undo:BTreeMap<String,Vec<Step>>,redo:BTreeMap<String,Vec<Step>>
}
fn err(v:impl Into<String>)->AetherError{AetherError::InvalidInput(v.into())}
fn keys(p:&Value,allowed:&[&str])->Result<(),AetherError>{
    for k in p.as_object().ok_or_else(||err("Expected native socket editor arguments"))?.keys(){
        if !allowed.contains(&k.as_str()){return Err(err(format!("Unsupported socket editor parameter {k}")))}
    }Ok(())
}
fn name(p:&Value,max:usize)->Result<&str,AetherError>{
    p.as_str().filter(|v|!v.is_empty()&&v.len()<=max&&!v.contains('\0')).ok_or_else(||err("Explicit valid socket editor name required"))
}
fn schema(id:&str)->Result<(&'static str,&'static str),AetherError>{
    Ok(match id{
        "node.closure_input_item_move"=>("NodeClosureOutput","input_items"),
        "node.closure_output_item_move"=>("NodeClosureOutput","output_items"),
        "node.closure_to_list_item_move"=>("GeometryNodeClosureToList","list_items"),
        "node.evaluate_closure_input_item_move"=>("NodeEvaluateClosure","input_items"),
        "node.evaluate_closure_output_item_move"=>("NodeEvaluateClosure","output_items"),
        "node.field_to_grid_item_move"=>("GeometryNodeFieldToGrid","grid_items"),
        "node.field_to_list_item_move"=>("GeometryNodeFieldToList","list_items"),
        "node.foreach_geometry_element_zone_generation_item_move"=>("GeometryNodeForeachGeometryElementOutput","generation_items"),
        "node.foreach_geometry_element_zone_input_item_move"=>("GeometryNodeForeachGeometryElementOutput","input_items"),
        "node.foreach_geometry_element_zone_main_item_move"=>("GeometryNodeForeachGeometryElementOutput","main_items"),
        "node.sample_attribute_items_item_move"=>("ShaderNodeRaycast","sample_attribute_items"),
        _=>return Err(err("Unsupported socket collection operator"))
    })
}
fn node_type<'a>(g:&'a EditorGraph,id:&str)->Result<&'a str,AetherError>{
    let n=g.graph.nodes.iter().find(|n|n.id==id).ok_or_else(||err("Node ID absent from editor graph"))?;
    match &n.operation{
        Op::Catalog{bl_idname,..}=>Ok(bl_idname),
        _=>Err(err("Only explicit catalog nodes supported in socket editor graph"))
    }
}
fn output_kind(g:&EditorGraph,id:&str,port:&str)->Result<Kind,AetherError>{
    let n=g.graph.nodes.iter().find(|n|n.id==id).ok_or_else(||err("Wire source node missing"))?;
    let Op::Catalog{outputs,..}=&n.operation else{return Err(err("Unsupported socket graph output context"))};
    outputs.get(port).map(|p|p.kind).ok_or_else(||err("Unknown source socket identifier"))
}
fn wire_kind(g:&EditorGraph,w:&Wire)->Result<Kind,AetherError>{
    match &w.node{
        Some(n)=>output_kind(g,n,&w.port),
        None=>g.graph.inputs.get(&w.port).copied().ok_or_else(||err("Unknown graph interface input wire"))
    }
}
fn literal_kind(v:&CatalogValue)->Result<Kind,AetherError>{
    Ok(match v{
        CatalogValue::Float(x) if x.is_finite()=>Kind::Float,
        CatalogValue::Int(_)=>Kind::Int,CatalogValue::Bool(_)=>Kind::Bool,CatalogValue::Text(_)=>Kind::Text,
        CatalogValue::Vec3(v) if v.iter().all(|v|v.is_finite())=>Kind::Vec3,
        CatalogValue::Quat(v) if v.iter().all(|v|v.is_finite())=>Kind::Quat,
        CatalogValue::Matrix4(v) if v.iter().all(|v|v.is_finite())=>Kind::Matrix4,
        CatalogValue::Color(v) if v.iter().all(|v|v.is_finite())=>Kind::Color,
        CatalogValue::List{..}=>Kind::List,CatalogValue::Geometry(_)=>Kind::Geometry,
        CatalogValue::Grid{..}=>Kind::Grid,CatalogValue::Instances{..}=>Kind::Instances,
        CatalogValue::Bytes(_)=>Kind::Bytes,CatalogValue::Bundle(_)=>Kind::Bundle,
        _=>return Err(err("Unrepresented or nonfinite editor graph literal"))
    })
}
fn side_kind(g:&EditorGraph,node:&str,dir:&str,port:&str)->Result<Kind,AetherError>{
    if dir=="OUT"{return output_kind(g,node,port)}
    if dir=="IN"{return g.input_types.get(node).and_then(|v|v.get(port)).copied().ok_or_else(||err("Unknown typed input socket identifier"))}
    Err(err("Dynamic side must be nodeid:IN or nodeid:OUT"))
}
fn expected_kind(owner_ty:&str,dir:&str,item_kind:Kind,structure:Option<&str>)->Kind{
    if owner_ty=="GeometryNodeFieldToGrid"&&dir=="OUT"{return Kind::Grid}
    if matches!(owner_ty,"GeometryNodeFieldToList"|"GeometryNodeClosureToList")&&dir=="OUT"{return Kind::List}
    if owner_ty=="ShaderNodeRaycast"&&dir=="IN"{return Kind::Text}
    if structure==Some("LIST"){return Kind::List}
    item_kind
}
fn required_sides(g:&EditorGraph,b:&BoundCollection,ty:&str)->Result<BTreeMap<String,&'static str>,AetherError>{
    let owner=&b.owner;
    let pair=||g.pairs.iter().find(|(_,o)|*o==owner).map(|(i,_)|i.as_str()).ok_or_else(||err("Required real paired zone node missing"));
    let mut m=BTreeMap::new();
    let mut add=|n:&str,dir:&str,prefix:&'static str|{m.insert(format!("{n}:{dir}"),prefix);};
    match (ty,b.collection.as_str()){
        ("NodeClosureOutput","input_items")=>add(pair()?,"OUT","Item_"),
        ("NodeClosureOutput","output_items")=>add(owner,"IN","Item_"),
        ("GeometryNodeClosureToList","list_items")=>add(owner,"OUT","List_"),
        ("NodeEvaluateClosure","input_items")=>add(owner,"IN","Item_"),
        ("NodeEvaluateClosure","output_items")=>add(owner,"OUT","Item_"),
        ("GeometryNodeFieldToGrid","grid_items")=>{add(owner,"IN","Field_");add(owner,"OUT","Grid_");}
        ("GeometryNodeFieldToList","list_items")=>{add(owner,"IN","Field_");add(owner,"OUT","List_");}
        ("GeometryNodeForeachGeometryElementOutput","generation_items")=>{add(owner,"IN","Generation_");add(owner,"OUT","Generation_");}
        ("GeometryNodeForeachGeometryElementOutput","input_items")=>{add(pair()?,"IN","Input_");add(pair()?,"OUT","Input_");}
        ("GeometryNodeForeachGeometryElementOutput","main_items")=>{add(owner,"IN","Main_");add(owner,"OUT","Main_");}
        ("ShaderNodeRaycast","sample_attribute_items")=>{add(owner,"IN","Value_");add(owner,"OUT","Attribute_");}
        _=>return Err(err("Unsupported dynamic socket collection context"))
    }
    Ok(m)
}
fn raw_item_kind(t:&str)->Result<Kind,AetherError>{
    Ok(match t{"FLOAT"=>Kind::Float,"INT"=>Kind::Int,"BOOLEAN"|"BOOL"=>Kind::Bool,
        "VECTOR"|"FLOAT_VECTOR"=>Kind::Vec3,"STRING"=>Kind::Text,"RGBA"|"COLOR"|"FLOAT_COLOR"=>Kind::Color,
        "ROTATION"=>Kind::Quat,"MATRIX"=>Kind::Matrix4,"GEOMETRY"=>Kind::Geometry,
        _=>return Err(err("Unsupported explicit dynamic socket type"))})
}
fn validate(e:&AetherEngine,tree:&str,g:&EditorGraph)->Result<(),AetherError>{
    if e.node_trees.contains_key(tree){return Err(err("Native catalog editor tree name collides with legacy node tree"))}
    if g.graph.nodes.len()>128||g.collections.len()>64||g.input_types.len()>128||g.pairs.len()>64||g.graph.inputs.len()>64||g.graph.outputs.len()>64{
        return Err(err("Socket editor graph exceeds bounded explicit context"))
    }
    let mut ids=BTreeSet::new();
    for n in &g.graph.nodes{
        if n.id.is_empty()||n.id.len()>63||!n.id.chars().all(|c|c.is_ascii_alphanumeric()||matches!(c,'_'|'-'|'.'))||!ids.insert(n.id.as_str()){
            return Err(err("Invalid/duplicate stable editor node ID"))
        }
        let Op::Catalog{bl_idname,outputs}=&n.operation else{return Err(err("Editor graph supports explicit catalog nodes only"))};
        if bl_idname.is_empty()||bl_idname.len()>128||outputs.len()>128||n.sockets.len()>128||
            outputs.keys().any(|k|k.is_empty()||k.len()>128){return Err(err("Invalid or oversized catalog node schema"))}
    }
    node_type(g,&g.active_node)?;
    for (n,ports) in &g.input_types{
        if !ids.contains(n.as_str())||ports.len()>128||ports.keys().any(|k|k.is_empty()||k.len()>128){return Err(err("Invalid typed input schema"))}
    }
    for n in &g.graph.nodes{
        for(port,binding) in &n.sockets{
            let expected=side_kind(g,&n.id,"IN",port)?;
            let found=match binding{Binding::Literal(v)=>literal_kind(v)?,Binding::Link(w)=>wire_kind(g,w)?};
            if expected!=found{return Err(err("Typed editor graph wire/literal mismatch"))}
        }
    }
    for w in g.graph.outputs.values(){wire_kind(g,w)?;}
    let mut paired_outputs=BTreeSet::new();
    for (input,output) in &g.pairs{
        let types=(node_type(g,input)?,node_type(g,output)?);
        if !matches!(types,("NodeClosureInput","NodeClosureOutput")|("GeometryNodeForeachGeometryElementInput","GeometryNodeForeachGeometryElementOutput"))
            || !paired_outputs.insert(output){return Err(err("Invalid or duplicate explicit node zone pair"))}
    }
    let mut collections=BTreeSet::new();let mut endpoints=BTreeSet::new();
    for b in &g.collections{
        let ty=node_type(g,&b.owner)?;
        if !OPERATORS.iter().any(|id|schema(id).is_ok_and(|(t,c)|ty==t&&b.collection==c))||!collections.insert((&b.owner,&b.collection)){
            return Err(err("Collection does not match actual catalog node type or is duplicated"))
        }
        b.items.validate()?;
        let sides=required_sides(g,b,ty)?;
        let primary=match (ty,b.collection.as_str()){
            ("GeometryNodeClosureToList","list_items")=>"List_",
            ("GeometryNodeFieldToGrid","grid_items")|("GeometryNodeFieldToList","list_items")=>"Field_",
            ("GeometryNodeForeachGeometryElementOutput","generation_items")=>"Generation_",
            ("GeometryNodeForeachGeometryElementOutput","input_items")=>"Input_",
            ("GeometryNodeForeachGeometryElementOutput","main_items")=>"Main_",
            ("ShaderNodeRaycast","sample_attribute_items")=>"Attribute_",
            _=>"Item_"
        };
        if b.items.prefix!=primary{return Err(err("Collection primary identifier prefix does not match type"))}
        for item in &b.items.items{
            let tag=item.socket_type.as_deref().ok_or_else(||err("Explicit dynamic socket type metadata required"))?;
            if raw_item_kind(tag)?!=item.kind{return Err(err("Dynamic raw socket type and typed item mismatch"))}
            if item.socket_identifiers.len()!=sides.len()||!sides.iter().all(|(side,prefix)|item.socket_identifiers.get(side).is_some_and(|id|*id==format!("{prefix}{}",item.id))){
                return Err(err("Explicit full stable dynamic socket identities required"))
            }
            for (side,port) in &item.socket_identifiers{
                let (node,dir)=side.rsplit_once(':').ok_or_else(||err("Dynamic side must name actual node and IN/OUT"))?;
                if node!=b.owner&&!g.pairs.get(node).is_some_and(|o|o==&b.owner){
                    return Err(err("Dynamic side addresses unrelated node"))
                }
                if !endpoints.insert((node,dir,port.as_str())){return Err(err("Duplicate dynamic socket identifier in same node/side"))}
                let actual=side_kind(g,node,dir,port)?;
                let expected=expected_kind(ty,dir,item.kind,item.structure_type.as_deref());
                if actual!=expected{return Err(err(format!("Dynamic socket side {side}:{port} type mismatch")))}
            }
        }
    }
    Ok(())
}
fn same(a:&Option<EditorGraph>,b:&Option<EditorGraph>)->Result<bool,AetherError>{
    Ok(serde_json::to_value(a).map_err(|e|err(e.to_string()))?==serde_json::to_value(b).map_err(|e|err(e.to_string()))?)
}
fn put(s:&mut SocketEditorSession,tree:&str,value:Option<EditorGraph>){
    if let Some(v)=value{s.graphs.insert(tree.into(),v);}else{s.graphs.remove(tree);}
}
fn remember(s:&mut SocketEditorSession,tree:&str,before:Option<EditorGraph>,after:Option<EditorGraph>)->Result<bool,AetherError>{
    if same(&before,&after)?{return Ok(false)}
    put(s,tree,after.clone());s.redo.remove(tree);
    let list=s.undo.entry(tree.into()).or_default();list.push(Step{before,after});
    if list.len()>4{list.remove(0);}
    Ok(true)
}
fn inspect(s:&SocketEditorSession,tree:&str)->Result<Value,AetherError>{
    let g=s.graphs.get(tree).ok_or_else(||err("Socket editor graph absent"))?;
    let mut c=Vec::new();
    for col in &g.collections{
        let mut ordered=BTreeMap::<String,Vec<String>>::new();
        for i in &col.items.items{
            for(side,port)in &i.socket_identifiers{ordered.entry(side.clone()).or_default().push(port.clone());}
        }
        c.push(json!({"owner":col.owner,"collection":col.collection,"items":col.items,"active_index":col.items.active_index()?,
            "ordered_ports":ordered}));
    }
    Ok(json!({"tree":tree,"graph":g.graph,"input_types":g.input_types,"pairs":g.pairs,"active_node":g.active_node,
        "collections":c,"undo_depth":s.undo.get(tree).map_or(0,Vec::len),"redo_depth":s.redo.get(tree).map_or(0,Vec::len),
        "backend":"rust_native","limits":"Native catalog graph editor socket order and stable typed wire identities; unsupported node computation not implied"}))
}
pub fn tool(e:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    let tree=name(&p["tree"],63)?;
    if id=="node.socket_graph_inspect"{
        keys(p,&["tree"])?;let s=&e.w152.w2_socket_graphs;let g=s.graphs.get(tree).ok_or_else(||err("Socket editor graph absent"))?;
        validate(e,tree,g)?;return inspect(s,tree)
    }
    if id!="node.socket_graph_configure"{return Err(err("Unknown socket editor tool"))}
    keys(p,&["tree","editor_graph","replace"])?;
    if e.tx.is_active(){return Err(err("Socket editor history cannot mix with scene transaction"))}
    if p.get("replace").is_some_and(|v|!v.is_boolean()){return Err(err("replace must be boolean"))}
    if p["editor_graph"].to_string().len()>2_000_000{return Err(err("Socket editor input byte budget exceeded"))}
    let g:EditorGraph=serde_json::from_value(p["editor_graph"].clone()).map_err(|e|err(format!("Invalid native editor graph: {e}")))?;
    validate(e,tree,&g)?;
    let s=&mut e.w152.w2_socket_graphs;let before=s.graphs.get(tree).cloned();
    if before.is_some()&&p.get("replace").and_then(Value::as_bool)!=Some(true){return Err(err("Explicit replace:true required for an existing editor graph"))}
    if before.is_none()&&s.graphs.len()>=8{return Err(err("Editor graph count budget exceeded"))}
    let names:BTreeSet<_>=s.graphs.keys().chain(s.undo.keys()).chain(s.redo.keys()).collect();
    if names.len()>=16&&!names.iter().any(|n|n.as_str()==tree){return Err(err("Editor graph history-name budget exceeded"))}
    remember(s,tree,before,Some(g))?;inspect(s,tree)
}
fn history(e:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    keys(p,&["editor","tree"])?;
    if e.tx.is_active(){return Err(err("Socket editor history cannot mix with scene transaction"))}
    let tree=name(&p["tree"],63)?;
    let s=&e.w152.w2_socket_graphs;let undo=id=="ed.undo";
    let step=if undo{s.undo.get(tree).and_then(|l|l.last())}else{s.redo.get(tree).and_then(|l|l.last())}.cloned()
        .ok_or_else(||err("Socket editor history empty"))?;
    let (expect,restore)=if undo{(&step.after,step.before.clone())}else{(&step.before,step.after.clone())};
    let now=s.graphs.get(tree).cloned();
    if !same(&now,expect)?{return Err(err("Socket editor history stale"))}
    if let Some(g)=&restore{validate(e,tree,g)?;}
    let s=&mut e.w152.w2_socket_graphs;put(s,tree,restore);
    if undo{s.undo.get_mut(tree).unwrap().pop();s.redo.entry(tree.into()).or_default().push(step);}
    else{s.redo.get_mut(tree).unwrap().pop();s.undo.entry(tree.into()).or_default().push(step);}
    Ok(json!({"op":id,"editor":"SOCKET_ITEMS","tree":tree,"restored":true,"backend":"rust_native"}))
}
pub fn execute(e:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    if explicit_history(id,p){return history(e,id,p)}
    let (ty,collection)=schema(id)?;
    keys(p,&["tree","node_id","node_identifier","direction","from_index","to_index"])?;
    if e.tx.is_active(){return Err(err("Socket editor history cannot mix with scene transaction"))}
    let tree=p.get("tree").ok_or_else(||err("No headless implementation: explicit socket editor graph context required")).and_then(|v|name(v,63))?;
    let before=e.w152.w2_socket_graphs.graphs.get(tree).cloned().ok_or_else(||err("Socket editor graph absent"))?;
    validate(e,tree,&before)?;
    if p.get("node_id").is_some()&&p.get("node_identifier").is_some(){return Err(err("Conflicting explicit node references"))}
    let requested=if let Some(v)=p.get("node_id"){name(v,63)?.to_owned()}
        else if let Some(v)=p.get("node_identifier"){v.as_u64().filter(|x|*x<=i32::MAX as u64).ok_or_else(||err("Invalid node_identifier"))?.to_string()}
        else{before.active_node.clone()};
    let owner=before.pairs.get(&requested).cloned().unwrap_or(requested);
    if node_type(&before,&owner)?!=ty{return Err(err("Active/explicit node does not own this collection"))}
    let mut after=before.clone();
    let b=after.collections.iter_mut().find(|b|b.owner==owner&&b.collection==collection).ok_or_else(||err("Active ordered socket collection absent"))?;
    let changed=if p.get("from_index").is_some()||p.get("to_index").is_some(){
        if p.get("direction").is_some(){return Err(err("Cannot combine direction with from_index/to_index"))}
        let from=p.get("from_index").ok_or_else(||err("Both from_index and to_index required"))?
            .as_u64().and_then(|x|usize::try_from(x).ok()).ok_or_else(||err("from_index must be a non-negative integer"))?;
        let to=p.get("to_index").ok_or_else(||err("Both from_index and to_index required"))?
            .as_u64().and_then(|x|usize::try_from(x).ok()).ok_or_else(||err("to_index must be a non-negative integer"))?;
        b.items.move_index(from,to)?
    }else{
        let direction=match p.get("direction"){None=>ItemMove::Up,Some(v)=>match v.as_str(){Some("UP")=>ItemMove::Up,Some("DOWN")=>ItemMove::Down,_=>return Err(err("Invalid item move direction"))}};
        b.items.move_active(direction)?
    };
    validate(e,tree,&after)?;
    let s=&mut e.w152.w2_socket_graphs;
    if changed{remember(s,tree,Some(before),Some(after))?;}
    Ok(json!({"op":id,"tree":tree,"owner":owner,"collection":collection,"changed":changed,"status":"FINISHED","state":inspect(s,tree)?,
        "backend":"rust_native"}))
}


pub fn configure_schema()->Value{
    let item=json!({"type":"object","required":["id","name","kind","socket_type","socket_identifiers"],"properties":{
        "id":{"type":"integer"},"name":{"type":"string"},"kind":{"enum":["Float","Int","Bool","Text","Vec3","Quat","Matrix4","Color","Geometry","Grid","Instances","Bytes","Bundle","List"]},
        "socket_type":{"type":"string"},"structure_type":{"type":["string","null"]},"domain":{"type":["string","null"]},
        "socket_identifiers":{"type":"object","additionalProperties":{"type":"string"}}}});
    let ordered=json!({"type":"object","required":["prefix","items","next_identifier","active"],"properties":{"prefix":{"type":"string"},
        "items":{"type":"array","items":item},"next_identifier":{"type":"integer"},"active":{"type":["integer","null"]}}});
    let collection=json!({"type":"object","required":["owner","collection","items"],"properties":{"owner":{"type":"string"},"collection":{"type":"string"},"items":ordered}});
    let graph=json!({"type":"object","required":["inputs","nodes","outputs"],"properties":{"inputs":{"type":"object"},"nodes":{"type":"array"},"outputs":{"type":"object"}}});
    let editor=json!({"type":"object","required":["graph","input_types","collections","pairs","active_node"],
        "properties":{"graph":graph,"input_types":{"type":"object"},"collections":{"type":"array","items":collection},"pairs":{"type":"object"},"active_node":{"type":"string"}}});
    json!({"type":"object","required":["tree","editor_graph"],"properties":{"tree":{"type":"string"},"editor_graph":editor,"replace":{"type":"boolean"}}})
}
