//! Object and property index. Samples borrow the archive; equal sample references are not expanded.
use super::{read_group,read_data};
#[path = "ogawa_xform.rs"]
mod xform;
pub use xform::{OgawaXformFrame, OgawaTimeSelect, XformMatrix};
const ACYCLIC_TIME:f64=f64::MAX/32.;
use aether_core::AetherError;
use std::collections::BTreeMap;
fn err()->AetherError{AetherError::ParseError("Invalid/unsupported Ogawa names, property header or sample table".into())}
type Res<T>=Result<T,AetherError>;
fn take<'a>(s:&mut &'a [u8],n:usize)->Res<&'a[u8]>{let (a,b)=s.split_at_checked(n).ok_or_else(err)?;*s=b;Ok(a)}
fn u(s:&mut &[u8],n:usize)->Res<usize>{let mut a=[0u8;4];a[..n].copy_from_slice(take(s,n)?);Ok(u32::from_le_bytes(a) as usize)}
fn string(s:&mut &[u8],n:usize)->Res<String>{let k=u(s,n)?;if k>65536{return Err(err())}Ok(std::str::from_utf8(take(s,k)?).map_err(|_|err())?.into())}
fn number(s:&mut &[u8])->Res<f64>{let t=f64::from_le_bytes(take(s,8)?.try_into().map_err(|_|err())?);t.is_finite().then_some(t).ok_or_else(err)}
fn meta(s:&mut &[u8],i:usize,table:&[String])->Res<String>{if i==255{string(s,4)}else{table.get(i).cloned().ok_or_else(err)}}
#[derive(Debug)]
pub struct OgawaClock{pub max_samples:usize,pub period:f64,pub times:Vec<f64>}
impl OgawaClock{
    /// Uniform, cyclic or acyclic time, as absolute seconds from the file's origin.
    pub fn seconds(&self,i:usize)->Option<f64>{if i>=self.max_samples{return None}let n=self.times.len();if self.period==ACYCLIC_TIME {self.times.get(i).copied()}else if n==0{None}else{let v=self.times[i%n]+((i/n)as f64)*self.period;v.is_finite().then_some(v)}}
}
#[derive(Debug)]
pub struct OgawaProperty<'a>{pub metadata:String,pub pod:u8,pub extent:u8,pub is_array:bool,pub clock:usize,pub count:usize,pub(super) group:u64,first:usize,last:usize,samples:Vec<&'a[u8]>}
impl<'a> OgawaProperty<'a>{
    pub(super) fn schedule(&self)->(usize,usize,usize){(self.count,self.first,self.last)}
    /// Payload in original Alembic POD encoding, without the 16-byte digest.
    pub fn payload(&self,i:usize)->Option<&'a[u8]> {if i>=self.count{return None}let k=if self.samples.len()<=1 || i<self.first{0}else{i.min(self.last)-self.first+1};self.samples.get(k).copied()}
}
pub struct OgawaObject<'a>{pub path:String,pub metadata:String,pub is_instance:bool,pub instance_source:Option<String>,pub properties:BTreeMap<String,OgawaProperty<'a>>,pub compound_metadata:BTreeMap<String,String>}
pub struct OgawaIndex<'a>{pub clocks:Vec<OgawaClock>,pub objects:Vec<OgawaObject<'a>>}

