//! Standalone Ogawa PolyMesh archives. One static identity transform per object.
//! Frame samples are uniformly spaced; topology, UVs, positions and normals may vary.
#[path = "codex_volumes/ogawa_timing.rs"]
mod timing;
pub use timing::{OgawaSampling, export_ogawa_hierarchy_timed, export_ogawa_stream_timed};
use crate::alembic::mesh_streams;
use aether_core::AetherError;
use aether_geometry::Mesh;

const DATA: u64 = 1 << 63;
struct Archive(Vec<u8>);

fn digest(bytes: &[u8]) -> [u8; 16] {
    murmur3::murmur3_x64_128_of_slice(bytes, 0).to_le_bytes()
}

impl Archive {
    fn data(&mut self, bytes: &[u8]) -> u64 {
        if bytes.is_empty() {
            return DATA;
        }
        let offset = self.0.len() as u64;
        self.0.extend((bytes.len() as u64).to_le_bytes());
        self.0.extend(bytes);
        offset | DATA
    }
    fn group(&mut self, children: &[u64]) -> u64 {
        if children.is_empty() {
            return 0;
        }
        let offset = self.0.len() as u64;
        self.0.extend((children.len() as u64).to_le_bytes());
        for v in children {
            self.0.extend(v.to_le_bytes());
        }
        offset
    }
    fn compound(&mut self, mut children: Vec<u64>, header: &[u8]) -> u64 {
        children.push(self.data(header));
        self.group(&children)
    }
    fn samples(&mut self, values: &[Vec<u8>], array: bool) -> u64 {
        let mut refs = vec![];
        // Reuse actual equal payloads (not just equal hashes); timing and dimensions stay per sample.
        let mut stored=std::collections::BTreeMap::<&[u8],u64>::new();
        for value in values {
            if let Some(&offset)=stored.get(value.as_slice()){refs.push(offset);if array{refs.push(DATA);}continue}
            let mut payload = digest(value).to_vec();
            payload.extend(value);
            let offset=self.data(&payload);stored.insert(value,offset);refs.push(offset);
            if array {
                refs.push(DATA);
            }
        }
        self.group(&refs)
    }
    fn matrix_track(&mut self,m:&[[f64;16]])->u64{
        let inherits=self.samples(&[vec![1]],false);let ops=self.samples(&[vec![0x30]],false);
        let vals=self.samples(&m.iter().map(|v|v.iter().flat_map(|x|x.to_le_bytes()).collect()).collect::<Vec<_>>(),false);
        let marker=self.samples(&[vec![1]],false);let mut h=vec![];
        property(&mut h,0x1c01,1,".inherits");property(&mut h,0x1c11,1,".ops");property(&mut h,0x101b1,m.len() as u8,".vals");property(&mut h,0x1c01,1,"isNotConstantIdentity");
        let props=self.compound(vec![inherits,ops,vals,marker],&h);self.compound(vec![props],&compound_meta(7,".xform"))
    }
    fn identity(&mut self) -> u64 {
        let inherits = self.samples(&[vec![1]], false);
        let ops = self.samples(&[vec![0x30]], false);
        let matrix = (0..16)
            .flat_map(|i| {
                if i % 5 == 0 {
                    1f64.to_le_bytes()
                } else {
                    0f64.to_le_bytes()
                }
            })
            .collect();
        let vals = self.samples(&[matrix], false);
        let mut hdr = vec![];
        property(&mut hdr, 0x1c01, 1, ".inherits");
        property(&mut hdr, 0x1c11, 1, ".ops");
        property(&mut hdr, 0x10cb1, 1, ".vals");
        let xf = self.compound(vec![inherits, ops, vals], &hdr);
        self.compound(vec![xf], &compound_meta(7, ".xform"))
    }
}

fn compound_meta(index: u8, name: &str) -> Vec<u8> {
    let mut out = ((index as u32) << 20).to_le_bytes().to_vec();
    out.push(name.len() as u8);
    out.extend(name.as_bytes());
    out
}
fn property(buf: &mut Vec<u8>, flags: u32, count: u8, name: &str) {
    buf.extend(flags.to_le_bytes());
    buf.push(count);
    if flags & 0x100 != 0 {
        buf.push(1);
    }
    buf.push(name.len() as u8);
    buf.extend(name.as_bytes());
}
fn child(header: &mut Vec<u8>, name: &str, index: u8) {
    header.extend((name.len() as u32).to_le_bytes());
    header.extend(name.as_bytes());
    header.push(index);
}
fn footer(header: &mut Vec<u8>, properties: &[u8], children: &[u8]) {
    header.extend(digest(properties));
    header.extend(digest(children));
}

pub fn export_ogawa_scene(
    objects: &[(&str, &[Mesh])],
    fps: f64,
    first_frame: i32,
) -> Result<Vec<u8>, AetherError> {
    let nodes:Vec<_>=objects.iter().map(|&(name,samples)|OgawaMeshNode{name,parent:None,meshes:samples,local_abc:&[]}).collect();
    export_ogawa_hierarchy(&nodes,fps,first_frame)
}

