use super::*;
pub(super) fn write_groups(schema:&crate::SdnaSchema,mesh:&Mesh,mb:&mut [u8],out:&mut Vec<u8>,alloc:&mut dyn FnMut()->u64)->Result<(),AetherError>{
 if mesh.vertex_groups.is_empty(){return Ok(());}
 let idx=|ty:&str|schema.struct_by_name[ty] as i32;
 let size=|ty:&str|schema.structs[idx(ty) as usize].size;
 let off=|ty:&str,k:&str|schema.field_path_offset(ty,k).expect("Blender 5.2 SDNA");
 let ptrs:Vec<_>=mesh.vertex_groups.iter().map(|_|alloc()).collect();
 let mut names=std::collections::BTreeSet::new();
 let mut weights=vec![Vec::<u8>::new();mesh.vertices.len()];
 let err=||AetherError::InvalidInput("Invalid Blender vertex group name, index or weight".into());
 let mut last=vec![None;weights.len()];
 for (i,g) in mesh.vertex_groups.iter().enumerate(){
 if g.name.is_empty() || g.name.len()>63 || g.name.contains('\0') || !names.insert(&g.name) {return Err(err());}
 let mut group=vec![0;size("bDeformGroup")];
 let at=off("bDeformGroup","name");
 group[at..at+g.name.len()].copy_from_slice(g.name.as_bytes());
 if i>0 {write_u64_at(&mut group,off("bDeformGroup","prev"),ptrs[i-1]);}
 if let Some(&next)=ptrs.get(i+1){write_u64_at(&mut group,off("bDeformGroup","next"),next);}
 write_large_bhead8(out,"DATA",idx("bDeformGroup"),ptrs[i],&group,1);
 for &(vertex,value) in &g.weights {
 let j=vertex as usize;
 let row=weights.get_mut(j).ok_or_else(err)?;
 if !(0.0..=1.0).contains(&value) || last[j]==Some(i){return Err(err());}
 last[j]=Some(i);
 let start=row.len();
 row.resize(start+size("MDeformWeight"),0);
 write_i32_at(row,start+off("MDeformWeight","def_nr"),i as i32);
 write_f32_at(row,start+off("MDeformWeight","weight"),value);
 }
 }
 let list=off("Mesh","vertex_group_names");
 write_u64_at(mb,list,ptrs[0]);
 write_u64_at(mb,list+8,*ptrs.last().unwrap());
 write_i32_at(mb,off("Mesh","vertex_group_active_index"),1);
 let layer_ptr=alloc();
 let verts_ptr=alloc();
 write_u64_at(mb,off("Mesh","vdata.layers"),layer_ptr);
 for k in ["vdata.totlayer","vdata.maxlayer"]{write_i32_at(mb,off("Mesh",k),1);}
 write_i32_at(mb,off("Mesh","vdata.totsize"),size("MDeformVert") as i32);
 let mut layer=vec![0;size("CustomDataLayer")];
 write_i32_at(&mut layer,off("CustomDataLayer","type"),2);
 write_u64_at(&mut layer,off("CustomDataLayer","data"),verts_ptr);
 write_large_bhead8(out,"DATA",idx("CustomDataLayer"),layer_ptr,&layer,1);
 let mut verts=vec![0;size("MDeformVert")*weights.len()];
 let mut weight_blocks=Vec::new();
 for (row,v) in weights.iter().zip(verts.chunks_exact_mut(size("MDeformVert"))){
 if !row.is_empty(){
 let n=row.len()/size("MDeformWeight");
 let p=alloc();
 write_i32_at(v,off("MDeformVert","totweight"),n as i32);
 write_u64_at(v,off("MDeformVert","dw"),p);
 write_large_bhead8(&mut weight_blocks,"DATA",idx("MDeformWeight"),p,row,n as i64);
 }
 }
 write_large_bhead8(out,"DATA",idx("MDeformVert"),verts_ptr,&verts,mesh.vertices.len() as i64);
 out.extend(weight_blocks);
 Ok(())
}
