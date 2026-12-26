//! Alembic XformOp composition with original operation types and inheritance,
//! sampling each distinct property clock explicitly. Row-vector convention.
use super::{OgawaIndex,OgawaObject,OgawaClock,OgawaProperty};
use aether_core::AetherError;
fn bad()->AetherError{AetherError::ParseError("Invalid/unsupported Ogawa transform operation".into())}
pub type XformMatrix=[f64;16];
const ID:XformMatrix=[1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.];
pub fn multiply(a:XformMatrix,b:XformMatrix)->XformMatrix{std::array::from_fn(|i|(0..4).map(|k|a[(i/4)*4+k]*b[k*4+i%4]).sum())}
fn rotation(axis:[f64;3],angle:f64)->Result<XformMatrix,AetherError>{
    if !angle.is_finite()||axis.iter().any(|a|!a.is_finite()){return Err(bad())}
    let n=axis.iter().map(|a|a*a).sum::<f64>().sqrt();if !n.is_finite()||n<=1e-14{if angle.abs()<=1e-12{return Ok(ID)}return Err(bad())}
    let [x,y,z]=axis.map(|a|a/n);let (s,c)=angle.to_radians().sin_cos();let t=1.-c;
    Ok([t*x*x+c,t*x*y+s*z,t*x*z-s*y,0.,t*x*y-s*z,t*y*y+c,t*y*z+s*x,0.,t*x*z+s*y,t*y*z-s*x,t*z*z+c,0.,0.,0.,0.,1.])
}
#[derive(Clone,Debug)]
pub struct OgawaXformFrame {pub local_abc:XformMatrix,pub inherits_parent:bool,pub operations:Vec<u8>,pub channels:Vec<f64>}
#[derive(Clone,Copy,Debug)]pub enum OgawaTimeSelect{Floor,Nearest}
pub(super) fn choose(p:&OgawaProperty<'_>,clocks:&[OgawaClock],seconds:f64,select:OgawaTimeSelect)->Result<usize,AetherError>{
    if p.count==0||!seconds.is_finite(){return Err(bad())}
    // Constant physical payloads can advertise many logical samples on time sampler 0
    // whose max sample count is one (official cube-rotating1.abc). Do not ask
    // that constant's clock for nonexistent times; the value is identical.
    if p.samples.len()==1{return Ok(0)}
    let c=clocks.get(p.clock).ok_or_else(bad)?;
    let t=|i:usize|c.seconds(i).ok_or_else(bad);
    let mut lo=0;let mut hi=p.count;
    while lo<hi{let mid=(lo+hi)/2;if t(mid)?<=seconds{lo=mid+1}else{hi=mid}}
    let floor=lo.saturating_sub(1).min(p.count-1);
    if matches!(select,OgawaTimeSelect::Nearest)&&floor+1<p.count&&((seconds-t(floor)?).abs()>(t(floor+1)?-seconds).abs()){Ok(floor+1)}else{Ok(floor)}
}
fn decode(o:&OgawaObject<'_>,sample:impl Fn(&OgawaProperty<'_>)->Result<usize,AetherError>)->Result<Option<OgawaXformFrame>,AetherError>{
    if !o.metadata.contains("schema=AbcGeom_Xform_v3"){return Ok(None)}
    let get=|name:&str|o.properties.get(name);
    let inh=if let Some(p)=get("/.xform/.inherits"){if p.pod!=0{return Err(bad())}match p.payload(sample(p)?){Some([0])=>false,Some([1])=>true,_=>return Err(bad())}}else{true};
    let (ops,vals)=match (get("/.xform/.ops"),get("/.xform/.vals")){
        (None,None)=>return Ok(Some(OgawaXformFrame{local_abc:ID,inherits_parent:inh,operations:vec![],channels:vec![]})),
        (Some(a),Some(b))=>(a,b),_=>return Err(bad())
    };
    if ops.pod!=1||vals.pod!=11{return Err(bad())}
    let operations=ops.payload(sample(ops)?).ok_or_else(bad)?.to_vec();let bytes=vals.payload(sample(vals)?).ok_or_else(bad)?;
    if operations.len()>255||bytes.len()%8!=0||bytes.len()/8>4096{return Err(bad())}
    let channels:Vec<_>=bytes.chunks_exact(8).map(|b|f64::from_le_bytes(b.try_into().unwrap())).collect();
    if channels.iter().any(|x|!x.is_finite()){return Err(bad())}
    let mut o=0;let mut m=ID;
    for op in &operations{
        let kind=op>>4;
        let width=match kind{0|1=>3,2=>4,3=>16,4..=6=>1,_=>return Err(bad())};
        let p=channels.get(o..o+width).ok_or_else(bad)?;o+=width;
        let mut r=ID;
        match kind {
            0=>{r[0]=p[0];r[5]=p[1];r[10]=p[2];}
            1=>{r[12]=p[0];r[13]=p[1];r[14]=p[2];}
            2=>r=rotation([p[0],p[1],p[2]],p[3])?,
            3=>r.copy_from_slice(p),
            4..=6=>{let mut a=[0.;3];a[(kind-4) as usize]=1.;r=rotation(a,p[0])?;}
            _=>return Err(bad())
        }
        // SDK XformSample::getMatrix multiplies each op on the left.
        m=multiply(r,m);
    }
    if o!=channels.len()||m.iter().any(|x|!x.is_finite()){return Err(bad())}
    Ok(Some(OgawaXformFrame{local_abc:m,inherits_parent:inh,operations,channels}))
}
impl<'a> OgawaObject<'a>{
    /// Local operation sample, preserving raw type/hint and channels.
    pub fn xform_sample(&self,index:usize)->Result<Option<OgawaXformFrame>,AetherError>{decode(self,|p|if p.count>0{Ok(index.min(p.count-1))}else{Err(bad())})}
    pub fn xform_at(&self,clocks:&[OgawaClock],seconds:f64,select:OgawaTimeSelect)->Result<Option<OgawaXformFrame>,AetherError>{
        decode(self,|p|choose(p,clocks,seconds,select))
    }
}
impl<'a> OgawaIndex<'a>{
    /// Compose root-to-leaf, stopping inheritance whenever the particular sampled
    /// transform has inherits=false; a shape's identity local transform is implicit.
    pub fn world_xform_at(&self,path:&str,seconds:f64,select:OgawaTimeSelect)->Result<XformMatrix,AetherError>{
        if !path.starts_with('/')||path.len()>8192||!seconds.is_finite(){return Err(bad())}
        let mut world=ID;let mut prefix=String::new();
        for part in path.split('/').skip(1){if part.is_empty(){return Err(bad())}prefix.push('/');prefix.push_str(part);
            let obj=self.objects.iter().find(|o|o.path==prefix).ok_or_else(bad)?;
            if let Some(x)=obj.xform_at(&self.clocks,seconds,select)?{world=if x.inherits_parent{multiply(x.local_abc,world)}else{x.local_abc};}
        }
        if world.iter().any(|x|!x.is_finite()){return Err(bad())}Ok(world)
    }
}