/// Parent indices precede children. Empty mesh tracks are transform-only nodes.
/// Matrices are local Alembic Y-up row-vector 4x4; zero samples means identity.
pub struct OgawaMeshNode<'a>{pub name:&'a str,pub parent:Option<usize>,pub meshes:&'a [Mesh],pub local_abc:&'a [[f64;16]]}
const ID:[f64;16]=[1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.];
fn matrix_mul(a:[f64;16],b:[f64;16])->[f64;16]{std::array::from_fn(|i|(0..4).map(|k|a[(i/4)*4+k]*b[k*4+i%4]).sum())}
/// Optional per-node sampled attributes that cannot be represented in the simple Mesh IR.
/// Corner lists use Blender order and can be discontinuous at a shared vertex.
/// Native Alembic SubD crease/corner/hole descriptors in original vertex/face indices.
/// Sharpnesses are Alembic/OpenSubdiv values, not normalized Blender crease weights.
#[derive(Clone,Debug,Default,PartialEq)]
pub struct OgawaSubdTags{
    pub crease_indices:Vec<i32>,pub crease_lengths:Vec<i32>,pub crease_sharpnesses:Vec<f32>,
    pub corner_indices:Vec<i32>,pub corner_sharpnesses:Vec<f32>,pub holes:Vec<i32>,
}
impl OgawaSubdTags{
    pub fn compatible_with(&self,mesh:&Mesh)->bool{
        let lengths=self.crease_lengths.iter().try_fold(0usize,|x,&v|if v>=2{x.checked_add(v as usize)}else{None});
        let Some(lengths)=lengths else{return false};
        let corners=self.corner_indices.len();let chains=self.crease_lengths.len();
        lengths==self.crease_indices.len()&&
        (self.crease_sharpnesses.len()==chains||self.crease_sharpnesses.len()==lengths-chains)&&
        corners==self.corner_sharpnesses.len()&&
        self.crease_indices.iter().chain(&self.corner_indices).all(|&x|x>=0&&(x as usize)<mesh.vertices.len())&&
        self.holes.iter().all(|&x|x>=0&&(x as usize)<mesh.faces.len())&&
        self.holes.iter().collect::<std::collections::BTreeSet<_>>().len()==self.holes.len()&&
        self.crease_sharpnesses.iter().chain(&self.corner_sharpnesses).all(|x|x.is_finite()&&*x>=0.)
    }
}

/// Alembic FaceSet membership, in original polygon order. A set can share faces
/// with other sets unless the exclusive hint is explicitly requested.
#[derive(Clone,Debug,Default,PartialEq)]
pub struct OgawaFaceSet{pub samples:Vec<Vec<i32>>,pub exclusive:bool}

