//! Direct pre-2.8 Mesh arrays: MVert/MEdge and MFace or MPoly/MLoop from file SDNA.
//! Blender's mesh_legacy_convert.cc handles versioning; this reader reproduces only the authored
//! positions, winding/material/smooth indices, and explicit/loose edges supported by these layouts.
use super::{BlendFile,SdnaStruct,Mesh,Face,read_u16,read_i32,read_f32x3};
use std::collections::BTreeSet;
fn integer(row:&[u8],s:&SdnaStruct,name:&str,little:bool)->Option<u32>{
    let f=s.field(name)?;
    match f.size{
        1=>Some(*row.get(f.offset)? as u32),
        2=>Some(u32::from(read_u16(row,f.offset,little)?)),
        4=>Some(u32::try_from(read_i32(row,f.offset,little)?).ok()?),
        _=>None,
    }
}
fn array<'a>(bf:&'a BlendFile,row:&[u8],s:&SdnaStruct,name:&str,ty:&SdnaStruct,count:usize)->Option<&'a[u8]>{
    if count==0{return Some(&[]);}
    let ptr=bf.read_ptr(row,s.field_offset(name)?);let b=bf.block_by_ptr(ptr)?;
    if bf.sdna.structs.get(usize::try_from(b.sdna_nr).ok()?)?.name!=ty.name||ty.size==0{return None;}
    bf.block_slice(b)?.get(..count.checked_mul(ty.size)?)
}
impl BlendFile{
    pub(crate) fn legacy_mesh_direct(&self,name:&str,d:&[u8],me:&SdnaStruct,n:usize)->Option<Mesh>{
        if self.header.file_version>=280||n==0||n>16_000_000{return None;}
        let le=self.header.little_endian;
        let v=self.sdna.get_struct("MVert")?;
        let vertices=array(self,d,me,"mvert",v,n)?.chunks_exact(v.size).map(|p|{
            let x=read_f32x3(p,v.field_offset("co")?,le)?;
            x.iter().all(|v|v.is_finite()).then(||x.map(f64::from))
        }).collect::<Option<Vec<_>>>()?;
        let count=|n:&str|integer(d,me,n,le).map(|x|x as usize);
        let mut faces=Vec::<Face>::new();let mut edges=BTreeSet::<[u32;2]>::new();
        let add_edge=|set:&mut BTreeSet<[u32;2]>,a:u32,b:u32|->Option<()>{
            if a as usize>=n||b as usize>=n||a==b{return None;}
            set.insert(if a<b{[a,b]}else{[b,a]});Some(())
        };
        if let Some(ec)=count("totedge").filter(|&ec|ec>0){
            let t=self.sdna.get_struct("MEdge")?;
            for p in array(self,d,me,"medge",t,ec)?.chunks_exact(t.size){
                add_edge(&mut edges,integer(p,t,"v1",le)?,integer(p,t,"v2",le)?)?;
            }
        }
        let fc=count("totface").unwrap_or(0);
        let pc=count("totpoly").unwrap_or(0);
        if pc>0 {
            let t=self.sdna.get_struct("MPoly")?;let l=self.sdna.get_struct("MLoop")?;
            let nloop=count("totloop")?;
            let loops=array(self,d,me,"mloop",l,nloop)?;
            for p in array(self,d,me,"mpoly",t,pc)?.chunks_exact(t.size){
                let start=integer(p,t,"loopstart",le)? as usize;let count=integer(p,t,"totloop",le)? as usize;
                if count<3||start.checked_add(count)?>nloop{return None;}
                let mut ids=Vec::with_capacity(count);
                for i in start..start+count{ids.push(integer(&loops[i*l.size..(i+1)*l.size],l,"v",le)?);}
                faces.push(Face{vertices:ids,smooth:integer(p,t,"flag",le)?&1!=0,material_index:integer(p,t,"mat_nr",le)?});
            }
        }else if fc>0{
            let t=self.sdna.get_struct("MFace")?;
            for p in array(self,d,me,"mface",t,fc)?.chunks_exact(t.size){
                let mut vs=vec![integer(p,t,"v1",le)?,integer(p,t,"v2",le)?,integer(p,t,"v3",le)?,integer(p,t,"v4",le)?];
                // Old MFace represents loose edges with both v3/v4 zero. Real triangles
                // have nonzero v3, and valid quads nonzero v4 (versioning cycles indices).
                if vs[2]==0&&vs[3]==0{
                    add_edge(&mut edges,vs[0],vs[1])?;
                    continue;
                }
                if vs[3]==0{vs.pop();}
                faces.push(Face{vertices:vs,smooth:integer(p,t,"flag",le)?&1!=0,material_index:integer(p,t,"mat_nr",le)?});
            }
        }
        for f in &faces{
            if f.vertices.iter().copied().collect::<BTreeSet<_>>().len()!=f.vertices.len(){return None;}
            for (&a,&b) in f.vertices.iter().zip(f.vertices.iter().cycle().skip(1)){add_edge(&mut edges,a,b)?;}
        }
        let mut mesh=Mesh::new(name,vertices,faces);
        mesh.edges=edges.into_iter().collect();mesh.source_precision=aether_core::NumericPrecision::F32;
        // Material slots refer to a pointer array. Never invent missing ID names.
        if let Some(nmat)=count("totcol").filter(|&n|n>0&&n<=32767){
            let mat_ptr=self.read_ptr(d,me.field_offset("mat")?);
            let block=self.block_by_ptr(mat_ptr)?;let data=self.block_slice(block)?;let stride=self.header.pointer_size as usize;
            if nmat.checked_mul(stride)?>data.len(){return None;}
            for i in 0..nmat{
                let p=self.read_ptr(data,i*stride);
                let label=if p==0{String::new()}else{let b=self.block_by_ptr(p)?;self.read_id_name(self.block_slice(b)?)};
                mesh.material_slots.push(label);
            }
        }
        Some(mesh)
    }
}