pub fn inspect_ogawa(data:&[u8])->Res<OgawaIndex<'_>>{
    let root=read_group(data,crate::alembic::checked_archive_root(data)?)?;
    if root.len()!=6{return Err(err())}
    let mut tbytes=read_data(data,root[5])?;let mut table=vec![String::new()];
    while !tbytes.is_empty(){if table.len()>=255{return Err(err())}table.push(string(&mut tbytes,1)?);}
    let mut time=read_data(data,root[4])?;let mut clocks=vec![];
    while !time.is_empty(){
        let max_samples=u(&mut time,4)?;let period=number(&mut time)?;let count=u(&mut time,4)?;
        if count==0||count>65536||clocks.len()>=65536||count>time.len()/8{return Err(err())}
        let mut times=Vec::with_capacity(count);for _ in 0..count{times.push(number(&mut time)?);}
        if period<=0.||period>ACYCLIC_TIME||times.windows(2).any(|p|p[0]>=p[1])||(period==ACYCLIC_TIME&&max_samples>count)||(period<ACYCLIC_TIME&&times[count-1]-times[0]>=period){return Err(err())}clocks.push(OgawaClock{max_samples,period,times});
    }
    fn props<'a>(d:&'a[u8],e:u64,table:&[String],path:&str,out:&mut OgawaObject<'a>,nt:usize)->Res<()>{
        if e==0{return Ok(())}let group=read_group(d,e)?;let (&end,entries)=group.split_last().ok_or_else(err)?;let mut h=read_data(d,end)?;
        for &g in entries{
            let info=u(&mut h,4)?;let kind=info&3;let width=1usize<<((info>>2)&3);if width>4{return Err(err())}
            let count=if kind!=0{u(&mut h,width)?}else{0};if count>1_000_000{return Err(err())}
            let (first,last)=if kind!=0 && info&0x200!=0{(u(&mut h,width)?,u(&mut h,width)?)}else{(1,count.saturating_sub(1))};
            let clock=if kind!=0&&info&0x100!=0{u(&mut h,width)?}else{0};
            let name=string(&mut h,width)?;let metadata=meta(&mut h,info>>20,table)?;
            if name.is_empty()||name.contains('/')||clock>=nt{return Err(err())}let key=format!("{path}/{name}");
            if key.len()>8192||out.properties.len()+out.compound_metadata.len()>65536{return Err(err())}
            if kind==0{if out.compound_metadata.insert(key.clone(),metadata).is_some(){return Err(err())}props(d,g,table,&key,out,nt)?;continue}
            let raw=read_group(d,g)?;let is_array=kind>=2;
            if is_array&&raw.len()%2!=0{return Err(err())}
            let mut samples=Vec::new();for &v in raw.iter().step_by(if is_array{2}else{1}){let bytes=read_data(d,v)?;samples.push(if bytes.is_empty(){bytes}else{bytes.get(16..).ok_or_else(err)?});}
            if (samples.len()>1 && (first==0||last<first||last>=count||last-first+2!=samples.len())) || (count==0)!=samples.is_empty(){return Err(err())}
            let property=OgawaProperty{group:g,metadata,pod:((info>>4)&15)as u8,extent:((info>>12)&255)as u8,clock,count,is_array,first,last,samples};
            if out.properties.insert(key,property).is_some(){return Err(err())}
        } if !h.is_empty(){return Err(err())} Ok(())
    }
    fn objects<'a>(d:&'a[u8],entry:u64,table:&[String],path:String,metadata:String,out:&mut Vec<OgawaObject<'a>>,nt:usize)->Res<()>{
        let group=read_group(d,entry)?;if group.len()<2||out.len()>=65536||path.len()>8192{return Err(err())}
        let is_instance=metadata.split(';').any(|kv|kv=="isInstance=1");
        let mut obj=OgawaObject{path:path.clone(),metadata,is_instance,instance_source:None,properties:BTreeMap::new(),compound_metadata:BTreeMap::new()};props(d,group[0],table,"",&mut obj,nt)?;
        if let Some(prop)=obj.properties.get("/.instanceSource"){
            if let Some(raw)=prop.payload(0){
                let slice=if raw.len()>=4 && u32::from_le_bytes([raw[0],raw[1],raw[2],raw[3]]) as usize == raw.len()-4 { &raw[4..] } else { raw };
                let s=std::str::from_utf8(slice).map_err(|_|err())?.trim_end_matches('\0');
                if !s.is_empty(){obj.instance_source=Some(s.to_owned());obj.is_instance=true;}
            }
        }
        out.push(obj);let mut h=read_data(d,*group.last().ok_or_else(err)?)?;
        for &child in &group[1..group.len()-1]{
            let name=string(&mut h,4)?;if name.is_empty()||name.contains('/'){return Err(err())}
            let ix=u(&mut h,1)?;let m=meta(&mut h,ix,table)?;
            objects(d,child,table,format!("{path}/{name}"),m,out,nt)?;
        } if h.len()!=32{return Err(err())}Ok(())
    }
    let mut nodes=vec![];objects(data,root[2],&table,String::new(),String::new(),&mut nodes,clocks.len())?;
    Ok(OgawaIndex{objects:nodes,clocks})
}

