//! Bounded OpenVDB 5/4/3 PointDataGrid multi-pass reader.
//! Tested scope: constant stride 1, homogeneous descriptors, sparse active point
//! voxels, Null/Truncate/FixedPoint8 position arrays, raw/ZIP/Blosc topology,
//! real paged and unpaged attribute streams. Nonaffine/alias/groups/unknown
//! codecs/point inactive masks are explicitly rejected, not substituted.
use super::{Reader,SparseGrid,bit,sparse_values,sparse_io,parse_vdb_header,f16_bits_to_f32};
use aether_core::AetherError;
use std::collections::{BTreeMap,BTreeSet};

type Result<T> = std::result::Result<T,AetherError>;
type P = [i32;3];
type Map = [[f64;4];4];
type Meta = BTreeMap<String,(String,Vec<u8>)>;
fn bad(msg:&str)->AetherError{AetherError::ParseError(format!("OpenVDB PointDataGrid: {msg}"))}
fn need<T>(v:Option<T>,ctx:&str)->Result<T>{v.ok_or_else(||bad(ctx))}
fn take<'a>(r:&mut Reader<'a>,n:usize)->Result<&'a[u8]>{need(r.take(n),"truncated buffer")}
fn word(r:&mut Reader<'_>)->Result<u32>{need(r.word(),"truncated word")}
fn short(r:&mut Reader<'_>)->Result<u16>{Ok(u16::from_le_bytes(take(r,2)?.try_into().unwrap()))}
fn wide(r:&mut Reader<'_>)->Result<u64>{Ok(u64::from_le_bytes(take(r,8)?.try_into().unwrap()))}
fn iword(r:&mut Reader<'_>)->Result<i32>{Ok(word(r)? as i32)}
fn coord(r:&mut Reader<'_>)->Result<P>{Ok([iword(r)?,iword(r)?,iword(r)?])}
fn text(r:&mut Reader<'_>)->Result<String>{let s=need(r.field(),"truncated name")?;if s.len()>1024{return Err(bad("field name limit"))}std::str::from_utf8(s).map(str::to_owned).map_err(|_|bad("invalid UTF8 name"))}
fn meta(r:&mut Reader<'_>)->Result<Meta>{
    let n=word(r)?;if n>128{return Err(bad("metadata limit"))}let mut m=Meta::new();let mut size=0usize;
    for _ in 0..n{let k=text(r)?;let t=text(r)?;let d=need(r.field(),"metadata payload")?;size=size.checked_add(d.len()).ok_or_else(||bad("metadata overflow"))?;if size>8*1024*1024||m.insert(k,(t,d.to_vec())).is_some(){return Err(bad("metadata size/duplicate"))}}
    Ok(m)
}
fn decompress(s:&[u8],n:usize)->Result<Vec<u8>>{let a=crate::blosc::blosc_decompress(s,n).map_err(|_|bad("Blosc point block"))?;if a.len()!=n{return Err(bad("Blosc decoded length"))}Ok(a)}

/// Limits for stored point leaf blocks, point count and expanded typed column
/// bytes. Hard caps still apply; never expands the grid bounding box.
#[derive(Clone,Copy,Debug)]
pub struct PointDataBudget{pub max_leaf_blocks:usize,pub max_points:usize,pub max_attribute_bytes:usize}
impl Default for PointDataBudget{fn default()->Self{Self{max_leaf_blocks:8192,max_points:2_000_000,max_attribute_bytes:128*1024*1024}}}
#[derive(Clone,Debug)]
pub enum PointAttributeValues{Vec3f(Vec<[f32;3]>),I32(Vec<i32>)}
impl PointAttributeValues{pub fn len(&self)->usize{match self{Self::Vec3f(v)=>v.len(),Self::I32(v)=>v.len()}}pub fn is_empty(&self)->bool{self.len()==0}}
#[derive(Clone,Debug)]
pub struct PointAttribute{pub name:String,pub value_type:String,pub codec:String,pub values:PointAttributeValues}
#[derive(Clone,Debug)]
pub struct PointLeafBlock{pub origin:P,pub active_mask:[u8;64],pub offsets:[u32;512],pub point_base:usize,pub attribute_flags:Vec<u8>}
#[derive(Clone,Copy,Debug)]
pub struct PointDataRef{pub column_index:usize,pub voxel:P,pub local_offset:[f32;3],pub index_position:[f64;3],pub world_position:[f64;3]}
#[derive(Clone,Debug)]
pub struct PointDataGrid{
    index_to_world:Map,metadata:Meta,descriptor_metadata:Meta,compression:u32,half_tag:bool,
    leaves:Vec<PointLeafBlock>,columns:Vec<PointAttribute>,position_column:usize,count:usize,
}
impl PointDataGrid{
    pub fn index_to_world(&self)->&Map{&self.index_to_world}
    pub fn metadata(&self)->&Meta{&self.metadata}
    pub fn descriptor_metadata(&self)->&Meta{&self.descriptor_metadata}
    pub fn compression(&self)->u32{self.compression}
    pub fn is_half_tag(&self)->bool{self.half_tag}
    pub fn point_count(&self)->usize{self.count}
    pub fn leaves(&self)->&[PointLeafBlock]{&self.leaves}
    pub fn columns(&self)->&[PointAttribute]{&self.columns}
    pub fn attribute(&self,name:&str)->Option<&PointAttribute>{self.columns.iter().find(|c|c.name==name)}
    /// Same deterministic leaf + voxel + per-voxel ordinal as every typed column.
    pub fn iter_points(&self)->impl Iterator<Item=PointDataRef>+'_ {
        let PointAttributeValues::Vec3f(p)=&self.columns[self.position_column].values else {unreachable!("validated P descriptor")};
        self.leaves.iter().flat_map(move|l|(0..512).flat_map(move|v|{
            let start=if v==0 {0}else{l.offsets[v-1]};let end=l.offsets[v];
            let voxel=std::array::from_fn(|j|l.origin[j]+(((v>>(3*(2-j)))&7) as i32));
            (start..end).map(move|i|{
                let index=l.point_base+i as usize;let local=p[index];
                let idx=std::array::from_fn(|j|voxel[j] as f64+local[j] as f64);
                let world=std::array::from_fn(|j|self.index_to_world[3][j]+(0..3).map(|k|idx[k]*self.index_to_world[k][j]).sum::<f64>());
                PointDataRef{column_index:index,voxel,local_offset:local,index_position:idx,world_position:world}
            })
        }))
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Codec{Vec3Null,Vec3Half,Vec3Fixed8,IntNull,IntHalf}
impl Codec{
    fn parse(t:&str,c:&str)->Result<Self>{match (t,c){("vec3s","null")=>Ok(Self::Vec3Null),("vec3s","trnc")=>Ok(Self::Vec3Half),("vec3s","fxpt8")=>Ok(Self::Vec3Fixed8),("int32","null")=>Ok(Self::IntNull),("int32","trnc")=>Ok(Self::IntHalf),_=>Err(bad(&format!("unsupported attribute type/codec {t}/{c}")))}}
    fn width(self)->usize{match self{Self::Vec3Null=>12,Self::Vec3Half=>6,Self::Vec3Fixed8=>3,Self::IntNull=>4,Self::IntHalf=>2}}
    fn decoded_width(self)->usize{if self.vector(){12}else{4}}
    fn vector(self)->bool{matches!(self,Self::Vec3Null|Self::Vec3Half|Self::Vec3Fixed8)}
    fn append(self,values:&mut PointAttributeValues,raw:&[u8],n:usize,uniform:bool)->Result<()>{
        let width=self.width();if raw.len()!=width.checked_mul(if uniform{1}else{n}).ok_or_else(||bad("attribute width overflow"))?{return Err(bad("attribute storage length"))}
        for i in 0..n{let start=if uniform{0}else{i*width};let v=&raw[start..start+width];
            match values{
                PointAttributeValues::Vec3f(out) if self.vector()=>{
                    let f:[f32;3]=match self{
                        Self::Vec3Null=>std::array::from_fn(|j|f32::from_le_bytes(v[j*4..j*4+4].try_into().unwrap())),
                        Self::Vec3Half=>std::array::from_fn(|j|f16_bits_to_f32(u16::from_le_bytes(v[j*2..j*2+2].try_into().unwrap()))),
                        Self::Vec3Fixed8=>std::array::from_fn(|j|v[j] as f32/255.0-0.5),
                        _=>unreachable!()
                    };
                    if f.iter().any(|x|!x.is_finite()){return Err(bad("non-finite point attribute"))}out.push(f);
                }
                PointAttributeValues::I32(out) if !self.vector()=>out.push(match self{Self::IntNull=>i32::from_le_bytes(v.try_into().unwrap()),Self::IntHalf=>i16::from_le_bytes(v.try_into().unwrap()) as i32,_=>unreachable!()}),
                _=>return Err(bad("attribute storage type"))
            }
        }
        Ok(())
    }
}
#[derive(Clone,Debug,PartialEq,Eq)]
struct Spec{ty:String,codec_name:String,codec:Codec,name:String}
#[derive(Clone,Debug,PartialEq,Eq)]
struct Descriptor{specs:Vec<Spec>,metadata:Meta,position:usize}
fn desc(r:&mut Reader<'_>,n:usize)->Result<Descriptor>{
    if wide(r)?!=n as u64{return Err(bad("descriptor count differs from pass count"))}
    let mut specs=Vec::with_capacity(n);
    for _ in 0..n{let ty=text(r)?;let codec_name=text(r)?;let codec=Codec::parse(&ty,&codec_name)?;specs.push(Spec{ty,codec_name,codec,name:String::new()})}
    let mut names=BTreeSet::new();
    for _ in 0..n{let name=text(r)?;let i=usize::try_from(wide(r)?).map_err(|_|bad("descriptor attribute index"))?;if name.is_empty()||!names.insert(name.clone())||i>=n||!specs[i].name.is_empty(){return Err(bad("duplicate descriptor name/index"))}specs[i].name=name;}
    if wide(r)?!=0{return Err(bad("point groups unsupported"))}
    let metadata=meta(r)?;
    let position=need(specs.iter().position(|x|x.name=="P"&&x.codec.vector()),"missing Vec3s P")?;
    if specs.iter().any(|x|x.codec==Codec::Vec3Fixed8&&x.name!="P"){return Err(bad("fixedpoint8 non-position range unsupported"))}
    Ok(Descriptor{specs,metadata,position})
}
#[derive(Clone,Copy,Debug)]
struct AttrMeta{bytes:usize,flags:u8,paged:bool,uniform:bool,count:usize}
fn attr_meta(r:&mut Reader<'_>,spec:&Spec,b:PointDataBudget)->Result<AttrMeta>{
    let bytes=usize::try_from(wide(r)?).map_err(|_|bad("attribute length"))?.checked_sub(6).ok_or_else(||bad("attribute metadata length"))?;
    let flags=take(r,1)?[0];let ser=take(r,1)?[0];let count=word(r)? as usize;
    if flags&8==0||flags&!0x1b!=0||ser&!0xb!=0{return Err(bad("unsupported variable-stride/attribute metadata flags"))}
    if ser&1!=0&&word(r)?!=1{return Err(bad("nonunit stride unsupported"))}
    let paged=ser&8!=0;let uniform=ser&2!=0;
    let storage=spec.codec.width().checked_mul(if uniform{1}else{count}).ok_or_else(||bad("attribute size overflow"))?;
    if count==0||count>b.max_points||storage>b.max_attribute_bytes||bytes>b.max_attribute_bytes||bytes==0||((paged||uniform)&&bytes!=storage){return Err(bad("attribute metadata size/budget"))}
    Ok(AttrMeta{bytes,flags,paged,uniform,count})
}
fn internal(r:&mut Reader<'_>,grid:&SparseGrid<1,i32>,root:P,bits:usize,side:i32,b:&PointDataBudget,remain:&mut usize,leaves:&mut Vec<(P,[u8;64])>)->Result<()>{
    *remain=remain.checked_sub(1).ok_or_else(||bad("internal node budget"))?;
    let n=1usize<<(bits*3);let child=take(r,n/8)?;let active=take(r,n/8)?;
    let vals=need(sparse_values(r,grid,active),"internal topology values")?;
    for (i,[v]) in vals.into_iter().enumerate(){
        if bit(child,i){
            if bit(active,i){return Err(bad("active tile overlaps child"))}
            let mut p=root;
            for j in 0..3{p[j]=p[j].checked_add(side*((i>>(bits*(2-j)))&((1<<bits)-1))as i32).ok_or_else(||bad("coordinate overflow"))?;}
            if bits==5{internal(r,grid,p,4,8,b,remain,leaves)?}
            else{if leaves.len()>=b.max_leaf_blocks{return Err(bad("point leaf budget"))}leaves.push((p,take(r,64)?.try_into().unwrap()));}
        }else if v!=0||bit(active,i){return Err(bad("nonempty internal point tile unsupported"))}
    }
    Ok(())
}
#[derive(Clone,Copy,Debug)]
struct Page{wire:i32,raw:usize}
fn page_headers(r:&mut Reader<'_>,m:&[Vec<AttrMeta>],attr:usize,b:PointDataBudget)->Result<Vec<Page>>{
    let mut remain=0usize;let mut pages=vec![];
    for row in m{let a=row[attr];if !a.paged{continue}if remain==0{
        let wire=iword(r)?;
        let raw=if wire>0 {let n=iword(r)?;usize::try_from(n).map_err(|_|bad("negative page raw length"))?}
                else{usize::try_from(wire.checked_neg().ok_or_else(||bad("page wire length overflow"))?).map_err(|_|bad("negative page raw length"))?};
        if raw==0||raw>b.max_attribute_bytes||wire.unsigned_abs() as usize>b.max_attribute_bytes{return Err(bad("page byte budget"))}
        pages.push(Page{wire,raw});remain=raw;
    } remain=remain.checked_sub(a.bytes).ok_or_else(||bad("attribute crossing page boundary"))?;}
    if remain!=0{return Err(bad("page length not exhausted"))}Ok(pages)
}
/// Read real OpenVDB v224/v225 PointDataGrid. This bounded implementation supports
/// the tested homogeneous vec3s/int32 Mantaflow attributes and refuses unknown
/// codec/type/descriptor layouts, aliases, point groups and nonlinear transforms.
pub fn read_point_data_grid(data:&[u8],name:&str,budget:PointDataBudget)->Result<PointDataGrid>{
    if data.len()>256*1024*1024{return Err(bad("archive size cap"))}
    let b=PointDataBudget{max_leaf_blocks:budget.max_leaf_blocks.min(8192),max_points:budget.max_points.min(2_000_000),max_attribute_bytes:budget.max_attribute_bytes.min(128*1024*1024)};
    let h=parse_vdb_header(data)?;
    let g=need(h.grids.iter().find(|g|g.name==name),"grid not found")?;
    if !matches!(h.file_version,224|225)||!matches!(g.grid_type.as_str(),"Tree_ptdataidx32_5_4_3"|"Tree_ptdataidx32_5_4_3_HalfFloat"){return Err(bad("unsupported version/grid type"))}
    if !g.instance_parent.is_empty(){return Err(bad("point tree alias unsupported"))}
    let body=need(data.get(g.grid_pos as usize..g.block_pos as usize),"topology extent")?;
    let mut r=Reader(body,false,4);let compression=word(&mut r)?;
    if compression>7||compression&5==5{return Err(bad("compression flags"))}
    let metadata=meta(&mut r)?;
    let (index_to_world,frustum)=need(sparse_io::decode_transform(&mut r),"point transform")?;
    if frustum.is_some(){return Err(bad("nonlinear point transform unsupported"))}
    if word(&mut r)?!=1||word(&mut r)?!=0{return Err(bad("point tree count/background"))}
    let tiles=word(&mut r)?;let roots=word(&mut r)?;
    if tiles!=0||roots>1024{return Err(bad("point root tiles or budget"))}
    let dummy=SparseGrid::<1,i32>{voxel_size:0.0,index_to_world,frustum:None,metadata:Default::default(),compression,background:[0],tiles:Default::default(),leaves:Default::default()};
    let mut topology=vec![];let mut seen=BTreeSet::new();let mut remain=2048;
    for _ in 0..roots{let p=coord(&mut r)?;if p.iter().any(|x|x%4096!=0)||!seen.insert(p){return Err(bad("unaligned/duplicate point root"))}internal(&mut r,&dummy,p,5,128,&b,&mut remain,&mut topology)?;}
    if !r.0.is_empty(){return Err(bad("trailing topology bytes"))}
    r.0=need(data.get(g.block_pos as usize..g.end_pos as usize),"point data extent")?;
    if topology.is_empty(){return Err(bad("empty point tree not yet supported"))}
    let passes=short(&mut r)? as usize;
    if !(6..=36).contains(&passes)||passes%2!=0{return Err(bad("invalid point multi-pass count"))}
    let n=(passes-4)/2;
    let sizes=(0..topology.len()).map(|_|short(&mut r)).collect::<Result<Vec<_>>>()?;
    let mut descriptor:Option<Descriptor>=None;let mut use_shared=false;let mut attrs=vec![];let mut total_points=0usize;
    for _ in &topology{
        if !use_shared{let head=take(&mut r,1)?[0];if head>1{return Err(bad("unsupported point descriptor header"))}let d=desc(&mut r,n)?;
            if descriptor.as_ref().is_some_and(|x|x!=&d){return Err(bad("heterogeneous point descriptors unsupported"))}
            descriptor=Some(d);use_shared=head==1;
        }
        let d=descriptor.as_ref().unwrap();
        let row=d.specs.iter().map(|s|attr_meta(&mut r,s,b)).collect::<Result<Vec<_>>>()?;
        let count=row[0].count;if row.iter().any(|a|a.count!=count){return Err(bad("per-leaf attribute counts differ"))}
        total_points=total_points.checked_add(count).ok_or_else(||bad("point count overflow"))?;
        if total_points>b.max_points{return Err(bad("point count budget"))}attrs.push(row);
    }
    let descriptor=descriptor.unwrap();
    let decoded_width:usize=descriptor.specs.iter().map(|s|s.codec.decoded_width()).sum();
    if total_points.checked_mul(decoded_width).is_none_or(|x|x>b.max_attribute_bytes){return Err(bad("expanded point attribute budget"))}
    let pages=(0..n).map(|i|page_headers(&mut r,&attrs,i,b)).collect::<Result<Vec<_>>>()?;
    let mut blocks=Vec::with_capacity(topology.len());let mut point_base=0usize;
    for (i,((p,mask),size)) in topology.into_iter().zip(sizes).enumerate(){
        if take(&mut r,64)?!=mask{return Err(bad("point leaf mask mismatch"))}
        let size2=short(&mut r)?;
        if size!=size2||size==0{return Err(bad("point leaf compressed size mismatch"))}
        let raw=if size==u16::MAX{take(&mut r,2048)?.to_vec()}else{decompress(take(&mut r,size as usize)?,2048)?};
        let offsets:[u32;512]=std::array::from_fn(|j|u32::from_le_bytes(raw[j*4..j*4+4].try_into().unwrap()));
        let mut previous=0u32;
        for (j,&end) in offsets.iter().enumerate(){if end<previous||(end>previous)!=bit(&mask,j){return Err(bad("nonmonotonic offset or inactive points"))}previous=end;}
        if previous as usize!=attrs[i][0].count{return Err(bad("offset count differs from columns"))}
        blocks.push(PointLeafBlock{origin:p,active_mask:mask,offsets,point_base,attribute_flags:attrs[i].iter().map(|a|a.flags).collect()});
        point_base=point_base.checked_add(previous as usize).ok_or_else(||bad("point offset overflow"))?;
    }
    if point_base!=total_points{return Err(bad("point total mismatch"))}
    for block in &blocks{for corner in 0..8{let p:[f64;3]=std::array::from_fn(|j|block.origin[j] as f64 + if corner&(1<<j)==0 {-0.5}else{7.5});if (0..3).any(|j|!(index_to_world[3][j]+(0..3).map(|k|p[k]*index_to_world[k][j]).sum::<f64>()).is_finite()){return Err(bad("point affine overflow"))}}}
    let mut columns=Vec::with_capacity(n);
    for (i,s) in descriptor.specs.into_iter().enumerate(){
        let mut column=if s.codec.vector(){PointAttributeValues::Vec3f(Vec::with_capacity(total_points))}else{PointAttributeValues::I32(Vec::with_capacity(total_points))};
        let mut page=Vec::new();let mut pagepos=0usize;let mut ps=pages[i].iter();
        for row in &attrs{
            let a=row[i];let expected=s.codec.width().checked_mul(if a.uniform{1}else{a.count}).ok_or_else(||bad("point column byte overflow"))?;
            if a.paged{
                if pagepos==page.len(){
                    let h=need(ps.next(),"missing attribute page")?;
                    let bytes=take(&mut r,h.wire.unsigned_abs() as usize)?;
                    page=if h.wire>0{decompress(bytes,h.raw)?}else{bytes.to_vec()};pagepos=0;
                }
                let end=pagepos.checked_add(a.bytes).ok_or_else(||bad("attribute page offset"))?;
                s.codec.append(&mut column,need(page.get(pagepos..end),"attribute page range")?,a.count,a.uniform)?;
                pagepos=end;
            }else if a.uniform{
                s.codec.append(&mut column,take(&mut r,a.bytes)?,a.count,true)?;
            }else{
                let compressed=take(&mut r,1)?[0];let raw=take(&mut r,a.bytes)?;
                match compressed{0=>s.codec.append(&mut column,raw,a.count,false)?,1=>s.codec.append(&mut column,&decompress(raw,expected)?,a.count,false)?,_=>return Err(bad("attribute compression marker"))}
            }
        }
        if ps.next().is_some()||pagepos!=page.len()||column.len()!=total_points{return Err(bad("column count/page mismatch"))}
        if s.name=="P"{let PointAttributeValues::Vec3f(v)=&column else {return Err(bad("point position type"))};
            if v.iter().flatten().any(|x|x.abs()>0.5){return Err(bad("point position outside voxel"))}
        }
        columns.push(PointAttribute{name:s.name,value_type:s.ty,codec:s.codec_name,values:column});
    }
    if !r.0.is_empty(){return Err(bad("trailing point data bytes"))}
    Ok(PointDataGrid{index_to_world,metadata,descriptor_metadata:descriptor.metadata,compression,half_tag:g.grid_type.ends_with("_HalfFloat"),leaves:blocks,columns,position_column:descriptor.position,count:total_points})
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn supported_column_codecs_and_exact_storage_validation(){
        let mut f=PointAttributeValues::Vec3f(vec![]);
        Codec::Vec3Fixed8.append(&mut f,&[0,128,255],2,true).unwrap();
        let PointAttributeValues::Vec3f(q)=&f else{unreachable!()};
        assert_eq!(q,&[[-0.5,128.0_f32/255.0-0.5,0.5];2]);
        Codec::Vec3Half.append(&mut f,&[0x00,0x3c,0x00,0xc0,0x01,0x00],1,false).unwrap();
        let PointAttributeValues::Vec3f(q)=&f else{unreachable!()};
        assert_eq!(q[2],[1.,-2.,2f32.powi(-24)]);
        assert!(Codec::Vec3Half.append(&mut f,&[0,0x7c,0,0,0,0],1,false).is_err());
        assert!(Codec::Vec3Null.append(&mut f,&[0;11],1,false).is_err());
        let mut i=PointAttributeValues::I32(vec![]);
        Codec::IntNull.append(&mut i,&[i32::MIN.to_le_bytes(),i32::MAX.to_le_bytes()].concat(),2,false).unwrap();
        Codec::IntHalf.append(&mut i,&[0xff,0xff],3,true).unwrap();
        let PointAttributeValues::I32(q)=&i else{unreachable!()};
        assert_eq!(q,&[i32::MIN,i32::MAX,-1,-1,-1]);
        assert!(Codec::parse("string","null").is_err());
        assert!(Codec::parse("vec3s","unknown").is_err());
    }
    #[test]
    fn page_sizes_are_checked_per_leaf_and_truncation(){
        let p=AttrMeta{bytes:12,flags:8,paged:true,uniform:false,count:1};
        let m=vec![vec![p];3];let raw=(-24_i32).to_le_bytes();let raw2=(-12_i32).to_le_bytes();
        let bytes=[raw,raw2].concat();let mut r=Reader(&bytes,false,4);
        let x=page_headers(&mut r,&m,0,PointDataBudget::default()).unwrap();assert_eq!(x.len(),2);assert_eq!(x[0].raw,24);assert!(r.0.is_empty());
        for v in [-20i32,0,-13,i32::MIN]{let k=v.to_le_bytes();let mut r=Reader(&k,false,4);assert!(page_headers(&mut r,&m,0,PointDataBudget::default()).is_err());}
        let mut r=Reader(&bytes[..1],false,4);assert!(page_headers(&mut r,&m,0,PointDataBudget::default()).is_err());
        let mut r=Reader(&bytes,false,4);assert!(page_headers(&mut r,&m,0,PointDataBudget{max_attribute_bytes:23,..Default::default()}).is_err());
    }
}

impl PointDataGrid{
    /// R7 bounded RAW full-width null-codec writer. Does not silently change a
    /// quantized source's descriptor: half/fixed-point encoding unsupported here.
    pub(super) fn write_raw_grid(&self,out:&mut Vec<u8>,name:&str)->Result<()>{
        if self.half_tag||self.columns.iter().any(|a|a.codec!="null"){return Err(bad("RAW PointData writer currently requires full-width null-codec input"))}
        if name.is_empty()||name.len()>1024||name.contains('\0'){return Err(bad("point writer grid name"))}
        let mut roots:BTreeMap<P,BTreeSet<usize>>=BTreeMap::new();let mut mids:BTreeMap<P,BTreeSet<usize>>=BTreeMap::new();let mut leaf_map=BTreeMap::new();
        let base=|p:P,s:i32|p.map(|x|x.div_euclid(s)*s);
        let index=|p:P,bits:u32,shift:u32|(0..3).map(|j|(((p[j]>>shift)&((1<<bits)-1))as usize)<<(bits*(2-j) as u32)).sum::<usize>();
        let coords=|p:P,i:usize,bits:u32,side:i32|->P{std::array::from_fn(|j|p[j]+side*(((i>>(bits*(2-j)as u32))&((1<<bits)-1)) as i32))};
        for (i,l) in self.leaves.iter().enumerate(){
            let p=l.origin;if p.iter().any(|x|x%8!=0)||leaf_map.insert(p,i).is_some(){return Err(bad("duplicate/misaligned point leaf"))}
            roots.entry(base(p,4096)).or_default().insert(index(p,5,7));mids.entry(base(p,128)).or_default().insert(index(p,4,3));
        }
        let bytes_width:usize=self.columns.iter().map(|a|match &a.values{PointAttributeValues::Vec3f(_)=>12,PointAttributeValues::I32(_)=>4}).sum();
        let raw_attrs=self.count.checked_mul(bytes_width).ok_or_else(||bad("point writer attribute size overflow"))?;
        let estimate=out.len().checked_add(16*1024*1024)
            .and_then(|n|n.checked_add(roots.len()*(32768*4+8192+13)))
            .and_then(|n|n.checked_add(mids.len()*(4096*4+1024+1)))
            .and_then(|n|n.checked_add(self.leaves.len()*(64+64+2048+4+self.columns.len()*15)))
            .and_then(|n|n.checked_add(raw_attrs)).ok_or_else(||bad("point writer archive overflow"))?;
        if self.leaves.is_empty()||roots.len()>1024||roots.len()+mids.len()>2048||estimate>256*1024*1024{return Err(bad("point writer archive budget"))}
        fn field(o:&mut Vec<u8>,b:&[u8]){
            o.extend((b.len() as u32).to_le_bytes());o.extend(b);
        }
        fn metadata(o:&mut Vec<u8>,m:&Meta){
            o.extend((m.len() as u32).to_le_bytes());
            for (k,(t,v)) in m{field(o,k.as_bytes());field(o,t.as_bytes());field(o,v);}
        }
        fn internal(o:&mut Vec<u8>,n:usize,c:&BTreeSet<usize>){
            let mut mask=vec![0;n/8];for &i in c{mask[i/8]|=1<<(i%8);}
            o.extend(mask);o.resize(o.len()+n/8,0);o.push(6);o.resize(o.len()+n*4,0);
        }
        field(out,name.as_bytes());field(out,b"Tree_ptdataidx32_5_4_3");field(out,b"");let patch=out.len();out.extend([0;24]);let start=out.len();
        out.extend(0u32.to_le_bytes());let mut gm=Meta::new();
        for (k,(t,v)) in &self.metadata{if super::sparse_io::keep_grid_metadata(k,t,v)?{gm.insert(k.clone(),(t.clone(),v.clone()));}}
        gm.insert("name".into(),("string".into(),name.as_bytes().to_vec()));
        gm.insert("is_saved_as_half_float".into(),("bool".into(),vec![0]));if gm.len()>128{return Err(bad("point writer grid metadata count"))}metadata(out,&gm);
        field(out,b"AffineMap");for v in self.index_to_world.iter().flatten(){out.extend(v.to_le_bytes())}
        out.extend(1u32.to_le_bytes());out.extend(0u32.to_le_bytes());out.extend(0u32.to_le_bytes());out.extend((roots.len() as u32).to_le_bytes());
        let mut order=Vec::with_capacity(self.leaves.len());
        for (p,child) in roots{
            for x in p{out.extend(x.to_le_bytes())}
            internal(out,32768,&child);
            for i in child{
                let mid=coords(p,i,5,128);let slots=&mids[&mid];internal(out,4096,slots);
                for &j in slots{let leaf=coords(mid,j,4,8);let l=&self.leaves[leaf_map[&leaf]];out.extend(l.active_mask);order.push(l);}
            }
        }
        let block=out.len();let n=self.columns.len();out.extend(((4+2*n) as u16).to_le_bytes());
        for _ in &order{out.extend(u16::MAX.to_le_bytes())}
        out.push(1);out.extend((n as u64).to_le_bytes());
        for c in &self.columns{field(out,c.value_type.as_bytes());field(out,c.codec.as_bytes());}
        let names:BTreeMap<_,_>=self.columns.iter().enumerate().map(|(i,c)|(&c.name,i)).collect();
        for (name,i) in names{field(out,name.as_bytes());out.extend((i as u64).to_le_bytes());}
        out.extend(0u64.to_le_bytes());metadata(out,&self.descriptor_metadata);
        for l in &order{
            let count=l.offsets[511] as usize;
            for (i,c) in self.columns.iter().enumerate(){
                let w=match &c.values{PointAttributeValues::Vec3f(_)=>12,PointAttributeValues::I32(_)=>4};
                let bytes=(count*w+6) as u64;out.extend(bytes.to_le_bytes());out.push(l.attribute_flags[i]);out.push(0);out.extend((count as u32).to_le_bytes());
            }
        }
        for l in &order{out.extend(l.active_mask);out.extend(u16::MAX.to_le_bytes());for x in l.offsets{out.extend(x.to_le_bytes());}}
        for c in &self.columns{for l in &order{
            out.push(0);let start=l.point_base;let end=start+l.offsets[511] as usize;
            match &c.values{
                PointAttributeValues::Vec3f(v)=>for p in &v[start..end]{for x in p{out.extend(x.to_le_bytes());}},
                PointAttributeValues::I32(v)=>for x in &v[start..end]{out.extend(x.to_le_bytes());}
            }
        }}
        let end=out.len();if end>256*1024*1024{return Err(bad("point writer archive budget"))}
        for (i,p) in [start,block,end].into_iter().enumerate(){out[patch+i*8..patch+i*8+8].copy_from_slice(&(p as u64).to_le_bytes());}
        Ok(())
    }
}

#[cfg(test)]
mod writer_tests{
 use super::*;
 use super::super::{write_sparse_archive_with_points,SparseEncoding};
 fn grid(half:bool)->PointDataGrid{
  let p=PointAttribute{name:"P".into(),value_type:"vec3s".into(),codec:"null".into(),values:PointAttributeValues::Vec3f(vec![[0.25,-0.125,0.],[0.125,0.,-0.25]])};
  let flag=PointAttribute{name:"U".into(),value_type:"int32".into(),codec:"null".into(),values:PointAttributeValues::I32(vec![i32::MIN,i32::MAX])};
  let mut mask=[0u8;64];mask[0]=1;
  let l=PointLeafBlock{origin:[-8,0,0],active_mask:mask,offsets:[2;512],point_base:0,attribute_flags:vec![8,8]};
  let mut metadata=Meta::new();metadata.insert("file_base_resolution".into(),("vec3i".into(),[16i32.to_le_bytes();3].concat()));
  metadata.insert("file_voxel_size".into(),("float".into(),0.25_f32.to_le_bytes().to_vec()));
  metadata.insert("file_mem_bytes".into(),("int64".into(),1_000_i64.to_le_bytes().to_vec()));
  PointDataGrid{index_to_world:[[0.25,0.,0.,0.],[0.,0.25,0.,0.],[0.,0.,0.25,0.],[1.,2.,3.,1.]],metadata,descriptor_metadata:Default::default(),compression:0,half_tag:half,leaves:vec![l],columns:vec![p,flag],position_column:0,count:2}
 }
 #[test]
 fn raw_writer_signed_point_leaf_and_metadata_contract(){
  let g=grid(false);let b=write_sparse_archive_with_points(&[],&[("points",&g)],SparseEncoding::Raw).unwrap();
  let r=read_point_data_grid(&b,"points",Default::default()).unwrap();assert_eq!(r.point_count(),2);assert_eq!(r.leaves()[0].origin,[-8,0,0]);assert_eq!(r.leaves()[0].offsets,[2;512]);
  let q=r.iter_points().collect::<Vec<_>>();assert_eq!(q[0].index_position,[-7.75,-0.125,0.]);assert_eq!(q[0].world_position,[-0.9375,1.96875,3.]);
  let PointAttributeValues::I32(u)=&r.attribute("U").unwrap().values else{panic!("typed flags")};assert_eq!(u,&[i32::MIN,i32::MAX]);
  assert_eq!(r.metadata().get("file_base_resolution"),g.metadata().get("file_base_resolution"));assert!(!r.metadata().contains_key("file_mem_bytes"));
  assert!(write_sparse_archive_with_points(&[],&[("points",&grid(true))],SparseEncoding::Raw).is_err());
  let mut bad=grid(false);bad.metadata.insert("file_voxel_size".into(),("float".into(),0f32.to_le_bytes().to_vec()));
  assert!(write_sparse_archive_with_points(&[],&[("points",&bad)],SparseEncoding::Raw).is_err());
 }
}
