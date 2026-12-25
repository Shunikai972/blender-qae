//! Explicit Blender-5.2-style slotted actions: one layer, one keyframe strip, many channelbags.
//! Slot handle is opaque and can be preserved from a serialized action.
use super::{Action,Keyframe,FCurve};
use std::collections::BTreeMap;
#[derive(Clone,Copy,Debug,Eq,PartialEq,Ord,PartialOrd)]
pub struct SlotHandle(pub u32);
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum TargetKind {Object,Armature,Mesh,Camera,Light,Material,Scene,World,ShapeKeys,NodeTree}
impl TargetKind{
 pub fn prefix(self)->&'static str{match self{Self::Object=>"OB",Self::Armature=>"AR",Self::Mesh=>"ME",Self::Camera=>"CA",Self::Light=>"LA",Self::Material=>"MA",Self::Scene=>"SC",Self::World=>"WO",Self::ShapeKeys=>"KE",Self::NodeTree=>"NT"}}
}
#[derive(Clone,Debug)]
pub struct ActionSlot {pub handle:SlotHandle,pub kind:TargetKind,pub display_name:String,pub identifier:String}
#[derive(Clone,Debug)]
struct Layer{pub name:String,strip:Option<BTreeMap<SlotHandle,Action>>}
#[derive(Clone,Debug)]
pub struct SlottedAction {pub name:String,slots:BTreeMap<SlotHandle,ActionSlot>,layer:Option<Layer>,next:u32}
impl SlottedAction {
 pub fn new(name:impl Into<String>)->Self{Self{name:name.into(),slots:BTreeMap::new(),layer:None,next:1}}
 pub fn create_layer(&mut self,name:&str)->Result<(),&'static str>{
    if self.layer.is_some(){return Err("An Action may not have more than one layer");}
    if name.is_empty(){return Err("empty layer name");}
    self.layer=Some(Layer{name:name.into(),strip:None});Ok(())
 }
 pub fn create_keyframe_strip(&mut self)->Result<(),&'static str>{
    let l=self.layer.as_mut().ok_or("Action has no layer")?;
    if l.strip.is_some(){return Err("A layer may not have more than one strip");}
    l.strip=Some(BTreeMap::new());Ok(())
 }
 pub fn layer_name(&self)->Option<&str>{self.layer.as_ref().map(|l|l.name.as_str())}
 pub fn has_keyframe_strip(&self)->bool{self.layer.as_ref().is_some_and(|l|l.strip.is_some())}
 pub fn create_slot(&mut self,kind:TargetKind,name:&str)->Result<SlotHandle,&'static str>{
    while self.slots.contains_key(&SlotHandle(self.next)){
        self.next=self.next.checked_add(1).ok_or("slot handle space exhausted")?;
    }
    let h=SlotHandle(self.next);self.insert_slot(h,kind,name)?;Ok(h)
 }
 /// Caller-supplied handle for imported data. Handles must remain nonzero and unique.
 pub fn insert_slot(&mut self,h:SlotHandle,kind:TargetKind,name:&str)->Result<(),&'static str>{
    if h.0==0||self.slots.contains_key(&h)||name.is_empty()||name.len()>253||name.contains('\0'){return Err("invalid or duplicate slot");}
    let mut display=name.to_string();let mut i=1usize;
    while self.slots.values().any(|s|s.kind==kind&&s.display_name==display){
        display=format!("{name}.{i:03}");i+=1;
        if display.len()>253||i>100_000{return Err("slot name space exhausted");}
    }
    let identifier=format!("{}{}",kind.prefix(),display);
    self.slots.insert(h,ActionSlot{handle:h,kind,display_name:display,identifier});Ok(())
 }
 pub fn slot(&self,h:SlotHandle)->Option<&ActionSlot>{self.slots.get(&h)}
 /// Inspect canonical slots in handle order without mutating binding or channelbag state.
 pub fn slots(&self)->impl Iterator<Item=&ActionSlot> + '_{self.slots.values()}
 pub fn slot_handles(&self)->impl Iterator<Item=SlotHandle> + '_{self.slots.keys().copied()}
 pub fn keyframe(&mut self,h:SlotHandle,path:&str,index:usize,k:Keyframe)->Result<(),&'static str>{
    if !self.slots.contains_key(&h){return Err("action slot not found");}
    if path.is_empty()||![k.frame,k.value,k.handle_left[0],k.handle_left[1],k.handle_right[0],k.handle_right[1]].iter().all(|v|v.is_finite()){
        return Err("invalid action channel or keyframe");
    }
    let action_name=format!("{}:{}",self.name,h.0);
    let bags=self.layer.as_mut().and_then(|l|l.strip.as_mut()).ok_or("missing keyframe strip")?;
    bags.entry(h).or_insert_with(||Action::new(action_name)).set_keyframe(path,index,k);Ok(())
 }
 pub fn channelbag(&self,h:SlotHandle,kind:TargetKind)->Result<Option<&Action>,&'static str>{
    if self.slots.get(&h).map(|s|s.kind)!=Some(kind){return Err("slot is not bound to compatible target kind");}
    Ok(self.layer.as_ref().and_then(|l|l.strip.as_ref()).and_then(|bags|bags.get(&h)))
 }
 pub fn evaluate_vec3(&self,h:SlotHandle,kind:TargetKind,path:&str,frame:f64,base:[f64;3])->Result<[f64;3],&'static str>{
    if !frame.is_finite()||base.iter().any(|v|!v.is_finite()){return Err("invalid sample time or base");}
    Ok(self.channelbag(h,kind)?.map_or(base,|a|a.evaluate_vec3(path,frame,base)))
 }
 fn curve_clone(&self,h:SlotHandle,kind:TargetKind,path:&str,index:usize)->Result<FCurve,&'static str>{
    let a=self.channelbag(h,kind)?.ok_or("source slot has no channelbag")?;
    let mut found=a.fcurves.iter().filter(|c|c.data_path==path&&c.array_index==index);
    let curve=found.next().ok_or("source curve not found")?.clone();
    if found.next().is_some(){return Err("duplicate source curve");}
    Ok(curve)
 }
 fn insert_curve_if_absent(&mut self,h:SlotHandle,kind:TargetKind,path:&str,mut curve:FCurve)->Result<bool,&'static str>{
    if path.is_empty(){return Err("empty destination path");}
    if self.channelbag(h,kind)?.is_some_and(|a|a.fcurves.iter().any(|c|c.data_path==path&&c.array_index==curve.array_index)){
        return Ok(false);
    }
    curve.data_path=path.into();
    let action_name=format!("{}:{}",self.name,h.0);
    // All checks precede mutation. Match Blender action_ensure_channelbag_for_slot:
    // create the single layer/strip only when a validated insertion actually happens.
    let layer=self.layer.get_or_insert_with(||Layer{name:"Layer".into(),strip:None});
    let bags=layer.strip.get_or_insert_with(BTreeMap::new);
    bags.entry(h).or_insert_with(||Action::new(action_name)).fcurves.push(curve);Ok(true)
 }
 /// Copy an authored FCurve between separate actions. Keeps the original and never overwrites
 /// an existing destination channel. Returns true only for actual insertion.
 pub fn copy_curve_from(&mut self,src:&SlottedAction,s:SlotHandle,sk:TargetKind,old_path:&str,index:usize,d:SlotHandle,dk:TargetKind,new_path:&str)->Result<bool,&'static str>{
    let c=src.curve_clone(s,sk,old_path,index)?;
    self.insert_curve_if_absent(d,dk,new_path,c)
 }
 /// Same action, distinct slot channelbags (or different paths in the same slot).
 pub fn copy_curve_between_slots(&mut self,s:SlotHandle,sk:TargetKind,old_path:&str,index:usize,d:SlotHandle,dk:TargetKind,new_path:&str)->Result<bool,&'static str>{
    let c=self.curve_clone(s,sk,old_path,index)?;
    self.insert_curve_if_absent(d,dk,new_path,c)
 }
}
