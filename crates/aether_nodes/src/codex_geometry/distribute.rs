//! Deterministic Blender 5.2.2 surface sampling. Points carry their triangle
//! and barycentric coordinates through both elimination passes. The distance
//! pass sees *all* candidates, including those later discarded by density.
use crate::CatalogValue as V;
use aether_geometry::{AttributeValues as A, CustomAttribute, Mesh};
use std::collections::{BTreeMap, HashMap};

type Sockets = BTreeMap<String, V>;
type Triple = [f32; 3];

fn mix(w: Triple, v: Triple) -> f32 { w[0]*v[0]+w[1]*v[1]+w[2]*v[2] }

pub(super) fn lookup_hash(words: &[u32]) -> u32 {
    let base = 0xdead_beefu32.wrapping_add((words.len() as u32)*4+13);
    let [mut a,mut b,mut c] = std::array::from_fn(|i| base.wrapping_add(*words.get(i).unwrap_or(&0)));
    macro_rules! step { ($x:ident,$y:ident,$r:literal) => { $x=($x^$y).wrapping_sub($y.rotate_left($r)); } }
    step!(c,b,14); step!(a,c,11); step!(b,a,25); step!(c,b,16); step!(a,c,4); step!(b,a,14); step!(c,b,24); c
}

#[derive(Clone,Copy)]
struct Tri { v: [usize;3], c: [usize;3], face: usize }
impl Tri {
    fn indices(&self, domain:&str)->Option<[usize;3]> {
        match domain {"POINT"=>Some(self.v),"CORNER"=>Some(self.c),"FACE"=>Some([self.face;3]),_=>None}
    }
}
enum Field<'a>{ Constant(f32), Named(&'a CustomAttribute) }
impl<'a> Field<'a> {
    fn read(m:&'a Mesh, val:Option<&V>, default:f32)->Result<Self,&'static str>{
        Ok(match val {
            None=>Self::Constant(default),
            Some(V::Bool(v))=>Self::Constant(*v as u8 as f32),
            Some(V::Int(v))=>Self::Constant(*v as f32),
            Some(V::Float(v)) if (*v as f32).is_finite()=>Self::Constant(*v as f32),
            Some(V::Text(name))=>Self::Named(m.custom_attributes.iter().find(|a|&a.name==name).ok_or("missing named field")?),
            _=>return Err("invalid density/selection field")
        })
    }
    fn corners(&self,t:Tri)->Result<Triple,&'static str>{
        match self {
            Self::Constant(v)=>Ok([*v;3]),
            Self::Named(a)=>{
                let mut out=[0.;3];let ix=t.indices(&a.domain).ok_or("unsupported field domain")?;
                for (j,i) in ix.into_iter().enumerate(){out[j]=match &a.values{
                    A::Float(v)=>*v.get(i).ok_or("short float field")?,
                    A::Int(v)=>*v.get(i).ok_or("short int field")? as f32,
                    A::Bool(v)=>*v.get(i).ok_or("short bool field")? as u8 as f32,
                    _=>return Err("expected scalar field")
                };if !out[j].is_finite(){return Err("non-finite field")}}
                Ok(out)
            }
        }
    }
}

#[derive(Clone,Copy)]
struct Point { p: Triple, w: Triple, tri: usize, h: u32 }

fn interpolate(a:&CustomAttribute, points:&[Point], tris:&[Tri])->Result<A,&'static str>{
    // Face values (including integers outside the exact f32 range) are copied.
    macro_rules! map {($data:expr, $ctor:path, $blend:expr)=>{{
        let d=$data;
        let v=points.iter().map(|p|{
            let ix=tris[p.tri].indices(&a.domain).ok_or("attribute domain")?;
            let a=*d.get(ix[0]).ok_or("attribute cardinality")?;
            if ix[0]==ix[1] && ix[1]==ix[2] { return Ok(a); }
            let b=*d.get(ix[1]).ok_or("attribute cardinality")?;
            let c=*d.get(ix[2]).ok_or("attribute cardinality")?;
            Ok(($blend)(p.w,a,b,c))
        }).collect::<Result<Vec<_>,&'static str>>()?;
        Ok($ctor(v))
    }}}
    match &a.values{
        A::Float(d)=>map!(d,A::Float,|w,a,b,c|mix(w,[a,b,c])),
        A::Int(d)=>map!(d,A::Int,|w,a:i32,b:i32,c:i32|mix(w,[a as f32,b as f32,c as f32]).round() as i32),
        A::Bool(d)=>map!(d,A::Bool,|w,a:bool,b:bool,c:bool|mix(w,[a as u8 as f32,b as u8 as f32,c as u8 as f32])>=0.5),
        A::Vec3(d)=>map!(d,A::Vec3,|w,a:Triple,b:Triple,c:Triple|std::array::from_fn(|k|mix(w,[a[k],b[k],c[k]]))),
    }
}

