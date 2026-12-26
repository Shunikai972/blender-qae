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
    /// Evaluate a full multi-layer FBX `AnimationStack` (`Clip`) matching pinned `ufbx.c`
    /// `ufbxi_combine_anim_layer`: respects layer order, `Weight`, `Mute`, `Solo`, `BlendMode`
    /// (`0`=Additive, `1`=Override, `2`=OverridePassthrough), `RotationAccumulationMode`
    /// (`0`=ByLayer quaternion, `1`=ByChannel Euler), and `ScaleAccumulationMode` (`0`=Multiply, `1`=Additive).
    pub fn world_stack(&self,id:i64,with_geometry:bool,clip:&super::clips::Clip,tick:i64)->Result<Matrix,AetherError>{
        let any_solo=clip.layers.values().any(|l|l.meta.solo);
        let pow_abs=|v:f64,e:f64|->f64{
            if e<=0.{1.}else if e>=1.{v}else{let s=if v<0.{-1.}else{1.};s*(v*s).powf(e)}
        };
        let mut properties=BTreeMap::<i64,Properties>::new();
        let order:Vec<i64>=if clip.layer_order.is_empty(){clip.layers.keys().copied().collect()}else{clip.layer_order.clone()};
        for (layer_ix,lid) in order.into_iter().enumerate(){
            let Some(layer)=clip.layers.get(&lid) else{continue};
            if layer.meta.mute||(any_solo&&!layer.meta.solo){continue;}
            let w=layer.meta.weight.clamp(0.,1.);
            let additive=layer.meta.blend_mode==0;
            let blended=layer.meta.blend_mode==0||layer.meta.blend_mode==2;
            let compose_rot=layer.meta.rotation_accumulation==0;
            let compose_scl=layer.meta.scale_accumulation==0;
            // Collect per-node overrides contributed by this layer.
            let mut layer_vals=BTreeMap::<i64,([bool;3],[f64;3],[bool;3],[f64;3],[bool;3],[f64;3])>::new();
            for c in &layer.curves{
                let Some(n)=self.nodes.get(&c.target_id) else{continue};
                let entry=layer_vals.entry(c.target_id).or_insert_with(||(
                    [false;3],if additive&&layer_ix>0{[0.;3]}else{n.data.t},
                    [false;3],if additive&&layer_ix>0{[0.;3]}else{n.data.r},
                    [false;3],if additive&&layer_ix>0&&compose_scl{[1.;3]}else if additive&&layer_ix>0{[0.;3]}else{n.data.s},
                ));
                let j=match c.component.as_str(){"d|X"=>0,"d|Y"=>1,"d|Z"=>2,_=>return Err(err("Unsupported component"))};
                let v=c.sample(tick)?;
                match c.property.as_str(){
                    "Lcl Translation"=>{entry.0[j]=true;entry.1[j]=v;}
                    "Lcl Rotation"=>{entry.2[j]=true;entry.3[j]=v;}
                    "Lcl Scaling"=>{entry.4[j]=true;entry.5[j]=v;}
                    _=>{}
                }
            }
            for (nid,(ht,vt,hr,vr,hs,vs)) in layer_vals{
                let n=&self.nodes[&nid];
                let p=properties.entry(nid).or_insert(n.data);
                if layer_ix==0{
                    if ht.iter().any(|&b|b){p.t=vt;}
                    if hr.iter().any(|&b|b){p.r=vr;}
                    if hs.iter().any(|&b|b){p.s=vs;}
                    continue;
                }
                if ht.iter().any(|&b|b){
                    for j in 0..3{
                        p.t[j]=if additive{p.t[j]+vt[j]*w}else if blended{p.t[j]*(1.-w)+vt[j]*w}else{vt[j]};
                    }
                }
                if hr.iter().any(|&b|b){
                    if additive&&compose_rot{
                        let qa=mat3_to_quat(rot(p.r,p.order));
                        let qb=quat_slerp([1.,0.,0.,0.],mat3_to_quat(rot(vr,p.order)),w);
                        p.r=quat_to_euler(quat_mul(qa,qb),p.order);
                    }else if blended&&compose_rot{
                        let qa=mat3_to_quat(rot(p.r,p.order));
                        let qb=mat3_to_quat(rot(vr,p.order));
                        p.r=quat_to_euler(quat_slerp(qa,qb,w),p.order);
                    }else{
                        for j in 0..3{
                            p.r[j]=if additive{p.r[j]+vr[j]*w}else if blended{p.r[j]*(1.-w)+vr[j]*w}else{vr[j]};
                        }
                    }
                }
                if hs.iter().any(|&b|b){
                    for j in 0..3{
                        p.s[j]=if additive&&compose_scl{p.s[j]*pow_abs(vs[j],w)}
                        else if additive{p.s[j]+vs[j]*w}
                        else if blended&&compose_scl{pow_abs(p.s[j],1.-w)*pow_abs(vs[j],w)}
                        else if blended{p.s[j]*(1.-w)+vs[j]*w}
                        else{vs[j]};
                    }
                }
            }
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
fn mat3_to_quat(m:Matrix)->[f64;4]{
    let tr=m[0][0]+m[1][1]+m[2][2];
    let q=if tr>0.{let s=(tr+1.).sqrt()*2.;[0.25*s,(m[2][1]-m[1][2])/s,(m[0][2]-m[2][0])/s,(m[1][0]-m[0][1])/s]}
    else if m[0][0]>m[1][1]&&m[0][0]>m[2][2]{let s=(1.+m[0][0]-m[1][1]-m[2][2]).sqrt()*2.;[(m[2][1]-m[1][2])/s,0.25*s,(m[0][1]+m[1][0])/s,(m[0][2]+m[2][0])/s]}
    else if m[1][1]>m[2][2]{let s=(1.+m[1][1]-m[0][0]-m[2][2]).sqrt()*2.;[(m[0][2]-m[2][0])/s,(m[0][1]+m[1][0])/s,0.25*s,(m[1][2]+m[2][1])/s]}
    else{let s=(1.+m[2][2]-m[0][0]-m[1][1]).sqrt()*2.;[(m[1][0]-m[0][1])/s,(m[0][2]+m[2][0])/s,(m[1][2]+m[2][1])/s,0.25*s]};
    let l=(q[0]*q[0]+q[1]*q[1]+q[2]*q[2]+q[3]*q[3]).sqrt().max(1e-12);
    q.map(|x|x/l)
}
fn quat_mul(a:[f64;4],b:[f64;4])->[f64;4]{
    [a[0]*b[0]-a[1]*b[1]-a[2]*b[2]-a[3]*b[3],
     a[0]*b[1]+a[1]*b[0]+a[2]*b[3]-a[3]*b[2],
     a[0]*b[2]-a[1]*b[3]+a[2]*b[0]+a[3]*b[1],
     a[0]*b[3]+a[1]*b[2]-a[2]*b[1]+a[3]*b[0]]
}
fn quat_slerp(a:[f64;4],mut b:[f64;4],t:f64)->[f64;4]{
    let mut dot=(0..4).map(|i|a[i]*b[i]).sum::<f64>();
    if dot<0.{dot=-dot;b=b.map(|x|-x);}
    let (wa,wb)=if dot>0.9995{(1.-t,t)}else{let th=dot.clamp(-1.,1.).acos();let s=th.sin();(((1.-t)*th).sin()/s,(t*th).sin()/s)};
    let r=std::array::from_fn(|i|wa*a[i]+wb*b[i]);
    let l=(r[0]*r[0]+r[1]*r[1]+r[2]*r[2]+r[3]*r[3]).sqrt().max(1e-12);
    r.map(|x|x/l)
}
fn quat_to_euler(q:[f64;4],order:i32)->[f64;3]{
    let [w,x,y,z]=q;
    let m=[[1.-2.*(y*y+z*z),2.*(x*y-w*z),2.*(x*z+w*y)],
           [2.*(x*y+w*z),1.-2.*(x*x+z*z),2.*(y*z-w*x)],
           [2.*(x*z-w*y),2.*(y*z+w*x),1.-2.*(x*x+y*y)]];
    // Inverse of `mat4_euler_fbx`: 0=XYZ(Rz*Ry*Rx), 1=XZY(Ry*Rz*Rx), 2=YZX(Rx*Rz*Ry),
    // 3=YXZ(Rz*Rx*Ry), 4=ZXY(Ry*Rx*Rz), 5=ZYX(Rx*Ry*Rz).
    let (rx,ry,rz)=match order{
        1=>{let sz=m[1][0].clamp(-1.,1.);let rz=sz.asin();if sz.abs()<1.-1e-12{((-m[1][2]).atan2(m[1][1]),(-m[2][0]).atan2(m[0][0]),rz)}else{(m[2][1].atan2(m[2][2]),0.,rz)}}
        2=>{let sz=(-m[0][1]).clamp(-1.,1.);let rz=sz.asin();if sz.abs()<1.-1e-12{(m[2][1].atan2(m[1][1]),m[0][2].atan2(m[0][0]),rz)}else{(0.,(-m[2][0]).atan2(m[2][2]),rz)}}
        3=>{let sx=(-m[1][2]).clamp(-1.,1.);let rx=sx.asin();if sx.abs()<1.-1e-12{(rx,m[0][2].atan2(m[2][2]),m[1][0].atan2(m[1][1]))}else{(rx,(-m[2][0]).atan2(m[0][0]),0.)}}
        4=>{let sx=m[2][1].clamp(-1.,1.);let rx=sx.asin();if sx.abs()<1.-1e-12{(rx,(-m[2][0]).atan2(m[2][2]),(-m[0][1]).atan2(m[1][1]))}else{(rx,0.,m[1][0].atan2(m[0][0]))}}
        5=>{let sy=m[0][2].clamp(-1.,1.);let ry=sy.asin();if sy.abs()<1.-1e-12{((-m[1][2]).atan2(m[2][2]),ry,(-m[0][1]).atan2(m[0][0]))}else{(m[2][1].atan2(m[1][1]),ry,0.)}}
        _=>{let sy=(-m[2][0]).clamp(-1.,1.);let ry=sy.asin();if sy.abs()<1.-1e-12{(m[2][1].atan2(m[2][2]),ry,m[1][0].atan2(m[0][0]))}else{((-m[1][2]).atan2(m[1][1]),ry,0.)}}
    };
    [rx.to_degrees(),ry.to_degrees(),rz.to_degrees()]
}