/// Canonical numeric POD values (components interleaved). Never coerces 64-bit IDs to floats.
#[derive(Debug,PartialEq)]
pub enum OgawaValues{Bool(Vec<bool>),U8(Vec<u8>),I8(Vec<i8>),U16(Vec<u16>),I16(Vec<i16>),U32(Vec<u32>),I32(Vec<i32>),U64(Vec<u64>),I64(Vec<i64>),F32(Vec<f32>),F64(Vec<f64>)}
pub struct OgawaParam{
    pub metadata:String,pub extent:u8,pub indices:Option<Vec<u32>>,pub values:OgawaValues,
}
impl<'a> OgawaObject<'a>{
    /// Decodes a direct or indexed GeomParam. Original POD precision, element extent,
    /// geometry scope and corner order stay explicit; no welding at UV/color seams.
    pub fn geom_param(&self,path:&str,sample:usize)->Res<Option<OgawaParam>>{
        let owned=format!("{path}/.vals");
        let (p,idx,metadata)=if let Some(v)=self.properties.get(path){(v,None,v.metadata.clone())}
        else if let Some(v)=self.properties.get(&owned){(v,self.properties.get(&format!("{path}/.indices")),self.compound_metadata.get(path).cloned().unwrap_or_else(||v.metadata.clone()))}
        else{return Ok(None)};
        let bytes=p.payload(sample.min(p.count.saturating_sub(1))).ok_or_else(err)?;
        let size=match p.pod{0..=2=>1,3|4|9=>2,5|6|10=>4,7|8|11=>8,_=>return Err(err())};
        if p.extent==0||bytes.len()%(size*p.extent as usize)!=0||bytes.len()/size>16_777_216{return Err(err())}
        macro_rules! cv{($t:ty)=>{bytes.chunks_exact(size).map(|s|<$t>::from_le_bytes(s.try_into().expect("chunk matches validated POD width"))).collect()}}
        let vals=match p.pod{
          0=>OgawaValues::Bool(bytes.iter().map(|b|match b{0=>Ok(false),1=>Ok(true),_=>Err(err())}).collect::<Res<_>>()?),
          1=>OgawaValues::U8(bytes.to_vec()),2=>OgawaValues::I8(cv!(i8)),3=>OgawaValues::U16(cv!(u16)),4=>OgawaValues::I16(cv!(i16)),
          5=>OgawaValues::U32(cv!(u32)),6=>OgawaValues::I32(cv!(i32)),7=>OgawaValues::U64(cv!(u64)),8=>OgawaValues::I64(cv!(i64)),
          9=>OgawaValues::F32(bytes.chunks_exact(2).map(|b|crate::exr::f16_bits_to_f32(u16::from_le_bytes([b[0],b[1]]))).collect()),
          10=>OgawaValues::F32(cv!(f32)),11=>OgawaValues::F64(cv!(f64)),_=>return Err(err())};
        let indices=if let Some(ix)=idx{
            if ix.pod!=5 || ix.extent!=1{return Err(err())}let raw=ix.payload(sample.min(ix.count.saturating_sub(1))).ok_or_else(err)?;
            if raw.len()%4!=0 || raw.len()/4>16_777_216{return Err(err())}let ids:Vec<u32>=raw.chunks_exact(4).map(|b|u32::from_le_bytes(b.try_into().unwrap())).collect();
            let elems=bytes.len()/(size*p.extent as usize);if ids.iter().any(|&i|(i as usize)>=elems){return Err(err())}Some(ids)
        }else{None};
        Ok(Some(OgawaParam{metadata,extent:p.extent,indices,values:vals}))
    }
}

