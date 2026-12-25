//! Metaball density in BKE primitive semantics plus bounded conforming tetrahedral
//! isosurface extraction. The extractor is not Blender's identical polygonizer;
//! quality comparisons, not topology equality, are appropriate for the generated mesh.
use aether_core::AetherError;
use aether_geometry::{Mesh,Face};
use aether_math::{Mat4,Vec3};
use serde::{Deserialize,Serialize};
use std::collections::BTreeMap;
fn bad(s:&str)->AetherError{AetherError::InvalidInput(s.into())}
#[derive(Debug,Clone,Copy,Serialize,Deserialize)]
pub enum MetaShape{Ball,Tube,Plane,Cube,Ellipsoid}
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct MetaElement{
    pub shape:MetaShape, pub transform:Mat4, pub radius:f64,
    pub stiffness:f64,pub negative:bool,pub expansion:[f64;3],
}
struct Prepared{inv:Mat4,shape:MetaShape,expansion:[f64;3],rad2:f64,s:f64}
impl Prepared{
    fn density(&self,p:Vec3)->f64{
        let mut v=self.inv.transform_point(p).to_array();
        let shrink=|x:f64,a:f64|x.signum()*(x.abs()-a).max(0.);
        match self.shape{
            MetaShape::Ball=>{},
            MetaShape::Tube|MetaShape::Plane|MetaShape::Cube=>{
                let dimensions=match self.shape{MetaShape::Tube=>1,MetaShape::Plane=>2,_=>3};
                for i in 0..dimensions{v[i]=shrink(v[i],self.expansion[i]);}
            },
            MetaShape::Ellipsoid=>{for i in 0..3{v[i]/=self.expansion[i];}}
        }
        let d=(1.-v.iter().map(|x|x*x).sum::<f64>()*self.rad2).max(0.);
        self.s*d*d*d
    }
}
pub struct MetaField{
    elements:Vec<Prepared>,threshold:f64,bounds:Option<(Vec3,Vec3)>,
}
impl MetaField{
    pub fn new(elements:&[MetaElement],threshold:f64)->Result<Self,AetherError>{
        if elements.is_empty()||elements.len()>256||!threshold.is_finite()||threshold<=0.{return Err(bad("Invalid metaball field"))}
        let mut prepared=Vec::new();
        // If density reaches threshold, at least one of N positive elements
        // contributes threshold/N; negative elements cannot enlarge that bound.
        let positive_count=elements.iter().filter(|e|!e.negative&&e.stiffness>0.).count();
        let contribution=threshold/positive_count.max(1) as f64;
        let mut has_bounds=false;
        let mut min=[f64::INFINITY;3];let mut max=[f64::NEG_INFINITY;3];
        for e in elements{
            if !e.radius.is_finite()||e.radius<=0.||!e.stiffness.is_finite()||e.stiffness<0.||
                e.expansion.iter().any(|x|!x.is_finite()||*x<0.)||
                (matches!(e.shape,MetaShape::Ellipsoid)&&e.expansion.contains(&0.))||
                e.transform.m.iter().flatten().any(|x|!x.is_finite())||e.transform.m[3]!=[0.,0.,0.,1.]{
                return Err(bad("Invalid metaball element"))
            }
            let inv=e.transform.inverse_affine().ok_or_else(||bad("Singular metaball element transform"))?;
            let stiffness=e.stiffness.min(10.);
            let rad2=1./(e.radius*e.radius);
            if !rad2.is_finite()||rad2<=0.||inv.m.iter().flatten().any(|v|!v.is_finite()){return Err(bad("Invalid metaball radius or transform range"))}
            prepared.push(Prepared{inv,shape:e.shape,expansion:e.expansion,rad2,s:stiffness*if e.negative{-1.}else{1.}});
            if e.negative||stiffness<contribution||stiffness==0.{continue}
            let support=e.radius*(1.-(contribution/stiffness).cbrt()).max(0.).sqrt();
            let mut extent=[support;3];
            has_bounds=true;
            match e.shape{
                MetaShape::Tube|MetaShape::Plane|MetaShape::Cube=>{
                    let n=match e.shape{MetaShape::Tube=>1,MetaShape::Plane=>2,_=>3};
                    for i in 0..n{extent[i]+=e.expansion[i]}
                },
                MetaShape::Ellipsoid=>{for i in 0..3{extent[i]*=e.expansion[i]}},
                _=>{}
            }
            for i in 0..8{
                let p=e.transform.transform_point(Vec3::from_array(std::array::from_fn(|a|extent[a]*if i&(1<<a)!=0{1.}else{-1.}))).to_array();
                for a in 0..3{min[a]=min[a].min(p[a]);max[a]=max[a].max(p[a]);}
            }

        }
        if has_bounds&&min.iter().chain(&max).any(|x|!x.is_finite()){return Err(bad("Invalid metaball bounds"))}
        let bounds=has_bounds.then_some((Vec3::from_array(min),Vec3::from_array(max)));
        Ok(Self{elements:prepared,threshold,bounds})
    }
    pub fn threshold(&self)->f64{self.threshold}
    pub fn density(&self,p:[f64;3])->Result<f64,AetherError>{
        if p.iter().any(|x|!x.is_finite()){return Err(bad("Invalid density position"))}
        Ok(self.elements.iter().map(|e|e.density(Vec3::from_array(p))).sum())
    }
    fn value(&self,p:Vec3)->f64{self.elements.iter().map(|e|e.density(p)).sum::<f64>()-self.threshold}
    /// Bounded grid extractor. Shared lattice edges are deduplicated and every
    /// tetra face uses the same cube diagonal convention (consistent manifold topology).
    pub fn surface(&self,h:f64)->Result<Mesh,AetherError>{
        if !h.is_finite()||h<=0.{return Err(bad("Invalid metaball grid spacing"))}
        let Some((lower,upper))=self.bounds else{return Ok(Mesh::new("MetaField",vec![],vec![]))};
        if self.elements.iter().map(|e|e.s.max(0.)).sum::<f64>()<=self.threshold {
            return Ok(Mesh::new("MetaField",vec![],vec![]))
        }
        let min=lower-Vec3::new(h,h,h);let span=upper-lower+Vec3::new(2.*h,2.*h,2.*h);
        let cells=span.to_array().map(|x|(x/h).ceil());
        if cells.iter().any(|v|!v.is_finite()||*v<1.||*v>2_000_000.){return Err(bad("Grid bounds exceeded"))}
        let dims=cells.map(|v|v as usize+1);
        let n=dims.into_iter().try_fold(1usize,|a,b|a.checked_mul(b)).ok_or_else(||bad("Grid overflow"))?;
        if dims.iter().any(|&a|a<2)||n>2_000_000||n.saturating_mul(self.elements.len())>50_000_000{return Err(bad("Metaball grid budget exceeded"))}
        let (nx,ny,nz)=(dims[0],dims[1],dims[2]);
        let xyz=|id:usize|Vec3::new((id%nx) as f64*h,((id/nx)%ny) as f64*h,(id/(nx*ny)) as f64*h)+min;
        let mut samples:Vec<_>=(0..n).map(|id|self.value(xyz(id))).collect();
        // Consistent treatment of exact grid isovalues avoids repeated zero-area
        // triangles at coincident edge intersections.
        let eps=self.threshold.min(1.)*1e-12;
        for value in &mut samples{if value.abs()<eps{*value=eps;}}
        let mut vertices:Vec<[f64;3]>=Vec::new();
        let mut faces=Vec::new();
        let mut cache=BTreeMap::<(usize,usize),u32>::new();
        let tetra=[[0,1,3,7],[0,3,2,7],[0,2,6,7],[0,6,4,7],[0,4,5,7],[0,5,1,7]];
        for z in 0..nz-1{for y in 0..ny-1{for x in 0..nx-1{
            let c=x+nx*(y+ny*z);
            let cube=[c,c+1,c+nx,c+nx+1,c+nx*ny,c+nx*ny+1,c+nx*ny+nx,c+nx*ny+nx+1];
            if cube.iter().all(|&i|samples[i]>0.)||cube.iter().all(|&i|samples[i]<0.){continue}
            for t in tetra{
                let ids=t.map(|i|cube[i]);
                let inside:Vec<_>=ids.iter().copied().filter(|&i|samples[i]>0.).collect();
                let outside:Vec<_>=ids.iter().copied().filter(|&i|samples[i]<0.).collect();
                if inside.is_empty()||outside.is_empty(){continue}
                let mut crossing=|a:usize,b:usize|{
                    let key=if a<b{(a,b)}else{(b,a)};
                    *cache.entry(key).or_insert_with(||{
                        let (a,b)=key;
                        let start=xyz(a);let delta=xyz(b)-start;
                        let sign=samples[a]>0.;
                        let (mut lo,mut hi)=(0.,1.);
                        // Root refinement solves the actual nonlinear density along
                        // the edge, rather than only interpolating endpoint samples.
                        for _ in 0..12 {
                            let mid=(lo+hi)*0.5;
                            if (self.value(start+delta*mid)>0.)==sign{lo=mid}else{hi=mid}
                        }
                        let p=start+delta*((lo+hi)*0.5);
                        let idx=vertices.len() as u32;vertices.push(p.to_array());idx
                    })
                };
                let triangles=match inside.len(){
                    1=>vec![[crossing(inside[0],outside[0]),crossing(inside[0],outside[1]),crossing(inside[0],outside[2])]],
                    3=>vec![[crossing(outside[0],inside[0]),crossing(outside[0],inside[1]),crossing(outside[0],inside[2])]],
                    2=>{
                        let (a,b,c,d)=(crossing(inside[0],outside[0]),crossing(inside[0],outside[1]),crossing(inside[1],outside[0]),crossing(inside[1],outside[1]));
                        vec![[a,b,c],[b,d,c]]
                    },
                    _=>unreachable!(),
                };
                let outward=xyz(outside[0])-xyz(inside[0]);
                if vertices.len()>1_000_000||faces.len()>2_000_000{return Err(bad("Metaball surface budget exceeded"))}
                for mut tri in triangles{
                    let [a,b,c]=tri.map(|i|Vec3::from_array(vertices[i as usize]));
                    if (b-a).cross(c-a).dot(outward)<0.{tri.swap(1,2)}
                    faces.push(Face{vertices:tri.to_vec(),material_index:0,smooth:true});
                }
            }
        }}}
        Ok(Mesh::new("MetaField",vertices,faces))
    }
}