fn scalar(p:&Sockets,k:&str,d:f32)->Result<f32,&'static str>{
    let x=match p.get(k){None=>d,Some(V::Float(x))=>*x as f32,Some(V::Int(x))=>*x as f32,_=>return Err("expected scalar")};
    if x.is_finite(){Ok(x)}else{Err("non-finite scalar")}
}

// Keep a spatial index of only the candidates which survive the distance pass.
// This is equivalent to processing candidate neighborhoods in input order.
fn poisson(points:&mut Vec<Point>,distance:f32,factors:&[Triple])->Result<(),&'static str>{
    let mut dead=vec![false;points.len()];
    let mut bins:HashMap<[i64;3],Vec<usize>>=HashMap::new();
    if distance>0. {
        let d2=distance*distance;
        for (i,p) in points.iter().enumerate() {
            let raw=p.p.map(|x|(x as f64/distance as f64).floor());
            if raw.iter().any(|&v|v.abs()>=(1u64<<61) as f64){return Err("spatial bin index exceeds safe range")}
            let cell=raw.map(|v|v as i64);
            'near:for x in -1..=1 {for y in -1..=1{for z in -1..=1{
                if let Some(neighbors)=bins.get(&[cell[0]+x,cell[1]+y,cell[2]+z]){
                    for &j in neighbors{
                        let [a,b,c]=std::array::from_fn(|k|p.p[k]-points[j].p[k]);
                        if a*a+b*b+c*c<=d2 {dead[i]=true;break 'near;}
                    }
                }
            }}}
            if !dead[i]{bins.entry(cell).or_default().push(i);}
        }
    }
    for i in (0..points.len()).rev(){let p=points[i];
        if dead[i]||p.h as f32/u32::MAX as f32>mix(p.w,factors[p.tri]){points.swap_remove(i);}
    }
    Ok(())
}

fn point_normal(m:&Mesh,t:Tri,p:Point)->Result<Triple,&'static str>{
    let f=&m.faces[t.face];
    if !f.smooth {return m.face_normals.get(t.face).map(|p|p.map(|x|x as f32)).ok_or("missing face normals")}
    let mut v=[[0.;3];3];
    for j in 0..3{v[j]=m.vertex_normals.get(t.v[j]).ok_or("missing vertex normals")?.map(|x|x as f32);}
    let n=std::array::from_fn(|k|mix(p.w,[v[0][k],v[1][k],v[2][k]]));
    let len=mix(n,n).sqrt();Ok(if len>0.{n.map(|x|x/len)}else{n})
}

// Local Z follows the normal; the roll uses Blender's +Y up-track convention.
fn normal_rotation(n:Triple)->[f64;4]{
    let len=mix(n,n).sqrt();if len==0.{return [1.,0.,0.,0.]}
    let mut axis=[-n[1],n[0],0.];if n[0].abs()+n[1].abs()<0.0001{axis[0]=1.;}
    let inv=1./mix(axis,axis).sqrt();let (s,w)=((n[2]/len).clamp(-1.,1.).acos()*0.5).sin_cos();
    let x=axis[0]*inv*s;let y=axis[1]*inv*s;
    // Keep signed zeros at the vertical poles: they determine the chosen roll.
    let fx=(2.*(w as f64*y as f64 + x as f64*0.)) as f32;
    let fy=(2.*(-(w as f64)*x as f64 + y as f64*0.)) as f32;
    let (s,c)=(-0.5*(-fx).atan2(-fy)).sin_cos();
    let [a,b,d]=n.map(|v|v*s/len);
    let q=[c*w-a*x-b*y,c*x+a*w-d*y,c*y+b*w+d*x,d*w+a*y-b*x];
    let length=q.iter().map(|x|x*x).sum::<f32>().sqrt();q.map(|x|(x/length) as f64)
}