/// Expanded point-domain numeric attributes, in Blender's local Z-up basis.
/// Radius is half the Alembic width; linear RGB receives alpha 1.
pub struct OgawaPointFrame{
    pub ids:Vec<u64>,pub positions:Vec<[f64;3]>,pub radius:Vec<f32>,
    pub attributes:BTreeMap<String,OgawaValues>,pub extents:BTreeMap<String,u8>,
}
impl<'a> OgawaObject<'a>{
    pub fn pointcloud_sample(&self,sample:usize)->Res<Option<OgawaPointFrame>>{
        if !self.metadata.contains("schema=AbcGeom_Points_v1"){return Ok(None)}
        let pos=self.geom_param("/.geom/P",sample)?.ok_or_else(err)?;
        let ids=self.geom_param("/.geom/.pointIds",sample)?.ok_or_else(err)?;
        let OgawaValues::U64(ids)=ids.values else{return Err(err())};
        let OgawaValues::F32(v)=pos.values else{return Err(err())};
        if pos.extent!=3||v.len()/3!=ids.len(){return Err(err())}
        let mut frame=OgawaPointFrame{ids,positions:v.chunks_exact(3).map(|p|[p[0]as f64,-(p[2]as f64),p[1]as f64]).collect(),
            radius:vec![],attributes:BTreeMap::new(),extents:BTreeMap::new()};
        if let Some(widths)=self.geom_param("/.geom/.widths",sample)?{
            let OgawaValues::F32(ws)=widths.values else{return Err(err())};
            frame.radius=match ws.len(){0=>vec![],1=>vec![ws[0]/2.;frame.ids.len()],n if n==frame.ids.len()=>ws.into_iter().map(|w|w/2.).collect(),_=>return Err(err())};
        }
        let prefix="/.geom/.arbGeomParams/";
        let mut paths=std::collections::BTreeSet::new();
        for path in self.properties.keys().chain(self.compound_metadata.keys()){
            if let Some(name)=path.strip_prefix(prefix){if !name.is_empty()&&!name.contains('/'){paths.insert((name.to_owned(),path.clone()));}}
        }
        if self.properties.contains_key("/.geom/.velocities"){paths.insert(("velocity".into(),"/.geom/.velocities".into()));}
        for (name,path) in paths{
            let Some(p)=self.geom_param(&path,sample)? else{continue};
            let mut extent=p.extent as usize;let order=p.indices;let size=frame.ids.len();
            if size.checked_mul(extent).is_none_or(|n|n>16_777_216){return Err(err())}
            // Constant, uniform and face-varying data is available unchanged through geom_param.
            if p.metadata.split(';').any(|kv|kv.starts_with("geoScope=")&&!matches!(kv,"geoScope=vtx"|"geoScope=var")){continue}
            macro_rules! reorder{($v:expr)=>{{let v=$v;
                if let Some(ref ix)=order{if ix.len()!=size{return Err(err())}let mut out=Vec::with_capacity(ix.len()*extent);
                    for &i in ix {let a=i as usize*extent;out.extend_from_slice(&v[a..a+extent]);}out}
                else{if v.len()!=size*extent{return Err(err())}v}}}}
            let values=match p.values{
                OgawaValues::F32(v)=>{let mut v=reorder!(v);
                    if extent==3&&(name=="velocity"||p.metadata.split(';').any(|kv|matches!(kv,"interpretation=normal"|"interpretation=vector"|"interpretation=point"))){for xyz in v.chunks_exact_mut(3){let y=xyz[1];xyz[1]=-xyz[2];xyz[2]=y;}}
                    if extent==3&&p.metadata.split(';').any(|kv|kv=="interpretation=rgb"){v=v.chunks_exact(3).flat_map(|x|[x[0],x[1],x[2],1.]).collect();extent=4;}
                    OgawaValues::F32(v)},
                OgawaValues::Bool(v)=>OgawaValues::Bool(reorder!(v)),OgawaValues::I32(v)=>OgawaValues::I32(reorder!(v)),
                OgawaValues::I64(v)=>OgawaValues::I64(reorder!(v)),OgawaValues::U64(v)=>OgawaValues::U64(reorder!(v)),OgawaValues::U32(v)=>OgawaValues::U32(reorder!(v)),
                OgawaValues::U8(v)=>OgawaValues::U8(reorder!(v)),OgawaValues::I8(v)=>OgawaValues::I8(reorder!(v)),OgawaValues::U16(v)=>OgawaValues::U16(reorder!(v)),OgawaValues::I16(v)=>OgawaValues::I16(reorder!(v)),
                OgawaValues::F64(v)=>OgawaValues::F64(reorder!(v)),
            };
            frame.extents.insert(name.clone(),extent as u8);frame.attributes.insert(name,values);
        }
        Ok(Some(frame))
    }
}