#[derive(Default)]
pub struct OgawaMeshExtras {
    pub subdivision_cage:bool,
    pub corner_colors:std::collections::BTreeMap<String,Vec<Vec<[f32;4]>>>,
    pub point_vec2:std::collections::BTreeMap<String,Vec<Vec<[f32;2]>>>,
    pub velocities:Vec<Vec<[f32;3]>>,
    pub subd_tags:Vec<OgawaSubdTags>,
    pub face_sets:std::collections::BTreeMap<String,OgawaFaceSet>,
}
pub fn export_ogawa_hierarchy(objects:&[OgawaMeshNode<'_>],fps:f64,first_frame:i32)->Result<Vec<u8>,AetherError>{
    export_ogawa_hierarchy_with_extras(objects,&Default::default(),fps,first_frame)
}
pub fn export_ogawa_hierarchy_with_extras(objects:&[OgawaMeshNode<'_>],extras:&std::collections::BTreeMap<usize,OgawaMeshExtras>,fps:f64,first_frame:i32)->Result<Vec<u8>,AetherError>{
    let invalid = || {
        AetherError::InvalidInput(
            "Ogawa expects unique names, consistent UV presence and 1..255 uniform samples".into(),
        )
    };
    if extras.keys().any(|&i|objects.get(i).is_none_or(|o|o.meshes.is_empty())){return Err(invalid())}
    let frames=objects.iter().map(|o|o.meshes.len().max(o.local_abc.len())).max().ok_or_else(invalid)?.max(1);
    if !(1..=255).contains(&frames) || !fps.is_finite() || fps <= 0. || objects.len() > 65534 {
        return Err(invalid());
    }
    let mut archive = Archive(b"Ogawa\xff\0\x01".to_vec());
    archive.0.extend([0; 8]);
    let version = archive.data(&0u32.to_le_bytes());
    let api = archive.data(&10803u32.to_le_bytes());
    let mut root = vec![0];
    let mut names = vec![];
    let mut unique = std::collections::BTreeSet::new();
    let mut global = vec![[f64::MAX, f64::MAX, f64::MAX, f64::MIN, f64::MIN, f64::MIN]; frames];
    let mut scene_keys = vec![];
    let n = frames as u8;
    if objects.len()*frames>262144{return Err(invalid())}
    let mut shapes=vec![None;objects.len()]; let mut children=vec![Vec::<usize>::new();objects.len()]; let mut worlds=Vec::<Vec<[f64;16]>>::new(); let mut depth=Vec::<usize>::new();
    for (idx,node) in objects.iter().enumerate() {
        let name=node.name;let sequence=node.meshes;
        if let Some(parent)=node.parent{
            if parent>=idx || depth[parent]>=48 || (!objects[parent].meshes.is_empty() && name==format!("{}Shape",objects[parent].name)){return Err(invalid())}
            children[parent].push(idx);depth.push(depth[parent]+1);
        }else{depth.push(0)}
        if !matches!(node.local_abc.len(),0|1)&&node.local_abc.len()!=frames{return Err(invalid())}
        let mut world=Vec::new();
        for f in 0..frames {let m=node.local_abc.get(f).or_else(||node.local_abc.last()).copied().unwrap_or(ID);
            if m.iter().any(|v|!v.is_finite())||[m[3],m[7],m[11],m[15]]!=[0.,0.,0.,1.]{return Err(invalid())}
            world.push(if let Some(p)=node.parent{matrix_mul(m,worlds[p][f])}else{m});
        }
        worlds.push(world);
        if (!sequence.is_empty() && sequence.len()!=frames)
            || name.is_empty()
            || name.contains(['/', '\0'])
            || name.len()>249 || !unique.insert((node.parent,name))
        {
            return Err(invalid());
        }
        if sequence.is_empty(){continue}
        let base = &sequence[0];
        let mut positions = vec![];
        let mut normals = vec![];
        let mut bounds = vec![];
        let mut indices = vec![];
        let mut counts = vec![];
        let mut uv_values = vec![];
        let mut uv_indices = vec![];
        let mut keys = vec![];
        for (frame, m) in sequence.iter().enumerate() {
            if m.faces.iter().any(|f| {
                    f.vertices.len() < 3
                        || f.vertices.iter().any(|&v| v as usize >= m.vertices.len())
                })
                || m.uv_layers
                    .iter()
                    .map(|u| &u.name)
                    .ne(base.uv_layers.iter().map(|u| &u.name))
                || m.vertex_colors.keys().ne(base.vertex_colors.keys())
                || m.vertex_normals.len() != m.vertices.len()
                || m.vertices
                    .iter()
                    .chain(&m.vertex_normals)
                    .flatten()
                    .any(|v| !(*v as f32).is_finite())
            {
                return Err(invalid());
            }
            let [b, p, fi, fc] = mesh_streams(m);
            indices.push(fi[16..].to_vec());
            counts.push(fc[16..].to_vec());
            if let Some(layer) = m.uv_layers.first() {
                if layer.face_corner_uvs.len() != m.faces.len() {
                    return Err(invalid());
                }
                let mut vals = vec![];
                let mut ix = vec![];
                for (f, row) in m.faces.iter().zip(&layer.face_corner_uvs) {
                    if row.len() != f.vertices.len() {
                        return Err(invalid());
                    }
                    for uv in row.iter().rev() {
                        ix.extend(((vals.len() / 8) as u32).to_le_bytes());
                        for v in uv {
                            if !v.is_finite() {
                                return Err(invalid());
                            }
                            vals.extend(v.to_le_bytes());
                        }
                    }
                }
                uv_values.push(vals);
                uv_indices.push(ix);
            }
            bounds.push(b[16..].to_vec());
            positions.push(p[16..].to_vec());
            keys.extend(digest(&p[16..]));
            let world=worlds[idx][frame];
            for &[x,y,z] in &m.vertices{let p=[x,z,-y,1.];
                for j in 0..3{let v=(0..4).map(|k|p[k]*world[k*4+j]).sum::<f64>();if !v.is_finite(){return Err(invalid())}global[frame][j]=global[frame][j].min(v);global[frame][j+3]=global[frame][j+3].max(v);}
            }
            let mut normal = vec![];
            for f in &m.faces {
                for &j in f.vertices.iter().rev() {
                    let [x, y, z] = m.vertex_normals[j as usize];
                    for a in [x, z, -y] {
                        normal.extend((a as f32).to_le_bytes());
                    }
                }
            }
            normals.push(normal);
        }
        // Array extent in bits 12..19 is per element, independent of sample length.
        // Leave the constant flag clear: one sample per time code.
        let mut props = vec![
            archive.samples(&bounds, false),
            archive.samples(&positions, true),
            archive.samples(&indices, true),
            archive.samples(&counts, true),
        ];
        let mut hdr = vec![];
        property(&mut hdr, 0x3065b1, n, ".selfBnds");
        property(&mut hdr, 0x4031a2, n, "P");
        property(&mut hdr, 0x1562, n, ".faceIndices");
        property(&mut hdr, 0x1562, n, ".faceCounts");
        if !uv_values.is_empty() {
            let uv_vals = archive.samples(&uv_values, true);
            let uv_ix = archive.samples(&uv_indices, true);
            let mut uvhdr = vec![];
            property(&mut uvhdr, 0x1021a2, n, ".vals");
            property(&mut uvhdr, 0x1552, n, ".indices");
            props.push(archive.compound(vec![uv_vals, uv_ix], &uvhdr));
            hdr.extend(compound_meta(1, "uv"));
        }
        let mut arb = vec![];
        let mut ah = vec![];
        let mut used = std::collections::BTreeSet::new();
        for (index, layer) in base.uv_layers.iter().enumerate().skip(1) {
            let name = &layer.name;
            if name.is_empty()
                || name.len() > 255
                || name.contains(['/', char::from(0)])
                || !used.insert(name)
            {
                return Err(invalid());
            }
            let mut arrays = vec![];
            let mut ids = vec![];
            for m in sequence {
                let rows = &m.uv_layers[index].face_corner_uvs;
                if rows.len() != m.faces.len()
                    || rows.iter().zip(&m.faces).any(|(r, f)| {
                        r.len() != f.vertices.len() || r.iter().flatten().any(|v| !v.is_finite())
                    })
                {
                    return Err(invalid());
                }
                let bytes: Vec<u8> = rows
                    .iter()
                    .flat_map(|r| r.iter().rev())
                    .flatten()
                    .flat_map(|x| x.to_le_bytes())
                    .collect();
                ids.push(
                    (0..u32::try_from(bytes.len() / 8).map_err(|_| invalid())?)
                        .flat_map(u32::to_le_bytes)
                        .collect(),
                );
                arrays.push(bytes);
            }
            let mut uvh = vec![];
            property(&mut uvh, 0xa021a2, n, ".vals");
            property(&mut uvh, 0x1552, n, ".indices");
            let refs = vec![archive.samples(&arrays, true), archive.samples(&ids, true)];
            arb.push(archive.compound(refs, &uvh));
            ah.extend(compound_meta(10, name));
        }
        for name in base.vertex_colors.keys() {
            if name.is_empty()
                || name.len() > 255
                || name.contains(['/', char::from(0)])
                || !used.insert(name)
            {
                return Err(invalid());
            }
            let mut arrays = vec![];
            for m in sequence {
                let colors = &m.vertex_colors[name];
                if colors.len() != m.vertices.len()
                    || colors.iter().flatten().any(|x| !x.is_finite())
                {
                    return Err(invalid());
                }
                arrays.push(
                    m.faces
                        .iter()
                        .flat_map(|f| f.vertices.iter().rev())
                        .flat_map(|&i| colors[i as usize])
                        .flat_map(f32::to_le_bytes)
                        .collect(),
                );
            }
            property(&mut ah, 0xb041a2, n, name);
            arb.push(archive.samples(&arrays, true));
        }
        for a in &base.custom_attributes {
            use aether_geometry::AttributeValues;
            let corner=a.domain=="CORNER";
            if !corner && a.domain!="POINT"{continue}
            if a.name.is_empty()||a.name.len()>255||a.name.contains(['/',char::from(0)])||!used.insert(&a.name){return Err(invalid())}
            let (pod,extent,metadata)=match &a.values{
                AttributeValues::Float(_)=>(10,1,if corner{22}else{12}),AttributeValues::Int(_)=>(6,1,if corner{23}else{19}),
                AttributeValues::Bool(_)=>(0,1,if corner{24}else{20}),AttributeValues::Vec3(_)=>(10,3,if corner{25}else{21}),
            };
            let mut arrays=Vec::new();
            for m in sequence {
                let att=m.custom_attributes.iter().find(|x|x.name==a.name&&x.domain==a.domain).ok_or_else(invalid)?;
                let expected=if corner{m.faces.iter().map(|f|f.vertices.len()).sum()}else{m.vertices.len()};
                let range:Vec<_>=if corner{let mut start=0;m.faces.iter().flat_map(|f|{let s=start;start+=f.vertices.len();(s..start).rev()}).collect()}else{(0..expected).collect()};
                let mut bytes=vec![];
                match &att.values{
                    AttributeValues::Float(v) if pod==10 && extent==1&&v.len()==expected&&v.iter().all(|x|x.is_finite())=>for &i in &range{bytes.extend(v[i].to_le_bytes());},
                    AttributeValues::Int(v) if pod==6 && v.len()==expected=>for &i in &range{bytes.extend(v[i].to_le_bytes());},
                    AttributeValues::Bool(v) if pod==0 && v.len()==expected=>for &i in &range{bytes.push(v[i].into());},
                    AttributeValues::Vec3(v) if pod==10&&extent==3&&v.len()==expected&&v.iter().flatten().all(|x|x.is_finite())=>for &i in &range{let [x,y,z]=v[i];for c in [x,z,-y]{bytes.extend(c.to_le_bytes());}},
                    _=>return Err(invalid())
                }arrays.push(bytes);
            }
            property(&mut ah,(metadata<<20)|(extent<<12)|(pod<<4)|0x102,n,&a.name);
            arb.push(archive.samples(&arrays, true));
        }
        let subd=extras.get(&idx).is_some_and(|e|e.subdivision_cage);
        if let Some(extra)=extras.get(&idx){
            for (name,tracks) in &extra.corner_colors{
                if name.is_empty()||name.len()>255||name.contains(['/',char::from(0)])||!used.insert(name)||tracks.len()!=frames{return Err(invalid())}
                let mut bytes=Vec::new();
                for (mesh,sample) in sequence.iter().zip(tracks){
                    if sample.len()!=mesh.faces.iter().map(|f|f.vertices.len()).sum::<usize>()||sample.iter().flatten().any(|v|!v.is_finite()){return Err(invalid())}
                    let mut a=vec![];let mut pos=0;
                    for f in &mesh.faces{let n=f.vertices.len();for c in sample[pos..pos+n].iter().rev(){for v in c{a.extend(v.to_le_bytes());}}pos+=n;}
                    bytes.push(a);
                }
                property(&mut ah,0xb041a2,n,name);arb.push(archive.samples(&bytes,true));
            }
            for (name,track) in &extra.point_vec2{
                if name.is_empty()||name.len()>255||name.contains(['/',char::from(0)])||!used.insert(name)||track.len()!=frames{return Err(invalid())}
                let mut bytes=Vec::new();
                for (mesh,sample) in sequence.iter().zip(track){
                    if sample.len()!=mesh.vertices.len()||sample.iter().flatten().any(|v|!v.is_finite()){return Err(invalid())}
                    bytes.push(sample.iter().flatten().flat_map(|x|x.to_le_bytes()).collect());
                }
                property(&mut ah,0x1c021a2,n,name);arb.push(archive.samples(&bytes,true));
            }
            if !extra.velocities.is_empty(){
                if extra.velocities.len()!=frames{return Err(invalid())}let mut bytes=Vec::new();
                for (mesh,sample) in sequence.iter().zip(&extra.velocities){
                    if sample.len()!=mesh.vertices.len()||sample.iter().flatten().any(|v|!v.is_finite()){return Err(invalid())}
                    bytes.push(sample.iter().flat_map(|&[x,y,z]|[x,z,-y]).flat_map(f32::to_le_bytes).collect());
                }
                property(&mut hdr,0x2031a2,n,".velocities");props.push(archive.samples(&bytes,true));
            }
        }
        if !arb.is_empty() {
            hdr.extend(compound_meta(0, ".arbGeomParams"));
            props.push(archive.compound(arb, &ah));
        }
        if !subd {property(&mut hdr,0x5031a2,n,"N");props.push(archive.samples(&normals,true));}
        if let Some(extra)=extras.get(&idx){
            if !extra.subd_tags.is_empty(){
                if !subd||!matches!(extra.subd_tags.len(),1)&&extra.subd_tags.len()!=frames{return Err(invalid())}
                let tracks:Vec<&OgawaSubdTags>=(0..frames).map(|i|&extra.subd_tags[i.min(extra.subd_tags.len()-1)]).collect();
                if sequence.iter().zip(&tracks).any(|(m,t)|!t.compatible_with(m)){return Err(invalid())}
                macro_rules! field_track{($member:ident,$label:literal,$flags:expr)=>{
                    if tracks.iter().any(|t|!t.$member.is_empty()){
                        let bytes:Vec<Vec<u8>>=tracks.iter().map(|t|t.$member.iter().flat_map(|x|x.to_le_bytes()).collect()).collect();
                        property(&mut hdr,$flags,n,$label);props.push(archive.samples(&bytes,true));
                    }
                }}
                field_track!(crease_indices,".creaseIndices",0x1562);
                field_track!(crease_lengths,".creaseLengths",0x1562);
                field_track!(crease_sharpnesses,".creaseSharpnesses",0x15a2);
                field_track!(corner_indices,".cornerIndices",0x1562);
                field_track!(corner_sharpnesses,".cornerSharpnesses",0x15a2);
                field_track!(holes,".holes",0x1562);
            }
        }
        let geom = archive.compound(props, &hdr);
        let shape_props = archive.compound(vec![geom], &compound_meta(if subd{26}else{6}, ".geom"));
        let mut shape_header=vec![];let mut shape_children=vec![shape_props];let mut face_keys=vec![];
        if let Some(extra)=extras.get(&idx){
            if extra.face_sets.len()>4096{return Err(invalid())}
            let mut used:Vec<std::collections::BTreeMap<i32,bool>>=vec![Default::default();frames];
            for (name,set) in &extra.face_sets{
                if name.is_empty()||name.len()>249||name.contains(['/',char::from(0)])||!(set.samples.len()==1||set.samples.len()==frames){return Err(invalid())}
                let mut values=vec![];let mut bounds=vec![];
                for f in 0..frames{
                    let ids=&set.samples[f.min(set.samples.len()-1)];let mesh=&sequence[f];
                    if ids.windows(2).any(|p|p[0]>=p[1])||ids.iter().any(|&v|v<0||v as usize>=mesh.faces.len()){return Err(invalid())}
                    let mut b=[f64::MAX,f64::MAX,f64::MAX,-f64::MAX,-f64::MAX,-f64::MAX];
                    for &i in ids{
                        if let Some(old)=used[f].insert(i,set.exclusive){if old||set.exclusive{return Err(invalid())}}
                        for &v in &mesh.faces[i as usize].vertices{
                            let [x,y,z]=mesh.vertices[v as usize];let p=[x,z,-y];
                            for k in 0..3{b[k]=b[k].min(p[k]);b[k+3]=b[k+3].max(p[k]);}
                        }
                    }
                    values.push(ids.iter().flat_map(|x|x.to_le_bytes()).collect());
                    bounds.push(b.into_iter().flat_map(f64::to_le_bytes).collect());
                }
                let mut hh=vec![];property(&mut hh,0x3065b1,n,".selfBnds");property(&mut hh,0x1562,n,".faces");
                let mut children=vec![archive.samples(&bounds,false),archive.samples(&values,true)];
                if set.exclusive{property(&mut hh,0x1c51,1,".facesExclusive");children.push(archive.samples(&[1u32.to_le_bytes().to_vec()],false));}
                let group=archive.compound(children,&hh);let prop=archive.compound(vec![group],&compound_meta(29,".faceset"));
                let mut oh=vec![];footer(&mut oh,&hh,&[]);let entry=archive.compound(vec![prop],&oh);
                child(&mut shape_header,name,30);shape_children.push(entry);face_keys.extend(digest(&oh));
            }
        }
        footer(&mut shape_header,&keys,&face_keys);
        let shape=archive.compound(shape_children,&shape_header);
        shapes[idx]=Some((shape,digest(&shape_header)));
    }
    let mut built=vec![None;objects.len()];
    for (i,node) in objects.iter().enumerate().rev(){
        let mut hdr=vec![];let mut keys=vec![];
        let xf=if node.local_abc.is_empty(){archive.identity()}else{archive.matrix_track(node.local_abc)};
        let mut parts=vec![xf];
        if let Some((shape,key))=shapes[i]{parts.push(shape);child(&mut hdr,&format!("{}Shape",node.name),if extras.get(&i).is_some_and(|e|e.subdivision_cage){27}else{9});keys.extend(key);}
        for &j in &children[i]{let (entry,key):(_, [u8;16])=built[j].ok_or_else(invalid)?;parts.push(entry);child(&mut hdr,objects[j].name,8);keys.extend(key);}
        footer(&mut hdr,node.name.as_bytes(),&keys);let key=digest(&hdr);
        built[i]=Some((archive.compound(parts,&hdr),key));
    }
    for (i,node) in objects.iter().enumerate(){if node.parent.is_none(){let (entry,key)=built[i].ok_or_else(invalid)?;root.push(entry);scene_keys.extend(key);child(&mut names,node.name,8);}}
    for b in &mut global{if b[0]>b[3]{*b=[0.;6];}}
    finish(
        archive,
        root,
        names,
        scene_keys,
        global,
        fps,
        first_frame,
        version,
        api,
    )
}
fn finish(
    mut archive: Archive,
    mut root: Vec<u64>,
    mut names: Vec<u8>,
    scene_keys: Vec<u8>,
    global: Vec<[f64; 6]>,
    fps: f64,
    first_frame: i32,
    version: u64,
    api: u64,
) -> Result<Vec<u8>, AetherError> {
    let frames = global.len();
    let n = frames as u8;
    let b: Vec<Vec<u8>> = global
        .into_iter()
        .map(|v| v.into_iter().flat_map(f64::to_le_bytes).collect())
        .collect();
    let bounds = archive.samples(&b, false);
    let mut top_hdr = vec![];
    property(&mut top_hdr, 0x3065b1, n, ".childBnds");
    root[0] = archive.compound(vec![bounds], &top_hdr);
    footer(&mut names, &top_hdr, &scene_keys);
    let top = archive.compound(root, &names);
    let meta =
        archive.data(format!("FramesPerTimeUnit={fps:.6};_ai_Application=AETHER").as_bytes());
    let mut timing = vec![];
    for (count, dt, start) in [
        (1u32, 1., 0.),
        (frames as u32, 1. / fps, first_frame as f64 / fps),
    ] {
        timing.extend(count.to_le_bytes());
        timing.extend(dt.to_le_bytes());
        timing.extend(1u32.to_le_bytes());
        timing.extend(start.to_le_bytes());
    }
    let clock = archive.data(&timing);
    let mut table = vec![];
    for entry in [
        "arrayExtent=1;geoScope=fvr;interpretation=vector;isGeomParam=true;podExtent=2;podName=float32_t;sourceName=UVMap",
        "arrayExtent=1;geoScope=vtx;interpretation=vector;isGeomParam=true;podExtent=3;podName=float32_t",
        "interpretation=box","geoScope=vtx;interpretation=point",
        "arrayExtent=1;geoScope=fvr;interpretation=normal;isGeomParam=true;podExtent=3;podName=float32_t",
        "schema=AbcGeom_PolyMesh_v1;schemaBaseType=AbcGeom_GeomBase_v1",
        "schema=AbcGeom_Xform_v3","schema=AbcGeom_Xform_v3;schemaObjTitle=AbcGeom_Xform_v3:.xform",
        "schema=AbcGeom_PolyMesh_v1;schemaBaseType=AbcGeom_GeomBase_v1;schemaObjTitle=AbcGeom_PolyMesh_v1:.geom",
        "arrayExtent=1;geoScope=fvr;interpretation=vector;isGeomParam=true;podExtent=2;podName=float32_t",
        "arrayExtent=1;geoScope=fvr;interpretation=rgba;isGeomParam=true;podExtent=4;podName=float32_t",
        "arrayExtent=1;geoScope=vtx;isGeomParam=true;podExtent=1;podName=float32_t",
        "schema=AbcGeom_Curve_v2;schemaBaseType=AbcGeom_GeomBase_v1",
        "schema=AbcGeom_Curve_v2;schemaBaseType=AbcGeom_GeomBase_v1;schemaObjTitle=AbcGeom_Curve_v2:.geom",
        "schema=AbcGeom_Points_v1;schemaBaseType=AbcGeom_GeomBase_v1",
        "schema=AbcGeom_Points_v1;schemaBaseType=AbcGeom_GeomBase_v1;schemaObjTitle=AbcGeom_Points_v1:.geom", "geoScope=var;interpretation=point","geoScope=var",
        "arrayExtent=1;geoScope=vtx;isGeomParam=true;podExtent=1;podName=int32_t",
        "arrayExtent=1;geoScope=vtx;isGeomParam=true;podExtent=1;podName=bool_t",
        "arrayExtent=1;geoScope=vtx;interpretation=vector;isGeomParam=true;podExtent=3;podName=float32_t",
        "arrayExtent=1;geoScope=fvr;isGeomParam=true;podExtent=1;podName=float32_t",
        "arrayExtent=1;geoScope=fvr;isGeomParam=true;podExtent=1;podName=int32_t",
        "arrayExtent=1;geoScope=fvr;isGeomParam=true;podExtent=1;podName=bool_t",
        "arrayExtent=1;geoScope=fvr;interpretation=vector;isGeomParam=true;podExtent=3;podName=float32_t",
        "schema=AbcGeom_SubD_v1;schemaBaseType=AbcGeom_GeomBase_v1",
        "schema=AbcGeom_SubD_v1;schemaBaseType=AbcGeom_GeomBase_v1;schemaObjTitle=AbcGeom_SubD_v1:.geom",
        "arrayExtent=1;geoScope=vtx;interpretation=vector;isGeomParam=true;podExtent=2;podName=float32_t",
        "schema=AbcGeom_FaceSet_v1;schemaBaseType=AbcGeom_GeomBase_v1",
        "schema=AbcGeom_FaceSet_v1;schemaBaseType=AbcGeom_GeomBase_v1;schemaObjTitle=AbcGeom_FaceSet_v1:.faceset"
    ]{table.push(entry.len() as u8);table.extend(entry.as_bytes());}
    let metadata = archive.data(&table);
    let offset = archive.group(&[version, api, top, meta, clock, metadata]);
    archive.0[8..16].copy_from_slice(&offset.to_le_bytes());
    Ok(archive.0)
}

/// One animated shape per archive. Counts and identifiers are sampled at every frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurveBasis { Polyline, Bezier, Nurbs }
#[derive(Clone,Copy)]
pub enum OgawaStream<'a> {
    /// Bezier positions explicitly encode anchor/right/left control triples.
    Curves { samples: &'a [crate::AbcCurveSample], basis: CurveBasis, cyclic: bool },
    Polylines(&'a [crate::AbcCurveSample]),
    Points(&'a [crate::AbcPointsSample]),
}
pub fn export_ogawa_stream(
    name: &str,
    stream: OgawaStream<'_>,
    fps: f64,
    first: i32,
) -> Result<Vec<u8>, AetherError> {
    let bad = || AetherError::InvalidInput("Malformed Ogawa point or polyline sequence".into());
    let (frames, schema) = match stream {
        OgawaStream::Polylines(v) | OgawaStream::Curves{samples:v,..} => (v.len(), 13),
        OgawaStream::Points(v) => (v.len(), 15),
    };
    if !(1..=255).contains(&frames)
        || !fps.is_finite()
        || fps <= 0.
        || name.is_empty()
        || name.contains(['/', char::from(0)])
    {
        return Err(bad());
    }
    let mut archive = Archive(b"Ogawa\xff\0\x01".to_vec());
    archive.0.extend([0; 8]);
    let version = archive.data(&0u32.to_le_bytes());
    let api = archive.data(&10803u32.to_le_bytes());
    let mut bounds = vec![];
    let mut global = vec![];
    let mut positions = vec![];
    let mut topology = vec![];
    let mut keys = vec![];
    for i in 0..frames {
        let points = match stream {
            OgawaStream::Polylines(v) | OgawaStream::Curves{samples:v,..} => {
                let s=&v[i];
                let (basis,cyclic)=match stream{OgawaStream::Curves{basis,cyclic,..}=>(basis,cyclic),_=>(CurveBasis::Polyline,false)};
                if s.n_vertices.iter().any(|&n|n<2)||s.n_vertices.iter().try_fold(0usize,|x,&n|x.checked_add(n as usize))!=Some(s.positions.len()){return Err(bad())}
                if basis==CurveBasis::Nurbs {
                    if s.orders.len()!=s.n_vertices.len() || s.orders.iter().zip(&s.n_vertices).any(|(&o,&n)|o<2||o as i32>n)
                        || (!s.weights.is_empty()&&(s.weights.len()!=s.positions.len()||s.weights.iter().any(|w|!w.is_finite())))
                        || s.knots.iter().any(|v|!v.is_finite()) {return Err(bad())}
                    if !s.knots.is_empty(){
                        let mut knots=s.knots.as_slice();
                        for (&order,&count) in s.orders.iter().zip(&s.n_vertices){
                            let (series,rest)=knots.split_at_checked(count as usize+order as usize).ok_or_else(bad)?;
                            if series.windows(2).any(|w|w[0]>w[1]){return Err(bad())} knots=rest;
                        }
                        if !knots.is_empty(){return Err(bad())}
                    }
                } else if !s.orders.is_empty()||!s.knots.is_empty()||!s.weights.is_empty()||
                        (basis==CurveBasis::Bezier&&s.n_vertices.iter().any(|&k|if cyclic{k<6||k%3!=0}else{k<4||(k-1)%3!=0})){return Err(bad())}
                topology.push(s.n_vertices.iter().flat_map(|x| x.to_le_bytes()).collect());
                &s.positions
            }
            OgawaStream::Points(v) => {
                let s = &v[i];
                if s.positions.len() != s.ids.len()
                    || s.ids
                        .iter()
                        .collect::<std::collections::BTreeSet<_>>()
                        .len()
                        != s.ids.len()
                {
                    return Err(bad());
                }
                topology.push(s.ids.iter().flat_map(|x| x.to_le_bytes()).collect());
                &s.positions
            }
        };
        if points.is_empty() {
            return Err(bad());
        }
        let mut b = [f64::MAX, f64::MAX, f64::MAX, f64::MIN, f64::MIN, f64::MIN];
        let mut p = vec![];
        for &[x, y, z] in points {
            for (j, a) in [x, z, -y].into_iter().enumerate() {
                if !(a as f32).is_finite() {
                    return Err(bad());
                }
                b[j] = b[j].min(a);
                b[j + 3] = b[j + 3].max(a);
                p.extend((a as f32).to_le_bytes());
            }
        }
        keys.extend(digest(&p));
        positions.push(p);
        bounds.push(b.iter().flat_map(|x| x.to_le_bytes()).collect());
        global.push(b);
    }
    let mut props = vec![
        archive.samples(&bounds, false),
        archive.samples(&positions, true),
        archive.samples(&topology, true),
    ];
    let mut hdr = vec![];
    let n = frames as u8;
    property(&mut hdr, 0x3065b1, n, ".selfBnds");
    property(
        &mut hdr,
        if schema == 13 { 0x4031a2 } else { 0x11031a2 },
        n,
        "P",
    );
    if schema == 13 {
        property(&mut hdr, 0x1163, n, "nVertices");
        property(&mut hdr, 0x4111, n, "curveBasisAndType");
        let (basis,cyclic)=match stream {OgawaStream::Curves{basis,cyclic,..}=>(basis,cyclic),_=>(CurveBasis::Polyline,false)};
        let (kind,base)=match basis {CurveBasis::Polyline=>(1,0),CurveBasis::Bezier=>(0,1),CurveBasis::Nurbs=>(2,2)};
        props.push(archive.samples(&vec![vec![kind,cyclic.into(),base,base];frames],false));
        if let OgawaStream::Curves{samples,basis:CurveBasis::Nurbs,..}=stream{
            property(&mut hdr,0x1113,n,".orders");
            props.push(archive.samples(&samples.iter().map(|s|s.orders.clone()).collect::<Vec<_>>(),true));
            for (p,name) in [(0,"w"),(1,".knots")]{
                let stream:Vec<Vec<u8>>=samples.iter().map(|s|(if p==0{&s.weights}else{&s.knots}).iter().flat_map(|x|x.to_le_bytes()).collect()).collect();
                if stream.iter().any(|s|!s.is_empty()){
                    if stream.iter().any(Vec::is_empty){return Err(bad())}
                    property(&mut hdr,0x11a2,n,name);props.push(archive.samples(&stream,true));
                }
            }
        }
    } else {
        property(&mut hdr, 0x1201172, n, ".pointIds");
    }
    let geom = archive.compound(props, &hdr);
    let container = archive.compound(vec![geom], &compound_meta(schema, ".geom"));
    let mut sh = vec![];
    footer(&mut sh, &keys, &[]);
    let shape = archive.compound(vec![container], &sh);
    let mut xf = vec![];
    child(&mut xf, &format!("{name}Shape"), schema + 1);
    footer(&mut xf, name.as_bytes(), &sh);
    let mut names = vec![];
    child(&mut names, name, 8);
    let id = archive.identity();
    let root = vec![0, archive.compound(vec![id, shape], &xf)];
    finish(
        archive,
        root,
        names,
        digest(&xf).to_vec(),
        global,
        fps,
        first,
        version,
        api,
    )
}

#[cfg(test)]
mod codex_tests {
    use super::*;
    use crate::{import_alembic_ogawa_sequences, AbcPointsSample};
    #[test]
    fn varying_point_ids_are_not_replaced_by_ordinals() {
        let mut frames = vec![
            AbcPointsSample {
                positions: vec![[0.; 3]],
                ids: vec![17],
            },
            AbcPointsSample {
                positions: vec![[1.; 3], [0.; 3]],
                ids: vec![42, 17],
            },
        ];
        let bytes = export_ogawa_stream("Cloud", OgawaStream::Points(&frames), 24., 1).unwrap();
        let data = import_alembic_ogawa_sequences(&bytes).unwrap();
        assert_eq!(data.points[0].samples[1].ids, [42, 17]);
        frames[1].ids[0] = 17;
        assert!(export_ogawa_stream("Cloud", OgawaStream::Points(&frames), 24., 1).is_err());
    }
    #[test]
    fn reject_invalid_secondary_layer() {
        let mut panel = Mesh::create_box("test", [1.; 3]);
        for name in ["UVMap", "Detail"] {
            panel.uv_layers.push(aether_geometry::UvLayer {
                name: name.into(),
                face_corner_uvs: vec![vec![[0.; 2]; 4]; 6],
            });
        }
        panel.uv_layers[1].face_corner_uvs[2].pop();
        assert!(export_ogawa_scene(&[("test", &[panel])], 24., 1).is_err());
    }
}
