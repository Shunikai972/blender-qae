//! OpenVDB file versions 224/225, Tree4<float|Vec3s,5,4,3>, sparse and bounded.
use super::{bit, Reader, SparseGrid};
use aether_core::AetherError;
use std::collections::{BTreeMap,BTreeSet};

type P = [i32;3];
type Matrix = [[f64;4];4];
fn bad(msg:&str)->AetherError {AetherError::InvalidInput(format!("OpenVDB: {msg}"))}
fn valid_matrix(m:&Matrix)->bool{
    let [a,b,c,_]=m;
    let det=a[0]*(b[1]*c[2]-b[2]*c[1])-a[1]*(b[0]*c[2]-b[2]*c[0])+a[2]*(b[0]*c[1]-b[1]*c[0]);
    m.iter().flatten().all(|x|x.is_finite()) && det.is_finite() && det!=0. && [m[0][3],m[1][3],m[2][3],m[3][3]]==[0.,0.,0.,1.]
}
/// Nonlinear frustum in OpenVDB's index domain, before its secondary affine map.
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct FrustumTransform {pub min:[f64;3],pub max:[f64;3],pub taper:f64,pub depth:f64}
impl FrustumTransform{
    fn valid(&self)->bool{self.min.iter().chain(&self.max).all(|x|x.is_finite())&&self.min.iter().zip(self.max).all(|(&a,b)|b>a&&(b-a).is_finite())&&self.taper.is_finite()&&self.taper>0.&&self.depth.is_finite()&&self.depth>0.}
    fn forward(&self,p:[f64;3])->Option<[f64;3]>{
        let l: [f64;3]=std::array::from_fn(|i|self.max[i]-self.min[i]);
        let z=(p[2]-self.min[2])*self.depth/l[2];let scale=((1./self.taper-1.)*z/self.depth+1.)/l[0];
        let q=[(p[0]-self.min[0]-0.5*l[0])*scale,(p[1]-self.min[1]-0.5*l[1])*scale,z];q.iter().all(|v|v.is_finite()).then_some(q)
    }
    fn inverse(&self,p:[f64;3])->Option<[f64;3]>{
        let l:[f64;3]=std::array::from_fn(|i|self.max[i]-self.min[i]);let scale=(1./self.taper-1.)*p[2]/self.depth+1.;
        if scale==0.{return None}let q=[p[0]*l[0]/scale+0.5*l[0]+self.min[0],p[1]*l[0]/scale+0.5*l[1]+self.min[1],p[2]*l[2]/self.depth+self.min[2]];
        q.iter().all(|v|v.is_finite()).then_some(q)
    }
}
pub(super) fn decode_transform(r:&mut Reader<'_>)->Option<(Matrix,Option<FrustumTransform>)>{
    let tag=r.field()?;
    if tag!=b"NonlinearFrustumMap"{return Some((decode_affine(r,tag)?,None))}
    let read=|r:&mut Reader<'_>| Some(f64::from_le_bytes(r.take(8)?.try_into().ok()?));
    let mut min=[0.;3];let mut max=min;for x in min.iter_mut().chain(&mut max){*x=read(r)?}
    let f=FrustumTransform{min,max,taper:read(r)?,depth:read(r)?};if !f.valid(){return None}
    let tag=r.field()?;Some((decode_affine(r,tag)?,Some(f)))
}
fn decode_affine(r:&mut Reader<'_>,tag:&[u8])->Option<Matrix>{
    let read=|r:&mut Reader<'_>| Some(f64::from_le_bytes(r.take(8)?.try_into().ok()?));
    let mut m=[[0.;4];4];m[3][3]=1.;
    match tag {
        b"AffineMap"=>for row in &mut m {for v in row {*v=read(r)?;}},
        b"TranslationMap"|b"ScaleMap"|b"UniformScaleMap"|b"ScaleTranslateMap"|b"UniformScaleTranslateMap"=>{
            if matches!(tag,b"TranslationMap"|b"ScaleTranslateMap"|b"UniformScaleTranslateMap"){for j in 0..3{m[3][j]=read(r)?;}}
            if tag==b"TranslationMap"{for (j,row) in m.iter_mut().enumerate().take(3){row[j]=1.;}}
            else {for (j,row) in m.iter_mut().enumerate().take(3){row[j]=read(r)?;}r.take(12*8)?;}
        },
        _=>return None,
    }
    valid_matrix(&m).then_some(m)
}
impl<const N:usize,T:Copy> SparseGrid<N,T>{
    /// Full mapped world coordinate (not merely the secondary affine part).
    pub fn position_to_world(&self,p:[f64;3])->Option<[f64;3]>{
        let p=match self.frustum{Some(f)=>f.forward(p)?,None=>p};let m=&self.index_to_world;
        let q:[f64;3]=std::array::from_fn(|j|m[3][j]+(0..3).map(|i|p[i]*m[i][j]).sum::<f64>());q.iter().all(|x|x.is_finite()).then_some(q)
    }
    /// World to index, failing explicitly at singular points or invalid affine matrices.
    pub fn position_to_index(&self,p:[f64;3])->Option<[f64;3]>{
        let m=&self.index_to_world;if !valid_matrix(m){return None}
        let [a,b,c]=[m[0],m[1],m[2]].map(|r|[r[0],r[1],r[2]]);
        let cross=|a:[f64;3],b:[f64;3]|[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
        let dot=|a:[f64;3],b:[f64;3]|a.into_iter().zip(b).map(|(x,y)|x*y).sum::<f64>();
        let r=[cross(b,c),cross(c,a),cross(a,b)];let d=dot(a,r[0]);let q=std::array::from_fn(|i|p[i]-m[3][i]);let q=r.map(|v|dot(v,q)/d);
        if !q.iter().all(|x|x.is_finite()){return None}
        match self.frustum{Some(f)=>f.inverse(q),None=>Some(q)}
    }
}
fn base(p:P,side:i32)->P {p.map(|i|i.div_euclid(side)*side)}
fn child_index(p:P,bits:u32,shift:u32)->usize {let a=p.map(|i|((i>>shift) as usize)&((1<<bits)-1)); (a[0]<<(2*bits))|(a[1]<<bits)|a[2]}
/// IEEE-754 binary16, round to nearest, ties to even. Finite inputs only;
/// values rounding to infinity are rejected, rather than silently clamped.
fn half_bits(v:f32)->Option<u16>{
    let b=v.to_bits();let sign=((b>>16)&0x8000) as u16;
    let exp=((b>>23)&255) as i32;let frac=b&0x7fffff;
    if exp==255{return None}
    if exp==0{return Some(sign)}
    let e=exp-127;
    if e>15{return None}
    if e< -25{return Some(sign)}
    fn rne(n:u32,s:u32)->u32{let q=n>>s;let rem=n&((1<<s)-1);let tie=1<<(s-1);q+u32::from(rem>tie||rem==tie&&q&1!=0)}
    let bits=if e< -14{rne(frac|0x800000,(-e-1) as u32)}else{(((e+15) as u32)<<10)+rne(frac,13)};
    if bits>=0x7c00{return None}Some(sign|bits as u16)
}
impl<const N:usize> SparseGrid<N>{
    pub fn from_background(background:[f32;N],index_to_world:Matrix)->Result<Self,AetherError>{
        if !matches!(N,1|3)||!valid_matrix(&index_to_world)||background.iter().any(|x|!x.is_finite()){return Err(bad("grid type, background or affine matrix"))}
        Ok(Self{background,index_to_world,frustum:None,voxel_size:index_to_world[0][..3].iter().map(|x|x*x).sum::<f64>().sqrt(),metadata:BTreeMap::new(),compression:0,tiles:BTreeMap::new(),leaves:BTreeMap::new()})
    }
    /// Construct a nonlinear grid with an explicit secondary affine map.
    pub fn from_frustum(background:[f32;N],affine:Matrix,frustum:FrustumTransform)->Result<Self,AetherError>{
        if !frustum.valid(){return Err(bad("invalid frustum"))}
        let mut g=Self::from_background(background,affine)?;g.frustum=Some(frustum);Ok(g)
    }
    /// Insert independent tiles. Reject overlaps rather than silently erase children.
    pub fn insert_tile(&mut self,origin:P,side:i32,value:[f32;N],active:bool)->Result<(),AetherError>{
        if !matches!(side,8|128|4096)||origin!=base(origin,side)||!value.iter().all(|v|v.is_finite())||self.tiles.len()>=262144 {return Err(bad("tile alignment, limit or value"))}
        if self.tiles.keys().any(|&(s,p)|if s>=side{base(origin,s)==p}else{base(p,side)==origin})||self.leaves.keys().any(|&p|base(p,side)==origin){return Err(bad("overlapping sparse tiles"))}
        self.tiles.insert((side,origin),(value,active));Ok(())
    }
    /// Voxel write with independent value and activation bit. Tile overlaps require prior explicit subdivision.
    pub fn set_voxel(&mut self,p:P,value:[f32;N],active:bool)->Result<(),AetherError>{
        if !value.iter().all(|v|v.is_finite())||[8,128,4096].iter().any(|&s|self.tiles.contains_key(&(s,base(p,s)))){return Err(bad("voxel overlaps tile or invalid value"))}
        let origin=base(p,8);
        if self.leaves.len()>=8192&&!self.leaves.contains_key(&origin){return Err(bad("leaf limit"))}
        let (mask,vals)=self.leaves.entry(origin).or_insert_with(||([0;64],vec![self.background;512]));
        let i=child_index(p,3,0);vals[i]=value;let b=1<<(i%8);
        if active{mask[i/8]|=b}else{mask[i/8]&=!b};Ok(())
    }
}
fn typed_grid<const N:usize,T:WriteScalar>(background:[T;N],index_to_world:Matrix)->Result<SparseGrid<N,T>,AetherError>{
    if !valid_matrix(&index_to_world)||background.iter().any(|x|!x.finite())||!T::accepts(N,std::str::from_utf8(T::tag(N)).map_err(|_|bad("type tag"))?){return Err(bad("grid type, background or affine matrix"))}
    Ok(SparseGrid{background,index_to_world,frustum:None,voxel_size:index_to_world[0][..3].iter().map(|x|x*x).sum::<f64>().sqrt(),metadata:BTreeMap::new(),compression:0,tiles:BTreeMap::new(),leaves:BTreeMap::new()})
}
fn typed_tile<const N:usize,T:WriteScalar>(g:&mut SparseGrid<N,T>,origin:P,side:i32,value:[T;N],active:bool)->Result<(),AetherError>{
    if !matches!(side,8|128|4096)||origin!=base(origin,side)||!value.iter().all(|v|v.finite())||g.tiles.len()>=262144{return Err(bad("tile alignment, limit or value"))}
    if g.tiles.keys().any(|&(s,p)|if s>=side{base(origin,s)==p}else{base(p,side)==origin})||g.leaves.keys().any(|&p|base(p,side)==origin){return Err(bad("overlapping sparse tiles"))}
    g.tiles.insert((side,origin),(value,active));Ok(())
}
fn typed_voxel<const N:usize,T:WriteScalar>(g:&mut SparseGrid<N,T>,p:P,value:[T;N],active:bool)->Result<(),AetherError>{
    if !value.iter().all(|v|v.finite())||[8,128,4096].iter().any(|&s|g.tiles.contains_key(&(s,base(p,s)))){return Err(bad("voxel overlaps tile or invalid value"))}
    let origin=base(p,8);if g.leaves.len()>=8192&&!g.leaves.contains_key(&origin){return Err(bad("leaf limit"))}
    let (mask,vals)=g.leaves.entry(origin).or_insert_with(||([0;64],vec![g.background;512]));
    let i=child_index(p,3,0);vals[i]=value;let b=1<<(i%8);if active{mask[i/8]|=b}else{mask[i/8]&=!b};Ok(())
}
impl<const N:usize>SparseGrid<N,f64>{
    pub fn from_double_background(background:[f64;N],m:Matrix)->Result<Self,AetherError>{typed_grid(background,m)}
    pub fn set_double_voxel(&mut self,p:P,value:[f64;N],active:bool)->Result<(),AetherError>{typed_voxel(self,p,value,active)}
    pub fn insert_double_tile(&mut self,p:P,side:i32,value:[f64;N],active:bool)->Result<(),AetherError>{typed_tile(self,p,side,value,active)}
}
impl SparseGrid<3,i32>{
    pub fn from_int_vector_background(background:[i32;3],m:Matrix)->Result<Self,AetherError>{typed_grid(background,m)}
    pub fn set_int_vector_voxel(&mut self,p:P,value:[i32;3],active:bool)->Result<(),AetherError>{typed_voxel(self,p,value,active)}
    pub fn insert_int_vector_tile(&mut self,p:P,side:i32,value:[i32;3],active:bool)->Result<(),AetherError>{typed_tile(self,p,side,value,active)}
}

pub enum SparseArchiveGrid<'a>{
    Float(&'a str,&'a SparseGrid<1>), Vec3s(&'a str,&'a SparseGrid<3>),
    /// HalfFloat quantizes background, node values and leaf buffers; root tiles retain float32 per OpenVDB.
    FloatHalf(&'a str,&'a SparseGrid<1>), Vec3sHalf(&'a str,&'a SparseGrid<3>),
    Double(&'a str,&'a SparseGrid<1,f64>), Vec3d(&'a str,&'a SparseGrid<3,f64>),
    DoubleHalf(&'a str,&'a SparseGrid<1,f64>), Vec3dHalf(&'a str,&'a SparseGrid<3,f64>),
    Vec3i(&'a str,&'a SparseGrid<3,i32>),
    Int32(&'a str,&'a SparseGrid<1,i32>), Int64(&'a str,&'a SparseGrid<1,i64>), Bool(&'a str,&'a SparseGrid<1,bool>),
}
#[derive(Clone,Copy,Debug)]pub enum SparseEncoding{Raw, Zip, Active, ZipActive}
impl SparseEncoding{fn bits(self)->u32{match self{Self::Raw=>0,Self::Zip=>1,Self::Active=>2,Self::ZipActive=>3}}}
fn field(out:&mut Vec<u8>,v:&[u8]) {out.extend((v.len() as u32).to_le_bytes());out.extend(v)}
fn triple(out:&mut Vec<u8>,p:P){for c in p{out.extend(c.to_le_bytes())}}
trait WriteScalar: super::Scalar{
    fn put(self,o:&mut Vec<u8>);fn tag(n:usize)->&'static [u8];
    fn finite(self)->bool{true}fn bool_value(self)->bool{false}
    fn original(self,b:Self)->bool{self==b}
    fn put_node(self,o:&mut Vec<u8>,half:bool){debug_assert!(!half);self.put(o)}
    fn quantize(self)->Option<Self>{None}
}
impl WriteScalar for f32{
    fn put(self,o:&mut Vec<u8>){o.extend(self.to_le_bytes());}
    fn tag(n:usize)->&'static [u8]{if n==1{b"Tree_float_5_4_3"}else{b"Tree_vec3s_5_4_3"}}
    fn finite(self)->bool{self.is_finite()}
    fn original(self,b:Self)->bool{self.to_bits()==b.to_bits()}
    fn put_node(self,o:&mut Vec<u8>,half:bool){if half{o.extend(half_bits(self).expect("validated float16").to_le_bytes())}else{self.put(o)}}
    fn quantize(self)->Option<Self>{Some(super::f16_bits_to_f32(half_bits(self)?))}
}
macro_rules! wi{($t:ty,$tag:expr)=>{impl WriteScalar for $t{
    fn put(self,o:&mut Vec<u8>){o.extend(self.to_le_bytes());}fn tag(_:usize)->&'static [u8]{$tag}
}}}
impl WriteScalar for i32{
    fn put(self,o:&mut Vec<u8>){o.extend(self.to_le_bytes());}fn tag(n:usize)->&'static[u8]{if n==1{b"Tree_int32_5_4_3"}else{b"Tree_vec3i_5_4_3"}}
}
impl WriteScalar for f64{
    fn put(self,o:&mut Vec<u8>){o.extend(self.to_le_bytes());}
    fn tag(n:usize)->&'static[u8]{if n==1{b"Tree_double_5_4_3"}else{b"Tree_vec3d_5_4_3"}}
    fn finite(self)->bool{self.is_finite()}
    fn original(self,b:Self)->bool{self.to_bits()==b.to_bits()}
    // OpenVDB RealToHalf<double> explicitly converts through float32.
    fn put_node(self,o:&mut Vec<u8>,half:bool){if half{o.extend(half_bits(self as f32).expect("validated half").to_le_bytes())}else{self.put(o)}}
    fn quantize(self)->Option<Self>{Some(super::f16_bits_to_f32(half_bits(self as f32)?) as f64)}
}
wi!(i64,b"Tree_int64_5_4_3");
impl WriteScalar for bool{fn put(self,o:&mut Vec<u8>){o.push(self.into());}fn tag(_:usize)->&'static[u8]{b"Tree_bool_5_4_3"}fn bool_value(self)->bool{self}}
fn payload<const N:usize,T:WriteScalar>(out:&mut Vec<u8>,mask:&[u8],vals:&[[T;N]],bg:[T;N],flags:u32,half:bool){
    let pack=flags&2!=0 && vals.iter().enumerate().all(|(i,&v)|bit(mask,i)||v.iter().zip(bg).all(|(&x,y)|x.original(y)));
    out.push(if pack{0}else{6});
    let mut raw=Vec::new();for (i,v) in vals.iter().enumerate(){if !pack||bit(mask,i){for x in v{x.put_node(&mut raw,half)}}}
    if half&&raw.is_empty(){return}
    if flags&1!=0{
        let zip=crate::zlib_compress_fixed_lz77(&raw);
        if zip.len()<raw.len(){out.extend((zip.len() as i64).to_le_bytes());out.extend(zip);return}
        out.extend((-(raw.len() as i64)).to_le_bytes());
    }out.extend(raw);
}
type Tiles<const N:usize,T>=BTreeMap<usize,([T;N],bool)>;
fn internal<const N:usize,T:WriteScalar>(o:&mut Vec<u8>,n:usize,child:&BTreeSet<usize>,tiles:Option<&Tiles<N,T>>,bg:[T;N],flags:u32,half:bool){
    let mut cm=vec![0;n/8];for &i in child{cm[i/8]|=1<<(i%8);}
    let mut am=vec![0;n/8];let mut vals=vec![bg;n];
    if let Some(t)=tiles{for (&i,&(val,on)) in t{vals[i]=val;if on{am[i/8]|=1<<(i%8);}}}
    o.extend(cm);o.extend(&am);payload(o,&am,&vals,bg,flags,half);
}
fn write_grid<const N:usize,T:WriteScalar>(out:&mut Vec<u8>,name:&str,g:&SparseGrid<N,T>,flags:u32,half:bool)->Result<(),AetherError>{
    if !valid_matrix(&g.index_to_world)||g.background.iter().any(|x|!x.finite()){return Err(bad("invalid transform or background"))}
    let mut tag=T::tag(N).to_vec();if half {tag.extend(b"_HalfFloat");}
    if half && (g.background.iter().any(|x|x.quantize().is_none()) ||
        g.leaves.values().any(|(_,v)|v.iter().flatten().any(|x|x.quantize().is_none())) ||
        g.tiles.iter().any(|(&(s,_),(v,_))|s!=4096&&v.iter().any(|x|x.quantize().is_none()))) {return Err(bad("value outside finite binary16 range"))}
    field(out,name.as_bytes());field(out,&tag);field(out,b"");
    let offset=out.len();out.extend([0;24]);let start=out.len();out.extend(flags.to_le_bytes());
    let mut meta=vec![];for (s,(ty,raw)) in &g.metadata{if keep_grid_metadata(s,ty,raw)?{meta.push((s,(ty,raw)));}}
    if meta.len()+1+usize::from(half)>128{return Err(bad("metadata limit"))}
    out.extend(((meta.len()+1+usize::from(half)) as u32).to_le_bytes());if half{field(out,b"is_saved_as_half_float");field(out,b"bool");field(out,&[1]);}
    for (key,(ty,raw)) in meta{if key.len()>65536||ty.len()>65536||raw.len()>8*1024*1024||out.len().checked_add(12+key.len()+ty.len()+raw.len()).is_none_or(|n|n>256<<20){return Err(bad("metadata size"))}field(out,key.as_bytes());field(out,ty.as_bytes());field(out,raw);}
    field(out,b"name");field(out,b"string");field(out,name.as_bytes());
    if let Some(f)=g.frustum{if !f.valid(){return Err(bad("invalid frustum"))}field(out,b"NonlinearFrustumMap");
        for x in f.min.into_iter().chain(f.max).chain([f.taper,f.depth]){out.extend(x.to_le_bytes());}}
    field(out,b"AffineMap");for v in g.index_to_world.iter().flatten(){out.extend(v.to_le_bytes())}
    out.extend(1u32.to_le_bytes());for x in g.background{if half{x.quantize().expect("validated float16").put(out)}else{x.put(out)}}
    let mut root_tiles=vec![];let mut roots:BTreeMap<P,BTreeSet<usize>>=BTreeMap::new();let mut mids:BTreeMap<P,BTreeSet<usize>>=BTreeMap::new();
    let mut rt:BTreeMap<P,Tiles<N,T>>=BTreeMap::new();let mut mt:BTreeMap<P,Tiles<N,T>>=BTreeMap::new();
    for (&(s,p),&x) in &g.tiles{
        match s{4096=>{root_tiles.push((p,x));},128=>{roots.entry(base(p,4096)).or_default();rt.entry(base(p,4096)).or_default().insert(child_index(p,5,7),x);},8=>{roots.entry(base(p,4096)).or_default().insert(child_index(p,5,7));mids.entry(base(p,128)).or_default();mt.entry(base(p,128)).or_default().insert(child_index(p,4,3),x);},_=>return Err(bad("tile level"))}
    }
    for &p in g.leaves.keys(){roots.entry(base(p,4096)).or_default().insert(child_index(p,5,7));mids.entry(base(p,128)).or_default().insert(child_index(p,4,3));}
    if roots.len()>1024||roots.len()+mids.len()>2048||root_tiles.len()>65536{return Err(bad("internal node limit"))}
    out.extend((root_tiles.len() as u32).to_le_bytes());out.extend((roots.len() as u32).to_le_bytes());
    for (p,(val,on)) in root_tiles{triple(out,p);for v in val{v.put(out);}out.push(u8::from(on));}
    fn coord(p:P,i:usize,bits:u32,side:i32)->P{std::array::from_fn(|j|p[j]+side*(((i>>(bits*(2-j) as u32))&((1<<bits)-1))as i32))}
    let mut order=vec![];
    for (p,child) in roots{
        triple(out,p);internal(out,32768,&child,rt.get(&p),g.background,flags,half);
        for i in child{let mid=coord(p,i,5,128);let slots=&mids[&mid];internal(out,4096,slots,mt.get(&mid),g.background,flags,half);
            for &j in slots{let leaf=coord(mid,j,4,8);out.extend(g.leaves[&leaf].0);order.push(leaf);}
            if out.len()>256<<20{return Err(bad("archive size limit"))}
        }if out.len()>256<<20{return Err(bad("archive size limit"))}
    }
    let block=out.len();
    for leaf in order{let (mask,vals)=&g.leaves[&leaf];out.extend(mask);if T::BOOL{triple(out,leaf);let mut values=[0;64];for (i,v) in vals.iter().enumerate(){if v[0].bool_value(){values[i/8]|=1<<(i%8);}}out.extend(values);}else{payload(out,mask,vals,g.background,flags,half);}
        if out.len()>256<<20{return Err(bad("archive size limit"))}}
    let end=out.len();for (i,pos) in [start,block,end].into_iter().enumerate(){out[offset+8*i..offset+8*i+8].copy_from_slice(&(pos as u64).to_le_bytes());}Ok(())
}

/// All derived OpenVDB file stats are dropped rather than copied stale. Manta's
/// application-defined resolution/voxel_size are distinct from those stats.
pub(super) fn keep_grid_metadata(key:&str,ty:&str,raw:&[u8])->Result<bool,AetherError>{
    match key{
        "name"|"is_saved_as_half_float"=>Ok(false),
        "file_base_resolution"=>{
            if ty!="vec3i"||raw.len()!=12||raw.chunks_exact(4).any(|x|i32::from_le_bytes(x.try_into().unwrap())<=0){return Err(bad("invalid Manta file_base_resolution"))}
            Ok(true)
        }
        "file_voxel_size"=>{
            if ty!="float"||raw.len()!=4{return Err(bad("invalid Manta file_voxel_size type"))}
            let x=f32::from_le_bytes(raw.try_into().unwrap());if !x.is_finite()||x<=0.0{return Err(bad("invalid Manta file_voxel_size"))}Ok(true)
        }
        _=>Ok(!key.starts_with("file_"))
    }
}
/// Mixed ordinary sparse grids and full-width RAW PointDataGrid trees. Points
/// currently require null-codec full precision; ordinary encoding remains
/// caller-selected. No point-grid alias or hidden quantization is performed.
pub fn write_sparse_archive_with_points(grids:&[SparseArchiveGrid<'_>],points:&[(&str,&super::point_data::PointDataGrid)],enc:SparseEncoding)->Result<Vec<u8>,AetherError>{
    let total=grids.len().checked_add(points.len()).ok_or_else(||bad("grid count overflow"))?;
    if total>64{return Err(bad("grid count limit"))}
    let mut out=write_sparse_archive(grids,enc)?;
    let names=crate::parse_vdb_header(&out)?;
    let mut seen:std::collections::BTreeSet<_>=names.grids.into_iter().map(|g|g.name).collect();
    let prefix=crate::openvdb::write_vdb_header_only("ae7e0000-0000-4000-8000-000000000001","AETHER").len();
    out[prefix-4..prefix].copy_from_slice(&(total as u32).to_le_bytes());
    for (name,g) in points{if !seen.insert((*name).to_owned()){return Err(bad("duplicate point grid name"))}g.write_raw_grid(&mut out,name)?;}
    Ok(out)
}

/// Writes mixed sparse grids without physically shared trees.
pub fn write_sparse_archive(grids:&[SparseArchiveGrid<'_>],enc:SparseEncoding)->Result<Vec<u8>,AetherError>{
    write_sparse_archive_with_instances(grids,&[],enc)
}
/// Explicit tree-sharing descriptor. Parent must appear earlier in the archive.
/// Only metadata and transform are distinct; no user-visible values are fabricated.
pub struct SparseGridInstance<'a>{
    pub name:&'a str,
    pub parent:&'a str,
    pub index_to_world:Matrix,
    pub frustum:Option<FrustumTransform>,
    pub metadata:&'a BTreeMap<String,(String,Vec<u8>)>,
}
fn grid_type(g:&SparseArchiveGrid<'_>)->&'static [u8]{
    match *g{
        SparseArchiveGrid::Float(..)=>b"Tree_float_5_4_3",
        SparseArchiveGrid::Vec3s(..)=>b"Tree_vec3s_5_4_3",
        SparseArchiveGrid::FloatHalf(..)=>b"Tree_float_5_4_3_HalfFloat",
        SparseArchiveGrid::Vec3sHalf(..)=>b"Tree_vec3s_5_4_3_HalfFloat",
        SparseArchiveGrid::Double(..)=>b"Tree_double_5_4_3",
        SparseArchiveGrid::Vec3d(..)=>b"Tree_vec3d_5_4_3",
        SparseArchiveGrid::DoubleHalf(..)=>b"Tree_double_5_4_3_HalfFloat",
        SparseArchiveGrid::Vec3dHalf(..)=>b"Tree_vec3d_5_4_3_HalfFloat",
        SparseArchiveGrid::Vec3i(..)=>b"Tree_vec3i_5_4_3",
        SparseArchiveGrid::Int32(..)=>b"Tree_int32_5_4_3",
        SparseArchiveGrid::Int64(..)=>b"Tree_int64_5_4_3",
        SparseArchiveGrid::Bool(..)=>b"Tree_bool_5_4_3"
    }
}
/// Mixed independent grids and physical aliases, in explicit order.
pub fn write_sparse_archive_with_instances(grids:&[SparseArchiveGrid<'_>],instances:&[SparseGridInstance<'_>],enc:SparseEncoding)->Result<Vec<u8>,AetherError>{
    if grids.len().checked_add(instances.len()).is_none_or(|n|n>64){return Err(bad("grid count limit"))}
    let mut out=crate::openvdb::write_vdb_header_only("ae7e0000-0000-4000-8000-000000000001","AETHER");
    let len=out.len();out[len-4..].copy_from_slice(&((grids.len()+instances.len()) as u32).to_le_bytes());
    let mut names=BTreeSet::new();let mut types=BTreeMap::<&str,(&[u8],&str)>::new();
    for grid in grids{
        let name=match *grid{SparseArchiveGrid::Float(n,_)|SparseArchiveGrid::Vec3s(n,_)|SparseArchiveGrid::FloatHalf(n,_)|SparseArchiveGrid::Vec3sHalf(n,_)|SparseArchiveGrid::Double(n,_)|SparseArchiveGrid::Vec3d(n,_)|SparseArchiveGrid::DoubleHalf(n,_)|SparseArchiveGrid::Vec3dHalf(n,_)|SparseArchiveGrid::Vec3i(n,_)|SparseArchiveGrid::Int32(n,_)|SparseArchiveGrid::Int64(n,_)|SparseArchiveGrid::Bool(n,_)=>n};
        if name.is_empty()||name.len()>65536||name.contains('\0')||!names.insert(name){return Err(bad("grid name"))}
        types.insert(name,(grid_type(grid),name));
        match *grid{SparseArchiveGrid::Float(n,g)=>write_grid(&mut out,n,g,enc.bits(),false)?,SparseArchiveGrid::Vec3s(n,g)=>write_grid(&mut out,n,g,enc.bits(),false)?,SparseArchiveGrid::FloatHalf(n,g)=>write_grid(&mut out,n,g,enc.bits(),true)?,SparseArchiveGrid::Vec3sHalf(n,g)=>write_grid(&mut out,n,g,enc.bits(),true)?,SparseArchiveGrid::Double(n,g)=>write_grid(&mut out,n,g,enc.bits(),false)?,SparseArchiveGrid::Vec3d(n,g)=>write_grid(&mut out,n,g,enc.bits(),false)?,SparseArchiveGrid::DoubleHalf(n,g)=>write_grid(&mut out,n,g,enc.bits(),true)?,SparseArchiveGrid::Vec3dHalf(n,g)=>write_grid(&mut out,n,g,enc.bits(),true)?,SparseArchiveGrid::Vec3i(n,g)=>write_grid(&mut out,n,g,enc.bits(),false)?,SparseArchiveGrid::Int32(n,g)=>write_grid(&mut out,n,g,enc.bits(),false)?,SparseArchiveGrid::Int64(n,g)=>write_grid(&mut out,n,g,enc.bits(),false)?,SparseArchiveGrid::Bool(n,g)=>write_grid(&mut out,n,g,enc.bits(),false)?}
    }
    for i in instances{
        if i.name.is_empty()||i.name.len()>65536||i.name.contains('\0')||!names.insert(i.name)||!valid_matrix(&i.index_to_world)||i.frustum.is_some_and(|f|!f.valid()){return Err(bad("instance name or transform"))}
        let (tag,source)=*types.get(i.parent).ok_or_else(||bad("instance requires earlier parent"))?;
        // Half-precision status follows the shared tree, never arbitrary instance metadata.
        let half=tag.ends_with(b"_HalfFloat");
        field(&mut out,i.name.as_bytes());field(&mut out,tag);field(&mut out,source.as_bytes());
        let offset=out.len();out.extend([0;24]);let start=out.len();out.extend(enc.bits().to_le_bytes());
        let mut meta=vec![];for (s,(ty,raw)) in i.metadata{if keep_grid_metadata(s,ty,raw)?{meta.push((s,(ty,raw)));}}
        if meta.len()+1+usize::from(half)>128{return Err(bad("metadata limit"))}
        out.extend(((meta.len()+1+usize::from(half)) as u32).to_le_bytes());if half{field(&mut out,b"is_saved_as_half_float");field(&mut out,b"bool");field(&mut out,&[1]);}
        for (key,(ty,raw)) in meta{if key.len()>65536||ty.len()>65536||raw.len()>8*1024*1024||out.len().checked_add(12+key.len()+ty.len()+raw.len()).is_none_or(|n|n>256<<20){return Err(bad("metadata size"))}field(&mut out,key.as_bytes());field(&mut out,ty.as_bytes());field(&mut out,raw);}
        field(&mut out,b"name");field(&mut out,b"string");field(&mut out,i.name.as_bytes());
        if let Some(f)=i.frustum{field(&mut out,b"NonlinearFrustumMap");for x in f.min.into_iter().chain(f.max).chain([f.taper,f.depth]){out.extend(x.to_le_bytes());}}
        field(&mut out,b"AffineMap");for v in i.index_to_world.iter().flatten(){out.extend(v.to_le_bytes());}
        let end=out.len();out[offset..offset+8].copy_from_slice(&(start as u64).to_le_bytes());out[offset+16..offset+24].copy_from_slice(&(end as u64).to_le_bytes());
        // Resolve aliases to their first actual tree descriptor. OpenVDB itself
        // normally only names that descriptor, so avoid alias-of-alias in output.
        types.insert(i.name,(tag,source));
    }
    Ok(out)
}