impl<'a> OgawaObject<'a>{
    /// Read native SubD tags without modifying the control cage topology or
    /// pretending a crease's OpenSubdiv sharpness is the normalized Blender weight.
    pub fn subd_tag_sample(&self,index:usize)->Res<Option<crate::ogawa_scene::OgawaSubdTags>>{
        if !self.metadata.contains("schema=AbcGeom_SubD_v1"){return Ok(None)}
        let ints=|name:&str|->Res<Vec<i32>>{match self.geom_param(name,index)?{
            None=>Ok(vec![]),Some(OgawaParam{values:OgawaValues::I32(v),extent:1,indices:None,..})=>Ok(v),_=>Err(err())
        }};
        let floats=|name:&str|->Res<Vec<f32>>{match self.geom_param(name,index)?{
            None=>Ok(vec![]),Some(OgawaParam{values:OgawaValues::F32(v),extent:1,indices:None,..}) if v.iter().all(|x|x.is_finite()&&*x>=0.)=>Ok(v),_=>Err(err())
        }};
        Ok(Some(crate::ogawa_scene::OgawaSubdTags{
            crease_indices:ints("/.geom/.creaseIndices")?,crease_lengths:ints("/.geom/.creaseLengths")?,crease_sharpnesses:floats("/.geom/.creaseSharpnesses")?,
            corner_indices:ints("/.geom/.cornerIndices")?,corner_sharpnesses:floats("/.geom/.cornerSharpnesses")?,holes:ints("/.geom/.holes")?
        }))
    }
}

