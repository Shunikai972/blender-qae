//! FBX local and non-inheriting geometric transforms in source coordinates.
#![forbid(unsafe_code)]
use super::{AetherError,Node,Val,parse_node,find_child,mat4_mul as mul,mat4_trans as tr,mat4_scale as sc,mat4_euler_fbx as rot};
use std::collections::{BTreeMap,BTreeSet};
pub type Matrix=[[f64;4];4];
#[derive(Clone,Copy)]
struct Properties {t:[f64;3],r:[f64;3],s:[f64;3],pre:[f64;3],post:[f64;3],rp:[f64;3],sp:[f64;3],ro:[f64;3],so:[f64;3],order:i32}
impl Properties{
    fn parts(&self)->(Matrix,Matrix){
        let rp=self.rp;let sp=self.sp;let post=rot(self.post,0);
        let post_inv=std::array::from_fn(|i|std::array::from_fn(|j|post[j][i]));
        let rot=mul(rot(self.pre,0),mul(rot(self.r,self.order),post_inv));
        let m=[tr(self.t),tr(self.ro),tr(rp),rot,tr(rp.map(|x|-x)),tr(self.so),tr(sp),sc(self.s),tr(sp.map(|x|-x))].into_iter().reduce(mul).unwrap();
        let mut u=rot;for i in 0..3{u[i][3]=m[i][3];}(m,u)
    }
}
pub struct Model {data:Properties,pub name:String,pub parent:Option<i64>,pub local:Matrix,pub geometry:Matrix,pub inherit:i32}
pub struct Transforms {pub nodes:BTreeMap<i64,Model>,pub source_to_blender:Matrix}
fn err(s:&str)->AetherError{AetherError::InvalidInput(s.into())}
fn prop<'a>(n:&'a Node,p:&str)->Option<&'a [Val]>{
    find_child(n,"Properties70")?.children.iter().find(|c|c.name=="P"&&c.props.first().and_then(Val::as_str)==Some(p))?.props.get(4..)
}
fn vec3(n:&Node,p:&str,default:[f64;3])->Result<[f64;3],AetherError>{
    match prop(n,p){None=>Ok(default),Some(s)=>{if s.len()!=3{return Err(err(p));}
        let mut a=[0.;3];for (dst,v) in a.iter_mut().zip(s){*dst=v.as_f64().filter(|x|x.is_finite()).ok_or_else(||err(p))?;}Ok(a)}}
}
fn scalar(n:&Node,p:&str,default:f64)->Result<f64,AetherError>{
    match prop(n,p){None=>Ok(default),Some(s)=>s.first().and_then(Val::as_f64).filter(|x|x.is_finite()).ok_or_else(||err(p))}
}
fn model(n:&Node)->Result<Model,AetherError>{
    let order=scalar(n,"RotationOrder",0.)?;
    if order.fract()!=0.||!(0.0..=5.0).contains(&order){return Err(err("Unsupported FBX Euler order"));}
    let v=|p|vec3(n,p,[0.;3]);
    let data=Properties{t:v("Lcl Translation")?,r:v("Lcl Rotation")?,s:vec3(n,"Lcl Scaling",[1.;3])?,
        pre:v("PreRotation")?,post:v("PostRotation")?,rp:v("RotationPivot")?,sp:v("ScalingPivot")?,
        ro:v("RotationOffset")?,so:v("ScalingOffset")?,order:order as i32};
    let (local,_)=data.parts();
    let geometry=mul(tr(v("GeometricTranslation")?),mul(rot(v("GeometricRotation")?,0),sc(vec3(n,"GeometricScaling",[1.;3])?)));
    Ok(Model{data,name:n.props.get(1).and_then(Val::as_str).unwrap_or("").into(),local,geometry,parent:None,inherit:scalar(n,"InheritType",1.)? as i32})
}
/// Parses authored properties and object-object connections from FBX 7.4/7.5 binary input.
pub fn read(bytes:&[u8])->Result<Transforms,AetherError>{
    if bytes.get(..23)!=Some(b"Kaydara FBX Binary  \x00\x1a\x00"){return Err(err("Invalid FBX header"));}
    let version=u32::from_le_bytes(bytes.get(23..27).ok_or_else(||err("FBX version"))?.try_into().unwrap());
    if !matches!(version,7400|7500){return Err(err("Unsupported FBX version"));}
    let mut pos=27;let mut nodes=BTreeMap::new();let mut conns=vec![];let mut basis=None;
    loop{let n=match parse_node(bytes,&mut pos,version>=7500){Some(Some(n))=>n,Some(None)=>break,None=>return Err(err("Invalid FBX node"))};
        match n.name.as_str(){
            "Objects"=>for obj in n.children.iter().filter(|o|o.name=="Model"){
                let id=obj.props.first().and_then(Val::as_i64).ok_or_else(||err("Model ID"))?;
                if id==0||nodes.insert(id,model(obj)?).is_some(){return Err(err("Duplicate/root model ID"));}
            },
            "Connections"=>for c in &n.children{if c.props.first().and_then(Val::as_str)==Some("OO"){
                if let(Some(i),Some(j))=(c.props.get(1).and_then(Val::as_i64),c.props.get(2).and_then(Val::as_i64)){conns.push((i,j));}
            }},
            "GlobalSettings"=>{let mut b=[[0.;4];4];b[3][3]=1.;let mut used=BTreeSet::new();let unit=scalar(&n,"UnitScaleFactor",1.)?/100.;
                if unit<=0.{return Err(err("Invalid unit scale"));}
                for (i,key,default,sgn) in [(0,"CoordAxis",0.,1.),(1,"FrontAxis",2.,-1.),(2,"UpAxis",1.,1.)]{
                    let a=scalar(&n,key,default)?;let s=scalar(&n,&format!("{key}Sign"),1.)?;
                    if a.fract()!=0.||!(0.0..=2.0).contains(&a)||s.abs()!=1.||!used.insert(a as usize){return Err(err("Invalid FBX axes"));}
                    b[i][a as usize]=sgn*s*unit;
                }basis=Some(b);
            },_=>{}
        }
    }
    let ids:BTreeSet<_>=nodes.keys().copied().collect();
    for (i,j) in conns{if ids.contains(&j){if let Some(n)=nodes.get_mut(&i){if n.parent.replace(j).is_some(){return Err(err("Multiple model parents"));}}}}
    if nodes.is_empty(){return Err(err("No FBX models"));}
    Ok(Transforms{nodes,source_to_blender:basis.ok_or_else(||err("Missing FBX scene axes"))?})
}
impl Transforms{
    /// Blender imports nested non-bone objects via node_to_parent and re-parents them
    /// with ordinary object TRS; unlike the source FBX evaluator this intentionally does
    /// not apply FBX-specific scale inheritance to the object hierarchy.
    pub fn blender_object_world(&self,id:i64,geometry:bool)->Result<Matrix,AetherError>{
        let mut chain=Vec::new();let mut seen=BTreeSet::new();let mut cur=Some(id);
        while let Some(i)=cur{if !seen.insert(i){return Err(err("Cyclic FBX model hierarchy"));}
            let n=self.nodes.get(&i).ok_or_else(||err("Unknown FBX model"))?;chain.push(n.local);cur=n.parent;}
        let mut w=tr([0.;3]);for x in chain.into_iter().rev(){w=mul(w,x);}
        Ok(if geometry{mul(w,self.nodes[&id].geometry)}else{w})
    }
    pub fn world(&self,id:i64,with_geometry:bool)->Result<Matrix,AetherError>{
        self.world_overrides(id,with_geometry,&BTreeMap::new())
    }
    /// Evaluate one authored layer at an exact FBX tick. No implicit cross-layer blending.
    pub fn world_at(&self,id:i64,with_geometry:bool,layer:&super::clips::Layer,tick:i64)->Result<Matrix,AetherError>{
        let mut properties=BTreeMap::new();
        for c in &layer.curves{
            let Some(n)=self.nodes.get(&c.target_id) else{continue};
            let p=properties.entry(c.target_id).or_insert(n.data);
            let dst=match c.property.as_str(){"Lcl Translation"=>&mut p.t,"Lcl Rotation"=>&mut p.r,"Lcl Scaling"=>&mut p.s,_=>continue};
            let j=match c.component.as_str(){"d|X"=>0,"d|Y"=>1,"d|Z"=>2,_=>return Err(err("Unsupported component"))};
            dst[j]=c.sample(tick)?;
        }
        self.world_overrides(id,with_geometry,&properties)
    }
    fn world_overrides(&self,id:i64,geometry:bool,override_:&BTreeMap<i64,Properties>)->Result<Matrix,AetherError>{
        let mut list=vec![];let mut seen=BTreeSet::new();let mut cur=Some(id);
        while let Some(i)=cur {
            if !seen.insert(i){return Err(err("Cyclic FBX model hierarchy"));}
            let n=self.nodes.get(&i).ok_or_else(||err("Unknown model"))?;list.push((i,n));cur=n.parent;
        }
        let mut world=tr([0.;3]);let mut unscaled=world;let mut scale=[1.;3];let mut scale_source:Option<[f64;3]>=None;
        for (i,n) in list.into_iter().rev(){
            let p=override_.get(&i).unwrap_or(&n.data);let (local,mut local_no_scale)=p.parts();
            match n.inherit{
                1=>{unscaled=mul(world,local_no_scale);world=mul(world,local);scale=p.s;scale_source=None;}
                0|2=>{
                    let next_source=if n.inherit==0{Some(scale)}else{scale_source};
                    for j in 0..3 {local_no_scale[j][3]*=scale[j];}
                    scale=std::array::from_fn(|j|p.s[j]*next_source.unwrap_or([1.;3])[j]);
                    unscaled=mul(unscaled,local_no_scale);world=mul(unscaled,sc(scale));scale_source=next_source;
                },_=>return Err(err("Unknown FBX inheritance mode"))
            }
        }
        if geometry{world=mul(world,self.nodes[&id].geometry);}
        Ok(world)
    }
}
