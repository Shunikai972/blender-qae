//! Ordered OpenVDB fog scatter. Never expand sparse tiles into dense arrays.
use crate::CatalogValue as V;
use aether_geometry::Mesh;
use std::collections::BTreeMap;
const LIMIT:usize=1_000_000;
pub(super) type Region=([i32;3],i32,f32);

// MT19937 used by OpenVDB's nonuniform scatter; not used for secrets.
struct Twister{state:[u32;624],i:usize}
impl Twister{
    fn new(seed:u32)->Self{
        let mut state=[0;624];state[0]=seed;
        for i in 1..624{state[i]=1812433253u32.wrapping_mul(state[i-1]^(state[i-1]>>30)).wrapping_add(i as u32)}
        Self{state,i:624}
    }
    fn u32(&mut self)->u32{
        if self.i==624{
            for j in 0..624{
                let b=(self.state[j]&0x80000000)|(self.state[(j+1)%624]&0x7fffffff);
                self.state[j]=self.state[(j+397)%624]^(b>>1)^if b&1!=0{0x9908b0df}else{0};
            }
            self.i=0;
        }
        let mut y=self.state[self.i];self.i+=1;y^=y>>11;y^=(y<<7)&0x9d2c5680;y^=(y<<15)&0xefc60000;y^(y>>18)
    }
    fn real(&mut self)->f64{
        let lo=self.u32() as u64;let hi=self.u32() as u64;
        (((hi<<32)|lo)>>11) as f64 * (1./9007199254740992.)
    }
}
fn order(p:[i32;3])->[i32;12]{std::array::from_fn(|i|match i/3{
    0=>p[i%3]>>12,1=>(p[i%3]>>7)&31,2=>(p[i%3]>>3)&15,_=>p[i%3]&7
})}
fn finite_float(p:&BTreeMap<String,V>,k:&str,d:f64)->Result<f64,&'static str>{
    let x=match p.get(k){None=>d,Some(V::Float(x))=>*x,Some(V::Int(x))=>*x as f64,_=>return Err("invalid float socket")};
    if x.is_finite(){Ok(x)}else{Err("non-finite float socket")}
}
fn world(p:[f64;3],m:&[[f64;4];4])->[f64;3]{
    std::array::from_fn(|j|(m[3][j]+p[0]*m[0][j]+p[1]*m[1][j]+p[2]*m[2][j]) as f32 as f64)
}
pub(super) fn scatter(mut regions:Vec<Region>,matrix:[[f64;4];4],p:&BTreeMap<String,V>)->Result<Mesh,&'static str>{
    if matrix.iter().flatten().any(|v|!v.is_finite()){return Err("invalid grid transform")}
    let size:[f64;3]=std::array::from_fn(|i|matrix[i][..3].iter().map(|x|x*x).sum::<f64>().sqrt());
    if size.iter().any(|&v|v<=0.||!v.is_finite()){return Err("invalid voxel size")}
    if regions.len()>LIMIT{return Err("active region budget exceeded")}
    regions.sort_by_key(|r|order(r.0));
    let mode=match p.get("Mode"){None=>"GRID",Some(V::Text(s))=>s,_=>return Err("invalid volume mode")};
    let mut pts=vec![];
    match mode.to_ascii_uppercase().as_str(){
        "DENSITY_RANDOM"|"RANDOM"=>{
            let density=finite_float(p,"Density",1.)?.max(0.);
            let seed=match p.get("Seed"){None=>0,Some(V::Int(n))=>*n as u32,_=>return Err("invalid seed")};
            let mut rng=Twister::new(seed);
            for (at,side,val) in regions{
                if side<1||!val.is_finite(){return Err("invalid active region")}
                let d=size.iter().product::<f64>()*density*(side as f64).powi(3)*(val as f64);
                if !d.is_finite()||d>LIMIT as f64{return Err("volume point budget exceeded")}
                let n=d.max(0.).trunc() as usize;
                if n>LIMIT-pts.len(){return Err("volume point budget exceeded")}
                let mut emit=|rng:&mut Twister|{
                    // MSVC reference build evaluates Vec3 constructor arguments z, y, x.
                    let (z,y,x)=(rng.real(),rng.real(),rng.real());
                    let q=std::array::from_fn(|j|at[j] as f64-0.5+side as f64*[x,y,z][j]);
                    pts.push(world(q,&matrix));
                };
                for _ in 0..n{emit(&mut rng);}
                if rng.real()<d.fract(){emit(&mut rng);}
                if pts.len()>LIMIT{return Err("volume point budget exceeded")}
            }
        },
        "DENSITY_GRID"|"GRID"=>{
            let step=match p.get("Spacing"){Some(V::Vec3(s))=>std::array::from_fn(|j|s[j].abs()/size[j]),None=>[1.;3],_=>return Err("invalid grid spacing")};
            if step.iter().any(|v|!v.is_finite()){return Err("invalid grid spacing")}
            let threshold=finite_float(p,"Threshold",0.1)?;
            if step.iter().all(|&x|x>=0.0001){
                for (at,side,val) in regions{
                    if side<1||!val.is_finite(){return Err("invalid active region")}
                    if (val as f64)<threshold{continue}
                    let lo:[i64;3]=std::array::from_fn(|j|((at[j] as f64-0.5)/step[j]).ceil() as i64);
                    let hi:[i64;3]=std::array::from_fn(|j|((at[j] as f64+side as f64-0.5)/step[j]).ceil() as i64);
                    let n=(0..3).try_fold(1usize,|x,j|x.checked_mul(usize::try_from(hi[j]-lo[j]).ok()?)).ok_or("grid sample count overflow")?;
                    if n>LIMIT-pts.len(){return Err("volume point budget exceeded")}
                    if n==0{continue}
                    for x in lo[0]..hi[0]{for y in lo[1]..hi[1]{for z in lo[2]..hi[2]{
                        pts.push(world([x as f64*step[0],y as f64*step[1],z as f64*step[2]],&matrix));
                    }}}
                }
            }
        },_=>return Err("unknown volume distribution mode")
    }
    if pts.iter().flatten().any(|x|!x.is_finite()){return Err("non-finite world point")}
    Ok(Mesh::new("VolumePoints",pts,vec![]))
}
pub(crate) fn node(p:&BTreeMap<String,V>)->Result<Mesh,&'static str>{
    let input=p.get("Volume").or_else(||p.get("Grid")).ok_or("missing volume input")?;
    match input{
        V::Grid{dims,voxel_size:vs,origin,values}=>{
            let n=dims.iter().try_fold(1usize,|a,&x|a.checked_mul(x)).ok_or("grid size overflow")?;
            if n!=values.len()||n>LIMIT||!vs.is_finite()||*vs<=0.{return Err("invalid grid dimension or voxel size")}
            let mut regions=vec![];
            for (i,&v) in values.iter().enumerate(){if v!=0.{
                let at=[(i%dims[0]) as i32,((i/dims[0])%dims[1]) as i32,((i/dims[0])/dims[1]) as i32];
                regions.push((at,1,v as f32));
            }}
            let matrix=std::array::from_fn(|i|std::array::from_fn(|j|if i==3&&j<3{origin[j]+0.5*vs}else if i==3&&j==3{1.}else if i==j{*vs}else{0.}));
            scatter(regions,matrix,p)
        },
        V::Bytes(bytes)=>{
            let name=match p.get("Grid Name"){None=>"density",Some(V::Text(name))=>name,_=>return Err("invalid VDB grid name")};
            let g=aether_io::vdb_dense::read_sparse_grid::<1>(bytes,name).ok_or("unsupported or malformed scalar VDB grid")?;
            let regions:Vec<_>=g.active_regions().take(LIMIT+1).map(|(at,side,[v])|(at,side,v)).collect();
            scatter(regions,g.index_to_world,p)
        },
        _=>Err("expected scalar volume grid or VDB bytes")
    }
}

