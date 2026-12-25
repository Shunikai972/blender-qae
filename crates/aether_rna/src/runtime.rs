//! Explicit runtime RNA bindings. Registry metadata describes available properties,
//! not their backing storage; only registered native callbacks are executable.
use crate::{ancestors,get_property,RnaPropInfo};
use serde::{Deserialize,Serialize};
use std::collections::BTreeMap;

#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
#[serde(untagged)]
pub enum RnaValue {
    Bool(bool), Int(i64), Float(f64), String(String), FloatArray(Vec<f64>),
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
pub struct RnaRuntime<T> {
    bindings:BTreeMap<(String,String),Binding<T>>,
}
impl<T> Default for RnaRuntime<T> {fn default()->Self {Self{bindings:BTreeMap::new()}}}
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
            let value=coerce(p,b.array_len,value.clone())?;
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
}
/// Blender numeric property assignment clamps to hard min/max. FLOAT values in the
/// supported runtime use Blender's binary32 backing storage, including arrays.
fn coerce(p:&RnaPropInfo,array_len:Option<usize>,value:RnaValue)->Result<RnaValue,String>{
    let fail=||format!("Invalid value for {}.{} ({})",p.struct_id,p.id,p.prop_type);
    let scalar=|v:f64|->Result<f64,String>{
        if !v.is_finite(){return Err(fail())}
        Ok((v.clamp(p.min.unwrap_or(-(f32::MAX as f64)),p.max.unwrap_or(f32::MAX as f64)) as f32) as f64)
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
            let min=p.min.map(|x|x as i64).unwrap_or(i64::MIN);
            let max=p.max.map(|x|x as i64).unwrap_or(i64::MAX);
            Ok(RnaValue::Int(v.clamp(min,max)))
        }
        ("FLOAT",RnaValue::Float(v))=>Ok(RnaValue::Float(scalar(v)?)),
        ("FLOAT",RnaValue::Int(v))=>Ok(RnaValue::Float(scalar(v as f64)?)),
        ("STRING",RnaValue::String(v)) if !v.contains('\0')=>Ok(RnaValue::String(v)),
        ("ENUM",RnaValue::String(v)) if p.enum_items.contains(&v.as_str())=>Ok(RnaValue::String(v)),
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
}
