//! Mesh-owned deform groups and CD_MDEFORMVERT weights in Blender 5.2.
use super::*;
use aether_geometry::VertexGroup;
impl BlendFile {
 pub(crate) fn read_deform_groups<'a>(&'a self,data_by_ptr:&dyn Fn(u64)->Option<&'a BHead>,d:&[u8],m:&mut Mesh)->Option<()> {
 let le=self.header.little_endian;
 let bytes=|p|self.block_slice(data_by_ptr(p)?);
 let field=|ty:&str,name:&str|self.sdna.field_path_offset(ty,name);
 let mut p=self.read_ptr(d,field("Mesh","vertex_group_names")?);
 let mut seen=std::collections::BTreeSet::new();
 while p!=0 && seen.insert(p){
 let g=bytes(p)?;
 let name=self.read_cstr_at(g,field("bDeformGroup","name")?,64);
 m.vertex_groups.push(VertexGroup{name,weights:vec![]});
 p=self.read_ptr(g,field("bDeformGroup","next")?);
 }
 if m.vertex_groups.is_empty(){return Some(());}
 let layers=bytes(self.read_ptr(d,field("Mesh","vdata.layers")?))?;
 let count=read_i32(d,field("Mesh","vdata.totlayer")?,le)?.max(0) as usize;
 let ty=field("CustomDataLayer","type")?;
 let layer=layers.chunks_exact(self.sdna.get_struct("CustomDataLayer")?.size.max(1)).take(count).find(|l|read_i32(l,ty,le)==Some(2))?;
 let verts=bytes(self.read_ptr(layer,field("CustomDataLayer","data")?))?;
 let stride=self.sdna.get_struct("MDeformWeight")?.size.max(1);
 let dw=field("MDeformVert","dw")?;
 let total=field("MDeformVert","totweight")?;
 let group=field("MDeformWeight","def_nr")?;
 let value=field("MDeformWeight","weight")?;
 for (i,v) in verts.chunks_exact(self.sdna.get_struct("MDeformVert")?.size.max(1)).take(m.vertices.len()).enumerate(){
 let n=read_i32(v,total,le)?.max(0) as usize;
 if n==0{continue;}
 let weights=bytes(self.read_ptr(v,dw))?;
 for w in weights.chunks_exact(stride).take(n){
 if let Some(g)=m.vertex_groups.get_mut(read_i32(w,group,le)? as usize){
 g.weights.push((i as u32,read_f32(w,value,le)?));
 }
 }
 }
 Some(())
 }
}
