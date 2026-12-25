use aether_io::vdb_dense::*;
use serde_json::{json,Value};
use std::{fs,path::Path};
const POS:[[i32;3];12]=[[-1000000,12,-32],[0,0,0],[1,0,0],[2,0,0],[3,0,0],[4,0,0],[5,0,0],[6,0,0],[7,0,0],[17,17,17],[257,257,257],[4097,4097,4097]];
const Q:[[f64;3];6]=[[-4.,-6.,-2.],[12.,10.,20.],[0.,0.,4.],[-4.,-6.,20.],[2.5,-1.25,8.75],[5.3,1.7,-1.]];
fn mat()->[[f64;4];4]{[[1.,0.25,0.,0.],[-0.5,2.,0.,0.],[0.,0.,1.5,0.],[2.,-3.,4.,1.]]}
fn points<const N:usize>(g:&SparseGrid<N>)->Value{
    let samples:Vec<_>=POS.iter().map(|&p|{let (v,on)=g.sample(p);json!([v.to_vec(),on])}).collect();
    let world:Vec<_>=Q.iter().map(|&p|g.position_to_world(p).unwrap()).collect();
    let back:Vec<_>=world.iter().map(|&p|g.position_to_index(p).unwrap()).collect();
    json!({"samples":samples,"background":g.background.to_vec(),"world":world,"inverse":back})
}
fn main()->Result<(),Box<dyn std::error::Error>>{
    let dir=std::env::args().nth(1).ok_or("directory")?;let d=Path::new(&dir);
    let mut g=SparseGrid::from_background([0.33333],mat())?;
    let mut h=SparseGrid::from_background([0.5,0.66666,-0.33333],mat())?;
    let vals=[1.00048828125_f32,1.00146484375,2f32.powi(-25),3.*2f32.powi(-25),-0.,65504.,-1.11,4.1273];
    for (i,&v) in vals.iter().enumerate(){g.set_voxel([i as i32,0,0],[v],i%2==0)?;h.set_voxel([i as i32,0,0],[v,v*0.25,-v],i%2==0)?;}
    for (a,b,side,on) in [(16,17,8,true),(256,257,128,false),(4096,4097,4096,true)]{
        g.insert_tile([a;3],side,[4.1273],on)?;h.insert_tile([a;3],side,[4.1273,0.125,-1.11],on)?;
        assert_eq!(g.sample([b;3]).1,on);
    }
    g.set_voxel([-1000000,12,-32],[1.75],true)?;h.set_voxel([-1000000,12,-32],[1.75,-0.5,2.25],true)?;
    let mut out=serde_json::Map::new();
    let half=fs::read(d.join("half_ref.vdb"))?;
    let sparse=read_sparse_grid::<1>(&half,"scalar").ok_or("stream source scalar")?;
    let vector_sparse=read_sparse_grid::<3>(&half,"vector").ok_or("stream source vector")?;
    let budget=SparseStreamBudget{max_tiles:262144,max_leaf_blocks:8192,max_source_bytes:1<<20};
    fn measure<const N:usize>(g:&SparseGrid<N>,budget:SparseStreamBudget)->Result<Value,Box<dyn std::error::Error>>{
        let v=g.affine_stream_view(budget)?;let s=v.stats();let active=s.active_leaf_voxels+s.active_voxels_in_tiles;
        assert!(s.source_bytes<1<<20&&active>60_000_000_000);
        assert!(v.leaf_blocks().all(|b|b.values.len()==512&&b.origin.iter().all(|x|x%8==0)));
        assert!(v.tiles().any(|b|!b.active&&b.side==128&&b.value!=v.background()));
        assert!(v.tiles().any(|b|b.active&&b.side==4096));
        let p=[-1000000,12,-32];assert!(v.sample(p).1);
        let b=v.leaf_blocks().find(|b|(0..3).all(|i|p[i]>=b.origin[i]&&(p[i] as i64)<b.origin[i] as i64+8)).ok_or("signed leaf")?;
        let i=((p[0]-b.origin[0])*64+(p[1]-b.origin[1])*8+p[2]-b.origin[2]) as usize;
        assert!(b.active_mask[i/8]&(1<<(i%8))!=0);assert_eq!(b.values[i],v.sample(p).0);
        let m=v.index_to_world();let inv=v.world_to_index();let q=[-3.5,12.25,8.5,1.];
        let w:[f64;4]=std::array::from_fn(|j|(0..4).map(|i|q[i]*m[i][j]).sum());
        let back:[f64;4]=std::array::from_fn(|j|(0..4).map(|i|w[i]*inv[i][j]).sum());assert!(q.iter().zip(back).all(|(&x,y)|(x-y).abs()<1e-10));
        assert!(g.affine_stream_view(SparseStreamBudget{max_source_bytes:s.source_bytes-1,..budget}).is_err());
        assert!(g.affine_stream_view(SparseStreamBudget{max_leaf_blocks:s.leaf_blocks-1,..budget}).is_err());
        assert!(g.affine_stream_view(SparseStreamBudget{max_tiles:s.tiles-1,..budget}).is_err());
        Ok(json!({"active_count":active,"active_leaf":s.active_leaf_voxels,"bounds":s.active_bounds,"source_bytes":s.source_bytes,"tiles":s.tiles,"leaf_blocks":s.leaf_blocks}))
    }
    out.insert("stream".into(),json!({"scalar":measure(&sparse,budget)?,"vector":measure(&vector_sparse,budget)?}));
    for (name,enc) in [("raw",SparseEncoding::Raw),("zip",SparseEncoding::Zip),("mask",SparseEncoding::Active),("zipmask",SparseEncoding::ZipActive)]{
        let b=write_sparse_archive(&[SparseArchiveGrid::FloatHalf("scalar",&g),SparseArchiveGrid::Vec3sHalf("vector",&h)],enc)?;
        fs::write(d.join(format!("{name}.vdb")),&b)?;
        out.insert(name.into(),json!({"scalar":points(&read_sparse_grid::<1>(&b,"scalar").ok_or("half scalar read")?),"vector":points(&read_sparse_grid::<3>(&b,"vector").ok_or("half vec3 read")?)}));
    }
    let src=fs::read(d.join("frustum_ref.vdb"))?;
    let fr=read_sparse_mapped_grid::<1>(&src,"frustum").ok_or("frustum source read")?;
    assert!(read_sparse_grid::<1>(&src,"frustum").is_none());assert!(fr.affine_stream_view(budget).is_err());out.insert("frustum".into(),points(&fr));
    let b=write_sparse_archive(&[SparseArchiveGrid::Float("frustum",&fr)],SparseEncoding::ZipActive)?;fs::write(d.join("frustum_roundtrip.vdb"),b)?;
    let own=SparseGrid::from_frustum([0.125],mat(),FrustumTransform{min:[-4.,-6.,-2.],max:[12.,10.,20.],taper:0.35,depth:3.})?;
    let b=write_sparse_archive(&[SparseArchiveGrid::Float("native_frustum",&own)],SparseEncoding::Raw)?;fs::write(d.join("native_frustum.vdb"),b)?;
    out.insert("native_frustum".into(),points(&own));
    let src=fs::read(d.join("instance_ref.vdb"))?;
    let hdr=aether_io::parse_vdb_header(&src)?;let alias=hdr.grids.iter().find(|q|q.name=="link").ok_or("instance descriptor")?;
    assert_eq!(alias.instance_parent,"base");assert_eq!(alias.block_pos,0);
    let base=read_sparse_grid::<1>(&src,"base").ok_or("base tree")?;
    let link=read_sparse_grid::<1>(&src,"link").ok_or("instance resolved tree")?;
    assert_eq!(base.sample([1,0,0]),link.sample([1,0,0]));
    let mut cyclic=src.clone();let last=alias.grid_pos as usize-24;assert_eq!(&cyclic[last-4..last],b"base");
    cyclic[last-4..last].copy_from_slice(b"link");assert!(read_sparse_grid::<1>(&cyclic,"link").is_none());
    out.insert("instances".into(),json!({"base":points(&base),"link":points(&link)}));
    let b=write_sparse_archive(&[SparseArchiveGrid::Float("base",&base),SparseArchiveGrid::Float("link",&link)],SparseEncoding::ZipActive)?;
    fs::write(d.join("instance_roundtrip.vdb"),b)?;
    let instances=[SparseGridInstance{name:"link",parent:"base",index_to_world:link.index_to_world,frustum:link.frustum,metadata:&link.metadata}];
    let b=write_sparse_archive_with_instances(&[SparseArchiveGrid::Float("base",&base)],&instances,SparseEncoding::ZipActive)?;
    let h=aether_io::parse_vdb_header(&b)?;assert_eq!(h.grids[1].block_pos,0);assert_eq!(h.grids[1].instance_parent,"base");
    assert_eq!(read_sparse_grid::<1>(&b,"link").ok_or("native alias")?.sample([1,0,0]),link.sample([1,0,0]));
    fs::write(d.join("instance_shared.vdb"),b)?;
    fs::write(d.join("native.json"),serde_json::to_string_pretty(&out)?)?;Ok(())
}