pub(crate) fn evaluate(m:&Mesh,p:&Sockets)->Result<V,&'static str>{
    let poisson_mode=match p.get("Mode").or_else(||p.get("Distribute Method")){
        None=>false,Some(V::Text(t))=>match t.to_ascii_uppercase().as_str(){
            "RANDOM"=>false,"POISSON"|"POISSON_DISK"|"POISSON DISK"=>true,_=>return Err("unknown distribution method")},
        _=>return Err("invalid distribution method")
    };
    let seed=match p.get("Seed"){None=>0,Some(V::Int(v))=>*v as u32,_=>return Err("expected integer seed")};
    let density=Field::read(m,p.get(if poisson_mode{"Density Factor"}else{"Density"}),if poisson_mode{1.}else{10.})?;
    let selection=Field::read(m,p.get("Selection"),1.)?;
    let dmax=scalar(p,"Density Max",10.)?.max(0.);
    let dist=scalar(p,"Distance Min",0.)?.max(0.);
    let mut tris=Vec::new();let mut points=Vec::new();let mut factors=Vec::new();let mut offset=0usize;
    for (fi,face) in m.faces.iter().enumerate(){
        for j in 1..face.vertices.len().saturating_sub(1){
            if tris.len()>=super::LIMIT {return Err("triangle budget exceeded")}
            let v=[0,j,j+1].map(|k|face.vertices[k] as usize);
            let c=[offset,offset+j,offset+j+1];
            let tri=Tri{v,c,face:fi};
            let mut xyz=[[0.;3];3];
            for k in 0..3{xyz[k]=m.vertices.get(v[k]).ok_or("invalid vertex index")?.map(|a|a as f32);}
            if xyz.iter().flatten().any(|&v|!v.is_finite()){return Err("non-finite vertex")}
            let a:Triple=std::array::from_fn(|k|xyz[1][k]-xyz[0][k]);
            let b:Triple=std::array::from_fn(|k|xyz[2][k]-xyz[0][k]);
            let n=[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
            let dens=density.corners(tri)?;let mask=selection.corners(tri)?;
            let corner:Triple=std::array::from_fn(|k|if mask[k]!=0.{dens[k].max(0.)}else{0.});
            let x=(0.5*mix(n,n).sqrt()) * if poisson_mode{dmax}else{(corner[0]+corner[1]+corner[2])/3.};
            if !x.is_finite()||x>super::LIMIT as f32{return Err("candidate budget exceeded")}
            let ti=tris.len();tris.push(tri);factors.push(corner);
            let mut rng=super::generator(ti as u32,seed);
            let count=x as usize + usize::from(x.fract()>rng());
            if count+points.len()>super::LIMIT{return Err("candidate budget exceeded")}
            for _ in 0..count{let(mut x,mut y)=(rng(),rng());if x+y>1.{x=1.-x;y=1.-y;}
                let w=[x,y,1.-x-y];let h=lookup_hash(&w.map(f32::to_bits));
                points.push(Point{p:std::array::from_fn(|k|mix(w,[xyz[0][k],xyz[1][k],xyz[2][k]])),w,tri:ti,h});
            }
        }
        offset=offset.checked_add(face.vertices.len()).ok_or("corner overflow")?;
    }
    if poisson_mode{poisson(&mut points,dist,&factors)?}
    if let Some(output)=p.get("Output"){
        match output{
            V::Text(s) if s=="Points"=>{},
            V::Text(s) if matches!(s.as_str(),"Normal"|"Rotation")=>{
                let i=match p.get("Index"){None=>0,Some(V::Int(i))=>usize::try_from(*i).map_err(|_|"invalid point index")?,_=>return Err("integer point index required")};
                let pt=*points.get(i).ok_or("point index out of bounds")?;
                let n=point_normal(m,tris[pt.tri],pt)?;
                return Ok(if s=="Normal"{V::Vec3(n.map(f64::from))}else{V::Quat(normal_rotation(n))});
            },_=>return Err("unknown point distribution output")
        }
    }
    let mut out=Mesh::new("DistributedPoints",points.iter().map(|p|p.p.map(f64::from)).collect(),vec![]);
    let count=points.len();
    let mut attr=|name:&str,values|out.custom_attributes.push(CustomAttribute{name:name.into(),domain:"POINT".into(),values});
    attr("id",A::Int(points.iter().map(|p|lookup_hash(&[p.h,p.tri as u32]) as i32).collect()));
    attr("radius",A::Float(vec![0.05;count]));
    let mut total=0usize;
    for a in &m.custom_attributes{
        if matches!(a.name.as_str(),"position"|"id"|"radius")||!matches!(a.domain.as_str(),"POINT"|"CORNER"|"FACE"){continue}
        total=total.checked_add(count).ok_or("attribute budget")?;
        if total>8_000_000{return Err("attribute budget exceeded")}
        attr(&a.name,interpolate(a,&points,&tris)?);
    }
    Ok(V::Geometry(out))
}
