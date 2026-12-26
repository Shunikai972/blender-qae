//! Explicit runtime RNA bindings. Registry metadata describes available properties,
//! not their backing storage; only registered native callbacks are executable.
use crate::{ancestors,get_property,get_struct,is_subtype_of,RnaPropInfo};
use serde::{Deserialize,Serialize};
use std::collections::{BTreeMap,BTreeSet};

/// Persistent identity reference for Blender RNA `POINTER` / `COLLECTION` entries.
#[derive(Debug,Clone,PartialEq,Eq,Serialize,Deserialize)]
pub struct RnaPointer {
    pub id: Option<u64>,
    pub struct_id: String,
    pub name: String,
}

#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
#[serde(untagged)]
pub enum RnaValue {
    Null,
    Bool(bool), Int(i64), Float(f64), String(String), FloatArray(Vec<f64>),
    Pointer(RnaPointer),
    EnumFlags(BTreeSet<String>),
    Collection(Vec<RnaPointer>),
}

#[derive(Debug,Clone,PartialEq,Eq)]
pub struct UpdateEvent {
    pub struct_id:String,
    pub property_id:String,
    /// Host-defined recalc categories. These are emitted only after atomic commit.
    pub recalc:Vec<String>,
}

type Getter<T>=Box<dyn Fn(&T)->Result<RnaValue,String>+Send+Sync>;
type Setter<T>=Box<dyn Fn(&mut T,RnaValue)->Result<(),String>+Send+Sync>;
type Update<T>=Box<dyn Fn(&mut T)->Result<Vec<String>,String>+Send+Sync>;
pub struct Binding<T> {
    pub array_len:Option<usize>,
    pub get:Getter<T>,
    pub set:Option<Setter<T>>,
    pub update:Option<Update<T>>,
}
type CollectionList<T>=Box<dyn Fn(&T)->Result<Vec<RnaPointer>,String>+Send+Sync>;
type CollectionAdd<T>=Box<dyn Fn(&mut T,RnaPointer)->Result<(),String>+Send+Sync>;
type CollectionRemove<T>=Box<dyn Fn(&mut T,usize)->Result<(),String>+Send+Sync>;
pub struct CollectionBinding<T> {
    pub list:CollectionList<T>,
    pub add:Option<CollectionAdd<T>>,
    pub remove:Option<CollectionRemove<T>>,
    pub update:Option<Update<T>>,
}
/// Optional semantic constraints for RNA bindings that extend metadata not present
/// in the generated flat `RnaPropInfo` table (dynamic array shapes, enum-flag mode,
/// and typed pointer/collection target struct constraints).
#[derive(Debug,Clone,Default,PartialEq,Eq,Serialize,Deserialize)]
pub struct BindingMeta {
    /// Multi-dimensional array shape (e.g. `[3]` for location, `[4, 4]` for matrix_world).
    pub array_shape: Option<Vec<usize>>,
    /// True for Blender `ENUM_FLAG` bitset properties (`use_enum_flag`), false for scalar enums.
    pub is_enum_flag: bool,
    /// Required base RNA struct identifier for `POINTER` or `COLLECTION` items.
    pub pointer_target: Option<String>,
}

