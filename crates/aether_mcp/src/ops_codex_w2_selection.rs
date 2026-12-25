//! Top-level object and node editor state with bounded selection history.
//! No projection/GPU visibility claims; view-layer subset is explicit.
use crate::AetherEngine;
use aether_core::{AetherError,ObjectId};
use serde_json::{json,Value};
use std::collections::BTreeSet;
pub const OPERATORS:&[&str]=&["object.select_all","object.hide_view_set","object.hide_view_clear","node.select_all"];
pub fn supports_operator(id:&str)->bool{OPERATORS.contains(&id)}
pub fn explicit_history(id:&str,p:&Value)->bool{
    matches!(id,"ed.undo"|"ed.redo") && matches!(p.get("editor").and_then(Value::as_str),Some("OBJECT"|"NODE"))
}
#[derive(Debug,Clone,PartialEq,Eq)]
struct ObjectState{
    identity:Vec<(ObjectId,String,String)>,
    selected:BTreeSet<String>,outliner:BTreeSet<String>,hidden:BTreeSet<String>,
    hidden_collections:BTreeSet<String>,disabled_collections:BTreeSet<String>,excluded_collections:BTreeSet<String>,
}
#[derive(Debug,Clone,PartialEq,Eq)]
struct NodeState{tree:String,identity:Vec<String>,links:Vec<(String,String,String,String)>,selected:BTreeSet<String>}
#[derive(Debug,Clone)]
struct Step<T>{before:T,after:T}
#[derive(Debug,Clone,Default)]
pub struct SelectionHistory{
    objects:Vec<Step<ObjectState>>,objects_redo:Vec<Step<ObjectState>>,
    nodes:Vec<Step<NodeState>>,nodes_redo:Vec<Step<NodeState>>,
}
fn err(v:impl Into<String>)->AetherError{AetherError::InvalidInput(v.into())}
fn keys(p:&Value,allowed:&[&str])->Result<(),AetherError>{
    for k in p.as_object().ok_or_else(||err("Expected parameter object"))?.keys(){
        if !allowed.contains(&k.as_str()){return Err(err(format!("Unsupported editor parameter {k}")))}
    }
    Ok(())
}
fn bool_param(p:&Value,k:&str,d:bool)->Result<bool,AetherError>{
    p.get(k).map(|v|v.as_bool().ok_or_else(||err(format!("{k} must be Boolean")))).unwrap_or(Ok(d))
}
fn select_action(p:&Value)->Result<&str,AetherError>{
    let action=match p.get("action"){None=>"TOGGLE",Some(v)=>v.as_str().ok_or_else(||err("Selection action must be enum string"))?};
    if !matches!(action,"TOGGLE"|"SELECT"|"DESELECT"|"INVERT"){return Err(err("Invalid selection action"))}
    Ok(action)
}
fn object_state(e:&AetherEngine)->Result<ObjectState,AetherError>{
    let identity:Vec<_>=e.scene.objects.values().map(|o|(o.id,o.name.clone(),o.collection.clone())).collect();
    let names:BTreeSet<_>=identity.iter().map(|x|x.1.clone()).collect();
    if names.len()!=identity.len()||identity.len()>100_000{return Err(err("Object selection requires unique bounded names"))}
    Ok(ObjectState{identity,selected:e.w152.selected_objects.clone(),outliner:e.w149.outliner.selected_objects.clone(),
        hidden:e.w142.hidden_objects.clone(),hidden_collections:e.w149.outliner.hidden_collections.clone(),
        disabled_collections:e.w149.outliner.disabled_collections.clone(),excluded_collections:e.w149.outliner.excluded_collections.clone()})
}
fn apply_objects(e:&mut AetherEngine,s:ObjectState){
    e.w152.selected_objects=s.selected;
    e.w149.outliner.selected_objects=s.outliner;
    e.w142.hidden_objects=s.hidden;
}
fn node_state(e:&AetherEngine,tree:&str)->Result<NodeState,AetherError>{
    let t=e.node_trees.get(tree).ok_or_else(||AetherError::NotFound(format!("Node tree {tree}")))?;
    let identity:Vec<_>=t.nodes.iter().map(|n|n.id.clone()).collect();
    let names:BTreeSet<_>=identity.iter().collect();
    if names.len()!=identity.len()||identity.len()>100_000{return Err(err("Node selection requires unique bounded node IDs"))}
    Ok(NodeState{tree:tree.into(),identity,links:t.links.iter().map(|l|(
        l.from_node.clone(),l.from_socket.clone(),l.to_node.clone(),l.to_socket.clone())).collect(),
        selected:e.w152.w2_selected_nodes.get(tree).cloned().unwrap_or_default()})
}
fn apply_nodes(e:&mut AetherEngine,s:NodeState){
    if s.selected.is_empty(){e.w152.w2_selected_nodes.remove(&s.tree);}
    else{e.w152.w2_selected_nodes.insert(s.tree,s.selected);}
}
fn perform_action(selected:&mut BTreeSet<String>,visible:&BTreeSet<String>,action:&str){
    let action=if action=="TOGGLE"{if selected.is_disjoint(visible){"SELECT"}else{"DESELECT"}}else{action};
    match action{
        "SELECT"=>selected.extend(visible.iter().cloned()),
        "DESELECT"=>selected.retain(|n|!visible.contains(n)),
        "INVERT"=>for n in visible{if !selected.remove(n){selected.insert(n.clone());}},
        _=>unreachable!(),
    }
}
fn object_operation(e:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    let mode=&e.w142.object_mode;
    if (!mode.is_empty()&&mode!="OBJECT")||e.w142.pose_mode{
        return Err(err("Object mode selection requires Object mode"))
    }
    keys(p,match id{"object.select_all"=>&["action","sync_outliner"][..],
        "object.hide_view_set"=>&["unselected","sync_outliner"][..],
        _=>&["select","sync_outliner"][..]})?;
    let sync=bool_param(p,"sync_outliner",true)?;
    let before=object_state(e)?;
    let mut after=before.clone();
    let all:BTreeSet<_>=before.identity.iter().map(|x|x.1.clone()).collect();
    // Deleted objects can leave name-based legacy state. Refuse rather than
    // restore dangling names through undo or accidentally select a new duplicate.
    if !before.selected.is_subset(&all)||!before.hidden.is_subset(&all){return Err(err("Stale object selection/visibility state"))}
    if !before.selected.is_disjoint(&before.hidden){return Err(err("Hidden objects cannot remain selected"))}
    let visible:BTreeSet<_>=before.identity.iter().filter(|(_,name,col)|!before.hidden.contains(name)
        &&!before.hidden_collections.contains(col)&&!before.disabled_collections.contains(col)
        &&!before.excluded_collections.contains(col)).map(|(_,n,_)|n.clone()).collect();
    let visible_count=visible.len();
    let affected;
    match id{
        "object.select_all"=>{
            let action=select_action(p)?;
            perform_action(&mut after.selected,&visible,action);
            affected=after.selected.symmetric_difference(&before.selected).count();
        }
        "object.hide_view_set"=>{
            let unselected=bool_param(p,"unselected",false)?;
            let to_hide:BTreeSet<_>=visible.iter().filter(|n|after.selected.contains(*n)!=unselected).cloned().collect();
            affected=to_hide.len();
            after.hidden.extend(to_hide.iter().cloned());
            after.selected.retain(|n|!to_hide.contains(n));
        }
        "object.hide_view_clear"=>{
            let select=bool_param(p,"select",true)?;
            // Excluded collections are absent from this view layer. Preserve
            // their hidden flag until a view-layer context explicitly includes them.
            let reveal:BTreeSet<_>=before.identity.iter().filter(|(_,n,c)|before.hidden.contains(n)
                &&!before.excluded_collections.contains(c)).map(|(_,n,_)|n.clone()).collect();
            affected=reveal.len();
            if select{after.selected.extend(reveal.iter().cloned());}
            after.hidden.retain(|n|!reveal.contains(n));
        }
        _=>unreachable!(),
    }
    if sync{after.outliner=after.selected.clone();}
    let changed=after.selected!=before.selected||after.hidden!=before.hidden;
    // Outliner synchronization is a result of a real operation, not a way to
    // turn a cancelled no-op into an unrelated state mutation.
    if !changed{after.outliner=before.outliner.clone();}
    if changed{
        apply_objects(e,after.clone());
        let h=&mut e.w152.w2_selection_history;h.objects_redo.clear();
        h.objects.push(Step{before,after:after.clone()});
        if h.objects.len()>16{h.objects.remove(0);}
    }
    let status=if changed{"FINISHED"}else if id=="object.select_all"&&visible_count==0{"PASS_THROUGH"}else{"CANCELLED"};
    Ok(json!({"op":id,"object_count":all.len(),"selected":after.selected,
        "hidden_objects":after.hidden,"affected":affected,"changed":changed,"status":status,"backend":"rust_native"}))
}
fn node_operation(e:&mut AetherEngine,p:&Value)->Result<Value,AetherError>{
    keys(p,&["tree","action"])?;
    let tree=match p.get("tree"){Some(v)=>v.as_str().ok_or_else(||err("tree must be a name"))?,None=>"GeometryNodes"};
    let action=select_action(p)?;
    let before=node_state(e,tree)?;
    let mut after=before.clone();
    let ids:BTreeSet<_>=before.identity.iter().cloned().collect();
    if !before.selected.is_subset(&ids){return Err(err("Stale node selection"))}
    perform_action(&mut after.selected,&ids,action);
    let changed=after.selected!=before.selected;
    if changed{
        apply_nodes(e,after.clone());
        let h=&mut e.w152.w2_selection_history;h.nodes_redo.clear();
        h.nodes.push(Step{before,after:after.clone()});
        if h.nodes.len()>16{h.nodes.remove(0);}
    }
    Ok(json!({"op":"node.select_all","tree":tree,"node_count":ids.len(),"selected":after.selected,
        "changed":changed,"status":"FINISHED","backend":"rust_native"}))
}
fn history(e:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    keys(p,&["editor"])?;
    let editor=p["editor"].as_str().ok_or_else(||err("Invalid editor"))?;
    let undo=id=="ed.undo";
    if editor=="OBJECT" {
        let h=&e.w152.w2_selection_history;
        let s=if undo{h.objects.last()}else{h.objects_redo.last()}.cloned().ok_or_else(||err("Object editor history empty"))?;
        let (expected,restore)=if undo{(&s.after,s.before.clone())}else{(&s.before,s.after.clone())};
        if object_state(e)?!=*expected{return Err(err("Object editor history stale"))}
        apply_objects(e,restore);
        let h=&mut e.w152.w2_selection_history;
        if undo{h.objects.pop();h.objects_redo.push(s);}else{h.objects_redo.pop();h.objects.push(s);}
    }else{
        let h=&e.w152.w2_selection_history;
        let s=if undo{h.nodes.last()}else{h.nodes_redo.last()}.cloned().ok_or_else(||err("Node editor history empty"))?;
        let (expected,restore)=if undo{(&s.after,s.before.clone())}else{(&s.before,s.after.clone())};
        if node_state(e,&expected.tree)?!=*expected{return Err(err("Node editor history stale"))}
        apply_nodes(e,restore);
        let h=&mut e.w152.w2_selection_history;
        if undo{h.nodes.pop();h.nodes_redo.push(s);}else{h.nodes_redo.pop();h.nodes.push(s);}
    }
    Ok(json!({"op":id,"editor":editor,"restored":true,"backend":"rust_native"}))
}
pub fn execute(e:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    if explicit_history(id,p){return history(e,id,p)}
    if !supports_operator(id){return Err(err("Unsupported selection operator"))}
    if id=="node.select_all"{node_operation(e,p)}else{object_operation(e,id,p)}
}