#[derive(Clone,Debug,PartialEq)]
pub struct OgawaFaceSetSample{pub faces:Vec<i32>,pub exclusive:bool,pub bounds:Option<[f64;6]>}
impl<'a> OgawaObject<'a>{
    pub fn face_set_sample(&self,index:usize)->Res<Option<OgawaFaceSetSample>>{
        if !self.metadata.contains("schema=AbcGeom_FaceSet_v1"){return Ok(None)}
        let p=self.geom_param("/.faceset/.faces",index)?.ok_or_else(err)?;
        let OgawaValues::I32(faces)=p.values else{return Err(err())};
        if p.extent!=1||p.indices.is_some()||faces.iter().any(|&x|x<0)||faces.windows(2).any(|x|x[0]>=x[1]){return Err(err())}
        let exclusive=match self.geom_param("/.faceset/.facesExclusive",index)?{
            None=>false,Some(OgawaParam{values:OgawaValues::U32(v),extent:1,..}) if v==[0]=>false,
            Some(OgawaParam{values:OgawaValues::U32(v),extent:1,..}) if v==[1]=>true,_=>return Err(err())
        };
        let bounds=match self.geom_param("/.faceset/.selfBnds",index)?{
            None=>None,Some(OgawaParam{values:OgawaValues::F64(v),extent:6,..})=>Some(v.try_into().map_err(|_|err())?),_=>return Err(err())
        };
        Ok(Some(OgawaFaceSetSample{faces,exclusive,bounds}))
    }
}
impl<'a> OgawaIndex<'a>{
    /// Direct FaceSet children of a polygon mesh or SubD cage, index bounds checked.
    pub fn face_sets_sample(&self,path:&str,index:usize)->Res<BTreeMap<String,OgawaFaceSetSample>>{
        let mesh=self.objects.iter().find(|x|x.path==path).ok_or_else(err)?;
        let p=mesh.geom_param("/.geom/.faceCounts",index)?.ok_or_else(err)?;
        let OgawaValues::I32(faces)=p.values else{return Err(err())};let count=faces.len();
        let prefix=format!("{path}/");let mut out=BTreeMap::new();
        for obj in &self.objects{
            let Some(name)=obj.path.strip_prefix(&prefix)else{continue};if name.contains('/'){continue}
            if let Some(v)=obj.face_set_sample(index)?{if v.faces.iter().any(|&i|i as usize>=count)||out.insert(name.to_owned(),v).is_some(){return Err(err())}}
        }
        let mut seen=BTreeMap::<i32,bool>::new();
        for v in out.values(){for &f in &v.faces{if let Some(old)=seen.insert(f,v.exclusive){if old||v.exclusive{return Err(err())}}}}
        Ok(out)
    }
    /// Return validated `(instance_path, prototype_path)` pairs declared via Alembic
    /// `isInstance=1` / `.instanceSource` metadata. Rejects dangling or cyclic chains.
    pub fn resolved_instances(&self)->Res<Vec<(&str,&str)>>{
        let paths=self.unique_paths()?;
        self.objects.iter().filter(|o|o.is_instance).map(|o|{
            Ok((o.path.as_str(), Self::source(&paths, &o.path)?.path.as_str()))
        }).collect()
    }

    fn unique_paths(&self)->Res<BTreeMap<&str,&OgawaObject<'a>>> {
        let paths:BTreeMap<_,_>=self.objects.iter().map(|o|(o.path.as_str(),o)).collect();
        if paths.len()!=self.objects.len(){return Err(err())}
        Ok(paths)
    }

    fn source<'b>(paths:&BTreeMap<&str,&'b OgawaObject<'a>>,path:&str)->Res<&'b OgawaObject<'a>> {
        let mut obj=*paths.get(path).ok_or_else(err)?;
        let mut visited=std::collections::BTreeSet::new();
        while obj.is_instance {
            if visited.len()>=64 || !visited.insert(obj.path.as_str()) {
                return Err(AetherError::ParseError(format!("Cyclic or too deep Alembic instance chain at {}",obj.path)))
            }
            let target=obj.instance_source.as_deref().ok_or_else(err)?;
            obj=*paths.get(target).ok_or_else(||AetherError::ParseError(format!("Dangling Alembic instance source '{target}' on '{}'",obj.path)))?;
        }
        Ok(obj)
    }

    /// Borrow the shape prototype's property and resolve its own clock. Local
    /// transforms continue to use the instance's path in world_xform_at.
    pub fn shape_property_at(&self,path:&str,property:&str,seconds:f64,select:OgawaTimeSelect)
        ->Res<Option<(&OgawaProperty<'a>,usize)>> {
        if !seconds.is_finite() || !property.starts_with('/') {return Err(err())}
        let shape=Self::source(&self.unique_paths()?,path)?;
        shape.properties.get(property).map(|p|{
            Ok((p,xform::choose(p,&self.clocks,seconds,select)?))
        }).transpose()

    }
}