pub struct RnaRuntime<T> {
    bindings:BTreeMap<(String,String),Binding<T>>,
    meta:BTreeMap<(String,String),BindingMeta>,
    collections:BTreeMap<(String,String),CollectionBinding<T>>,
    collection_targets:BTreeMap<(String,String),String>,
}
impl<T> Default for RnaRuntime<T> {
    fn default()->Self {
        Self{bindings:BTreeMap::new(),meta:BTreeMap::new(),collections:BTreeMap::new(),collection_targets:BTreeMap::new()}
    }
}
fn property(struct_id:&str,id:&str)->Option<&'static RnaPropInfo>{
    get_property(struct_id,id).or_else(||ancestors(struct_id).into_iter().find_map(|s|get_property(s,id)))
}
impl<T:Clone> RnaRuntime<T> {
    pub fn register(&mut self,struct_id:&str,id:&str,binding:Binding<T>)->Result<(),String>{
        let p=property(struct_id,id).ok_or_else(||format!("Unknown RNA property {struct_id}.{id}"))?;
        if p.readonly && binding.set.is_some(){return Err("Read-only property cannot register setter".into())}
        if binding.array_len.is_some_and(|n|n==0||n>4096) || (binding.array_len.is_some() && p.prop_type!="FLOAT"){
            return Err("Invalid float array binding".into())
        }
        let key=(struct_id.to_owned(),id.to_owned());
        if self.bindings.contains_key(&key){return Err("Duplicate RNA binding".into())}
        self.bindings.insert(key,binding);
        Ok(())
    }
    /// Register a binding with explicit shape, enum-flag distinction, and pointer target subtype.
    pub fn register_with_meta(&mut self,struct_id:&str,id:&str,mut binding:Binding<T>,meta:BindingMeta)->Result<(),String>{
        let p=property(struct_id,id).ok_or_else(||format!("Unknown RNA property {struct_id}.{id}"))?;
        if let Some(ref shape)=meta.array_shape {
            if shape.is_empty() || p.prop_type!="FLOAT" {
                return Err(format!("Invalid array_shape for {struct_id}.{id}"));
            }
            let flat=shape.iter().try_fold(1usize,|acc,&d|if d==0{None}else{acc.checked_mul(d)})
                .filter(|&n|n<=4096)
                .ok_or_else(||format!("Invalid array_shape dimensions for {struct_id}.{id}"))?;
            if let Some(explicit)=binding.array_len {
                if explicit!=flat {return Err(format!("array_len {explicit} != shape product {flat}"))}
            } else {
                binding.array_len=Some(flat);
            }
        }
        if meta.is_enum_flag && p.prop_type!="ENUM" {
            return Err(format!("{struct_id}.{id} is {}, cannot mark as enum flag",p.prop_type));
        }
        if let Some(ref tgt)=meta.pointer_target {
            if p.prop_type!="POINTER" {
                return Err(format!("{struct_id}.{id} is {}, cannot set pointer_target",p.prop_type));
            }
            if get_struct(tgt).is_none() {
                return Err(format!("Unknown pointer target RNA struct '{tgt}'"));
            }
        }
        self.register(struct_id,id,binding)?;
        self.meta.insert((struct_id.to_owned(),id.to_owned()),meta);
        Ok(())
    }
    pub fn binding_meta(&self,struct_id:&str,id:&str)->Option<&BindingMeta>{
        self.meta.get(&(struct_id.to_owned(),id.to_owned()))
            .or_else(||ancestors(struct_id).into_iter().find_map(|base|self.meta.get(&(base.to_owned(),id.to_owned()))))
    }
    fn binding(&self,struct_id:&str,id:&str)->Result<&Binding<T>,String>{
        self.bindings.get(&(struct_id.to_owned(),id.to_owned()))
            .or_else(||ancestors(struct_id).into_iter().find_map(|base|self.bindings.get(&(base.to_owned(),id.to_owned()))))
            .ok_or_else(||format!("No native callback for {struct_id}.{id}"))
    }
    pub fn read(&self,data:&T,struct_id:&str,id:&str)->Result<RnaValue,String>{
        let b=self.binding(struct_id,id)?;
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(||(b.get)(data))).map_err(|_|"RNA getter callback panicked".to_string())?
    }
    /// Validate every property, call setters and their update callbacks in order,
    /// using cloned host data. Publish data and recalc events only on complete success.
    /// Callback implementations must mutate their provided T only (no external side effects).
    pub fn write_batch(&self,data:&mut T,edits:&[(&str,&str,RnaValue)])->Result<Vec<UpdateEvent>,String>{
        if edits.len()>4096{return Err("RNA batch exceeds operation budget".into())}
        let mut stage=data.clone();
        let mut events=Vec::new();
        for (s,id,value) in edits {
            let p=property(s,id).ok_or_else(||format!("Unknown RNA property {s}.{id}"))?;
            if p.readonly {return Err(format!("Read-only RNA property {s}.{id}"))}
            let b=self.binding(s,id)?;
            let set=b.set.as_ref().ok_or_else(||format!("No native setter for {s}.{id}"))?;
            let value=coerce_with_meta(p,b.array_len,self.binding_meta(s,id),value.clone())?;
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(||set(&mut stage,value)))
                .map_err(|_|"RNA setter callback panicked".to_string())??;
            let recalc=match &b.update {
                Some(update)=>std::panic::catch_unwind(std::panic::AssertUnwindSafe(||update(&mut stage)))
                    .map_err(|_|"RNA update callback panicked".to_string())??,
                None=>vec![],
            };
            events.push(UpdateEvent{struct_id:(*s).into(),property_id:(*id).into(),recalc});
        }
        *data=stage;
        Ok(events)
    }
    pub fn register_collection(&mut self,struct_id:&str,id:&str,binding:CollectionBinding<T>)->Result<(),String>{
        let p=property(struct_id,id).ok_or_else(||format!("Unknown RNA property {struct_id}.{id}"))?;
        if p.prop_type!="COLLECTION"{return Err(format!("{struct_id}.{id} is {}, expected COLLECTION",p.prop_type))}
        let key=(struct_id.to_owned(),id.to_owned());
        if self.collections.contains_key(&key){return Err("Duplicate RNA collection binding".into())}
        self.collections.insert(key,binding);
        Ok(())
    }
    /// Register a `COLLECTION` binding that enforces `is_subtype_of(item.struct_id, target_struct_id)`.
    pub fn register_collection_with_target(&mut self,struct_id:&str,id:&str,binding:CollectionBinding<T>,target_struct_id:&str)->Result<(),String>{
        if get_struct(target_struct_id).is_none() {
            return Err(format!("Unknown collection target RNA struct '{target_struct_id}'"));
        }
        self.register_collection(struct_id,id,binding)?;
        self.collection_targets.insert((struct_id.to_owned(),id.to_owned()),target_struct_id.to_owned());
        Ok(())
    }
    fn collection(&self,struct_id:&str,id:&str)->Result<&CollectionBinding<T>,String>{
        self.collections.get(&(struct_id.to_owned(),id.to_owned()))
            .or_else(||ancestors(struct_id).into_iter().find_map(|base|self.collections.get(&(base.to_owned(),id.to_owned()))))
            .ok_or_else(||format!("No collection callback for {struct_id}.{id}"))
    }
    pub fn collection_items(&self,data:&T,struct_id:&str,id:&str)->Result<Vec<RnaPointer>,String>{
        let b=self.collection(struct_id,id)?;
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(||(b.list)(data))).map_err(|_|"RNA collection list callback panicked".to_string())?
    }
    pub fn collection_add(&self,data:&mut T,struct_id:&str,id:&str,item:RnaPointer)->Result<UpdateEvent,String>{
        if get_struct(&item.struct_id).is_none() || item.name.contains('\0'){
            return Err(format!("Invalid RNA collection pointer target '{}'",item.struct_id));
        }
        if let Some(req)=self.collection_targets.get(&(struct_id.to_owned(),id.to_owned()))
            .or_else(||ancestors(struct_id).into_iter().find_map(|base|self.collection_targets.get(&(base.to_owned(),id.to_owned()))))
        {
            if !is_subtype_of(&item.struct_id,req) {
                return Err(format!("Collection {struct_id}.{id} requires subtype of '{req}', got '{}'",item.struct_id));
            }
        }
        let b=self.collection(struct_id,id)?;
        let add=b.add.as_ref().ok_or_else(||format!("Collection {struct_id}.{id} does not support add"))?;
        let mut stage=data.clone();
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(||add(&mut stage,item)))
            .map_err(|_|"RNA collection add callback panicked".to_string())??;
        let recalc=match &b.update {
            Some(update)=>std::panic::catch_unwind(std::panic::AssertUnwindSafe(||update(&mut stage)))
                .map_err(|_|"RNA collection update callback panicked".to_string())??,
            None=>vec![],
        };
        *data=stage;
        Ok(UpdateEvent{struct_id:struct_id.into(),property_id:id.into(),recalc})
    }
    pub fn collection_remove(&self,data:&mut T,struct_id:&str,id:&str,index:usize)->Result<UpdateEvent,String>{
        let b=self.collection(struct_id,id)?;
        let remove=b.remove.as_ref().ok_or_else(||format!("Collection {struct_id}.{id} does not support remove"))?;
        let mut stage=data.clone();
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(||remove(&mut stage,index)))
            .map_err(|_|"RNA collection remove callback panicked".to_string())??;
        let recalc=match &b.update {
            Some(update)=>std::panic::catch_unwind(std::panic::AssertUnwindSafe(||update(&mut stage)))
                .map_err(|_|"RNA collection update callback panicked".to_string())??,
            None=>vec![],
        };
        *data=stage;
        Ok(UpdateEvent{struct_id:struct_id.into(),property_id:id.into(),recalc})
    }
    /// Resolve a `POINTER` property cleanly into its typed `RnaPointer` identity (or `None`).
    pub fn read_pointer(&self,data:&T,struct_id:&str,id:&str)->Result<Option<RnaPointer>,String>{
        let p=property(struct_id,id).ok_or_else(||format!("Unknown RNA property {struct_id}.{id}"))?;
        if p.prop_type!="POINTER"{return Err(format!("{struct_id}.{id} is {}, expected POINTER",p.prop_type))}
        match self.read(data,struct_id,id)?{
            RnaValue::Null=>Ok(None),
            RnaValue::Pointer(ptr)=>Ok(Some(ptr)),
            _=>Err(format!("Pointer getter for {struct_id}.{id} returned non-pointer")),
        }
    }
}
/// Blender numeric property assignment clamps to hard min/max. FLOAT values in the
/// supported runtime use Blender's binary32 backing storage, including arrays.
fn coerce_with_meta(p:&RnaPropInfo,array_len:Option<usize>,meta:Option<&BindingMeta>,value:RnaValue)->Result<RnaValue,String>{
    let fail=||format!("Invalid value for {}.{} ({})",p.struct_id,p.id,p.prop_type);
    let scalar=|v:f64|->Result<f64,String>{
        if !v.is_finite(){return Err(fail())}
        let lo=p.min.filter(|x|x.is_finite()).unwrap_or(-(f32::MAX as f64));
        let hi=p.max.filter(|x|x.is_finite()).unwrap_or(f32::MAX as f64);
        Ok((v.clamp(lo,hi) as f32) as f64)
    };
    if let Some(n)=array_len{
        return match value {
            RnaValue::FloatArray(a) if a.len()==n => Ok(RnaValue::FloatArray(a.into_iter().map(scalar).collect::<Result<Vec<_>,_>>()?)),
            _=>Err(fail()),
        }
    }
    match (p.prop_type,value){
        ("BOOLEAN",RnaValue::Bool(v))=>Ok(RnaValue::Bool(v)),
        ("INT",RnaValue::Int(v))=>{
            let to_i64=|x:f64|if x>=i64::MAX as f64{i64::MAX}else if x<=i64::MIN as f64{i64::MIN}else{x as i64};
            let min=p.min.filter(|x|x.is_finite()).map(to_i64).unwrap_or(i64::MIN);
            let max=p.max.filter(|x|x.is_finite()).map(to_i64).unwrap_or(i64::MAX);
            Ok(RnaValue::Int(v.clamp(min,max)))
        }
        ("FLOAT",RnaValue::Float(v))=>Ok(RnaValue::Float(scalar(v)?)),
        ("FLOAT",RnaValue::Int(v))=>Ok(RnaValue::Float(scalar(v as f64)?)),
        ("STRING",RnaValue::String(v)) if !v.contains('\0')=>Ok(RnaValue::String(v)),
        ("ENUM",RnaValue::String(v))
            if meta.is_none_or(|m|!m.is_enum_flag) && p.enum_items.contains(&v.as_str())=>Ok(RnaValue::String(v)),
        ("ENUM",RnaValue::EnumFlags(flags))
            if meta.is_none_or(|m|m.is_enum_flag) && flags.iter().all(|f|p.enum_items.contains(&f.as_str()))=>Ok(RnaValue::EnumFlags(flags)),
        ("POINTER",RnaValue::Null)=>Ok(RnaValue::Null),
        ("POINTER",RnaValue::Pointer(ptr))
            if get_struct(&ptr.struct_id).is_some()
                && !ptr.name.contains('\0')
                && meta.and_then(|m|m.pointer_target.as_deref()).is_none_or(|req|is_subtype_of(&ptr.struct_id,req))
            =>Ok(RnaValue::Pointer(ptr)),
        _=>Err(fail()),
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[derive(Debug,Clone,PartialEq)]
    struct State{width:f64,segments:i64,updates:usize}
    #[test] fn panic_callback_does_not_publish(){
        let mut rt=RnaRuntime::<f64>::default();
        rt.register("BevelModifier","width",Binding{
            array_len:None,get:Box::new(|s|Ok(RnaValue::Float(*s))),
            set:Some(Box::new(|s,_|{*s=5.;panic!("test rollback")})),
            update:None,
        }).unwrap();
        let mut s=1.;
        assert!(rt.write_batch(&mut s,&[("BevelModifier","width",RnaValue::Float(2.))]).is_err());
        assert_eq!(s,1.);
    }
    #[test] fn callbacks_clamp_and_rollback(){
        let mut rt=RnaRuntime::<State>::default();
        rt.register("BevelModifier","width",Binding{
            array_len:None,get:Box::new(|s|Ok(RnaValue::Float(s.width))),
            set:Some(Box::new(|s,v|if let RnaValue::Float(v)=v{s.width=v;Ok(())}else{Err("type".into())})),
            update:Some(Box::new(|s|{s.updates+=1;Ok(vec!["GEOMETRY".into()])})),
        }).unwrap();
        rt.register("BevelModifier","segments",Binding{
            array_len:None,get:Box::new(|s|Ok(RnaValue::Int(s.segments))),
            set:Some(Box::new(|s,v|if let RnaValue::Int(v)=v{s.segments=v;Ok(())}else{Err("type".into())})),
            update:Some(Box::new(|s|{if s.width==0. && s.segments>=1000{return Err("host invariant".into())}s.updates+=1;Ok(vec!["GEOMETRY".into()])})),
        }).unwrap();
        let mut s=State{width:0.1,segments:1,updates:0};
        let r=rt.write_batch(&mut s,&[("BevelModifier","width",RnaValue::Float(-1.)),("BevelModifier","segments",RnaValue::Int(2000))]);
        assert!(r.is_err());assert_eq!(s,State{width:0.1,segments:1,updates:0});
        let r=rt.write_batch(&mut s,&[("BevelModifier","width",RnaValue::Float(0.27)),("BevelModifier","segments",RnaValue::Int(2000))]).unwrap();
        assert_eq!(r.len(),2);assert_eq!(s.updates,2);assert_eq!(s.width,0.27f32 as f64);assert_eq!(s.segments,1000);
        assert!(rt.write_batch(&mut s,&[("BevelModifier","width",RnaValue::Float(f64::NAN))]).is_err());
    }
    #[test] fn pointer_collections_and_enum_flags_validate_atomically(){
        #[derive(Debug,Clone,PartialEq)]
        struct Host{parent:Option<RnaPointer>,flags:BTreeSet<String>,items:Vec<RnaPointer>,updates:usize}
        let mut rt=RnaRuntime::<Host>::default();
        rt.register("Object","parent",Binding{
            array_len:None,
            get:Box::new(|h|Ok(h.parent.clone().map_or(RnaValue::Null,RnaValue::Pointer))),
            set:Some(Box::new(|h,v|match v{
                RnaValue::Null=>{h.parent=None;Ok(())}
                RnaValue::Pointer(p)=>{h.parent=Some(p);Ok(())}
                _=>Err("expected pointer".into())
            })),
            update:Some(Box::new(|h|{h.updates+=1;Ok(vec!["TRANSFORM".into()])})),
        }).unwrap();
        let enum_prop=crate::RNA_CORE_PROPS.iter().find(|p|p.prop_type=="ENUM"&&!p.readonly&&!p.enum_items.is_empty()).unwrap();
        let valid_flag=enum_prop.enum_items[0].to_string();
        rt.register(enum_prop.struct_id,enum_prop.id,Binding{
            array_len:None,
            get:Box::new(|h|Ok(RnaValue::EnumFlags(h.flags.clone()))),
            set:Some(Box::new(|h,v|if let RnaValue::EnumFlags(f)=v{h.flags=f;Ok(())}else{Err("expected flags".into())})),
            update:None,
        }).unwrap();
        let col_prop=crate::RNA_CORE_PROPS.iter().find(|p|p.prop_type=="COLLECTION").unwrap();
        rt.register_collection(col_prop.struct_id,col_prop.id,CollectionBinding{
            list:Box::new(|h|Ok(h.items.clone())),
            add:Some(Box::new(|h,p|{if p.name=="BOOM"{panic!("rollback");}h.items.push(p);Ok(())})),
            remove:Some(Box::new(|h,i|{if i>=h.items.len(){return Err("oob".into())}h.items.remove(i);Ok(())})),
            update:Some(Box::new(|h|{h.updates+=1;Ok(vec!["COLLECTION".into()])})),
        }).unwrap();
        let mut h=Host{parent:None,flags:BTreeSet::new(),items:vec![],updates:0};
        let target=RnaPointer{id:Some(7),struct_id:"Object".into(),name:"Armature".into()};
        rt.write_batch(&mut h,&[
            ("Object","parent",RnaValue::Pointer(target.clone())),
            (enum_prop.struct_id,enum_prop.id,RnaValue::EnumFlags(BTreeSet::from([valid_flag.clone()]))),
        ]).unwrap();
        assert_eq!(rt.read_pointer(&h,"Object","parent").unwrap(),Some(target.clone()));
        assert!(h.flags.contains(&valid_flag));
        let before=h.clone();
        assert!(rt.write_batch(&mut h,&[("Object","parent",RnaValue::Pointer(RnaPointer{id:Some(1),struct_id:"NotARnaStruct".into(),name:"X".into()}))]).is_err());
        assert!(rt.write_batch(&mut h,&[(enum_prop.struct_id,enum_prop.id,RnaValue::EnumFlags(BTreeSet::from(["__BAD__".into()])))]).is_err());
        assert_eq!(h,before);
        rt.collection_add(&mut h,col_prop.struct_id,col_prop.id,target).unwrap();
        assert_eq!(rt.collection_items(&h,col_prop.struct_id,col_prop.id).unwrap().len(),1);
        assert!(rt.collection_add(&mut h,col_prop.struct_id,col_prop.id,RnaPointer{id:Some(9),struct_id:"Object".into(),name:"BOOM".into()}).is_err());
        assert_eq!(h.items.len(),1);
        rt.collection_remove(&mut h,col_prop.struct_id,col_prop.id,0).unwrap();
        assert!(h.items.is_empty());
        rt.write_batch(&mut h,&[("Object","parent",RnaValue::Null)]).unwrap();
        assert_eq!(rt.read_pointer(&h,"Object","parent").unwrap(),None);
    }
    #[test] fn meta_enforces_array_shape_enum_flag_and_pointer_subtype(){
        #[derive(Debug,Clone,PartialEq)]
        struct H{loc:[f64;3],mode:String,parent:Option<RnaPointer>,items:Vec<RnaPointer>}
        let mut rt=RnaRuntime::<H>::default();
        rt.register_with_meta("Object","location",Binding{
            array_len:None,
            get:Box::new(|h|Ok(RnaValue::FloatArray(h.loc.to_vec()))),
            set:Some(Box::new(|h,v|if let RnaValue::FloatArray(a)=v{h.loc=[a[0],a[1],a[2]];Ok(())}else{Err("arr".into())})),
            update:None,
        },BindingMeta{array_shape:Some(vec![3]),..Default::default()}).unwrap();
        rt.register_with_meta("BevelModifier","offset_type",Binding{
            array_len:None,
            get:Box::new(|h|Ok(RnaValue::String(h.mode.clone()))),
            set:Some(Box::new(|h,v|if let RnaValue::String(s)=v{h.mode=s;Ok(())}else{Err("str".into())})),
            update:None,
        },BindingMeta{is_enum_flag:false,..Default::default()}).unwrap();
        rt.register_with_meta("Object","parent",Binding{
            array_len:None,
            get:Box::new(|h|Ok(h.parent.clone().map_or(RnaValue::Null,RnaValue::Pointer))),
            set:Some(Box::new(|h,v|match v{
                RnaValue::Null=>{h.parent=None;Ok(())}
                RnaValue::Pointer(p)=>{h.parent=Some(p);Ok(())}
                _=>Err("ptr".into())
            })),
            update:None,
        },BindingMeta{pointer_target:Some("Object".into()),..Default::default()}).unwrap();
        let mut h=H{loc:[0.;3],mode:"OFFSET".into(),parent:None,items:vec![]};
        // Reject wrong array length, non-finite element, scalar enum receiving EnumFlags, wrong pointer subtype.
        assert!(rt.write_batch(&mut h,&[("Object","location",RnaValue::FloatArray(vec![1.0,2.0]))]).is_err());
        assert!(rt.write_batch(&mut h,&[("Object","location",RnaValue::FloatArray(vec![1.0,f64::INFINITY,0.0]))]).is_err());
        assert!(rt.write_batch(&mut h,&[("BevelModifier","offset_type",RnaValue::EnumFlags(BTreeSet::from(["OFFSET".into()])))]).is_err());
        assert!(rt.write_batch(&mut h,&[("Object","parent",RnaValue::Pointer(RnaPointer{id:Some(1),struct_id:"Mesh".into(),name:"Cube".into()}))]).is_err());
        assert!(rt.write_batch(&mut h,&[
            ("Object","location",RnaValue::FloatArray(vec![1.25,-0.5,2.0])),
            ("BevelModifier","offset_type",RnaValue::String("WIDTH".into())),
            ("Object","parent",RnaValue::Pointer(RnaPointer{id:Some(2),struct_id:"Object".into(),name:"Rig".into()})),
        ]).is_ok());
        assert_eq!(h.loc,[1.25,-0.5,2.0]);
        assert_eq!(h.mode,"WIDTH");
    }
}
