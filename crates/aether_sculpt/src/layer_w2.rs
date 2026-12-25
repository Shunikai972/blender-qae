//! Stateful Layer mesh brush, independent of GPU/PBVH event caches.
use aether_geometry::Mesh;
use aether_math::Vec3;
#[derive(Clone,Debug)]
pub struct LayerState{base:Mesh,normals:Vec<[f64;3]>,displacement:Vec<f32>,persistent:bool}
impl LayerState{
    /// Normals are explicit to preserve the chosen stroke or persistent base.
    pub fn new(base:&Mesh,normals:&[[f64;3]],persistent:bool)->Result<Self,String>{
        let n=base.vertices.len();
        if n>250_000||base.faces.len()>250_000||base.vertices.iter().flatten().any(|v|!v.is_finite())||
           base.faces.iter().any(|f|f.vertices.len()<3||f.vertices.iter().any(|&v|v as usize>=n))||
           normals.len()!=n||normals.iter().any(|a|a.iter().any(|v|!v.is_finite())||
             (Vec3::from_array(*a).length()-1.).abs()>1e-4){return Err("invalid Layer base context".into())}
        Ok(Self{base:base.clone(),normals:normals.to_vec(),displacement:vec![0.;n],persistent})
    }
    pub fn displacement(&self)->&[f32]{&self.displacement}
    /// Explicit non-distance brush factors (range 0..1, not including mask);
    /// the Layer formula multiplies by the combined factors twice as the
    /// displacement state is updated and then current positions move toward it.
    /// In persistent invert, the layer height resets toward zero.
    pub fn dab(&mut self,mesh:&Mesh,mask:&[f32],factors:&[f32],hidden:&[bool],height:f32,bstrength:f32,reset:bool,axes:[bool;3])->Result<Mesh,String>{
        let n=self.base.vertices.len();
        if mesh.vertices.len()!=n||mesh.faces.len()!=self.base.faces.len()||
           mesh.faces.iter().zip(&self.base.faces).any(|(a,b)|a.vertices!=b.vertices)||
           mesh.vertices.iter().flatten().any(|x|!x.is_finite())||
           mask.len()!=n||factors.len()!=n||mask.iter().chain(factors).any(|v|!v.is_finite()||*v<0.||*v>1.)||
           (!hidden.is_empty()&&hidden.len()!=n)|| !height.is_finite()||!bstrength.is_finite()||
           bstrength.abs()>1. || (reset&&!self.persistent){return Err("invalid Layer dab context".into())}
        let mut planned=self.displacement.clone();let mut out=mesh.clone();
        for(i,co)in out.vertices.iter_mut().enumerate(){
            let max=1.-mask[i];let f=if hidden.get(i)==Some(&true){0.}else{factors[i]*max};let mut d=planned[i];
            if reset{d+=(f*bstrength*d).abs()*if d>0.{-1.}else{1.};}
            else{d+=f*bstrength*(1.05-d.abs());}
            d=d.clamp(-max,max);planned[i]=d;
            let target=Vec3::from_array(self.base.vertices[i])+Vec3::from_array(self.normals[i])*(height*d)as f64;
            let t=((target-Vec3::from_array(*co))*f as f64).to_array();
            for j in 0..3{if axes[j]{co[j]+=t[j]}}
        }
        if out.vertices.iter().flatten().any(|x|!x.is_finite()){return Err("nonfinite Layer output".into())}
        self.displacement=planned;out.analytical_source=None;out.recompute_normals();Ok(out)
    }
}
