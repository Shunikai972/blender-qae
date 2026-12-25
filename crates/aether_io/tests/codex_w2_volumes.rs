#![forbid(unsafe_code)]
use aether_io::vdb_dense::*;
fn mat()->[[f64;4];4]{[[1.,0.25,0.,0.],[-0.5,2.,0.,0.],[0.,0.,1.5,0.],[2.,-3.,4.,1.]]}
#[test]
fn half_rne_extreme_and_mask_semantics(){
    let mut g=SparseGrid::from_background([0.33333],mat()).unwrap();
    let vals=[1.00048828125_f32,1.00146484375,2f32.powi(-25),3.*2f32.powi(-25),-0.,65504.,-1.11,4.1273];
    let expected=[1.,1.001953125,0.,2f32.powi(-23),-0.,65504.,-1.1103515625,4.12890625];
    for (i,&v) in vals.iter().enumerate(){g.set_voxel([i as i32,0,0],[v],i%2==0).unwrap();}
    g.insert_tile([16;3],8,[4.1273],true).unwrap();g.insert_tile([256;3],128,[4.1273],false).unwrap();
    g.insert_tile([4096;3],4096,[4.1273],true).unwrap();
    for mode in [SparseEncoding::Raw,SparseEncoding::Zip,SparseEncoding::Active,SparseEncoding::ZipActive]{
        let b=write_sparse_archive(&[SparseArchiveGrid::FloatHalf("density",&g)],mode).unwrap();
        let r=read_sparse_grid::<1>(&b,"density").unwrap();
        assert_eq!(r.background,[0.333251953125]);
        for (i,&v) in expected.iter().enumerate(){let (x,on)=r.sample([i as i32,0,0]);assert_eq!(x[0].to_bits(),v.to_bits());assert_eq!(on,i%2==0);}
        assert_eq!(r.sample([17;3]),([4.12890625],true));
        assert_eq!(r.sample([257;3]),([4.12890625],false));
        // OpenVDB serializes root tiles as full-width values, even in HalfFloat archives.
        assert_eq!(r.sample([4097;3]),([4.1273],true));
    }
    g.set_voxel([1,1,1],[65520.],true).unwrap();assert!(write_sparse_archive(&[SparseArchiveGrid::FloatHalf("density",&g)],SparseEncoding::Raw).is_err());
}
#[test]
fn frustum_inverse_and_non_affine_opt_in(){
    let f=FrustumTransform{min:[-4.,-6.,-2.],max:[12.,10.,20.],taper:0.35,depth:3.};
    let mut g=SparseGrid::from_frustum([0.0,0.,0.],mat(),f).unwrap();
    g.set_voxel([1,2,3],[2.5,-4.,1.],true).unwrap();
    for p in [[-4.,-6.,-2.],[12.,10.,20.],[0.,0.,4.],[-4.,-6.,20.]]{
        let w=g.position_to_world(p).unwrap();let q=g.position_to_index(w).unwrap();
        assert!(p.iter().zip(q).all(|(&x,y)|(x-y).abs()<1e-10));
    }
    let b=write_sparse_archive(&[SparseArchiveGrid::Vec3sHalf("flow",&g)],SparseEncoding::ZipActive).unwrap();
    assert!(read_sparse_grid::<3>(&b,"flow").is_none());
    let r=read_sparse_mapped_grid::<3>(&b,"flow").unwrap();assert_eq!(r.frustum,Some(f));assert_eq!(r.index_to_world,mat());assert_eq!(r.sample([1,2,3]),([2.5,-4.,1.],true));
}

#[test]
fn sparse_stream_contract_preserves_signed_regions_values_and_masks(){
    let mut g=SparseGrid::from_background([0.125,-0.25,0.5],mat()).unwrap();
    let p=[i32::MIN+1,i32::MAX,-12345];let off=[i32::MIN+2,i32::MAX,-12345];
    g.set_voxel(p,[0.125,-0.25,0.5],true).unwrap();
    g.set_voxel(off,[1.,2.,3.],false).unwrap();
    g.insert_tile([4096;3],4096,[4.,5.,6.],true).unwrap();
    g.insert_tile([256;3],128,[7.,8.,9.],false).unwrap();
    let b=SparseStreamBudget{max_tiles:2,max_leaf_blocks:1,max_source_bytes:1<<20};
    let v=g.affine_stream_view(b).unwrap();let s=v.stats();assert_eq!(s.active_tiles,1);assert_eq!(s.active_voxels_in_tiles,4096u64.pow(3));assert_eq!(s.active_leaf_voxels,1);
    assert_eq!(s.active_bounds,Some(([p[0] as i64,4096,p[2] as i64],[8191,p[1] as i64,8191])));
    let leaf=v.leaf_blocks().next().unwrap();let idx=((p[0]-leaf.origin[0])*64+(p[1]-leaf.origin[1])*8+p[2]-leaf.origin[2]) as usize;
    assert_eq!(leaf.values[idx],*v.background());assert_ne!(leaf.active_mask[idx/8]&(1<<(idx%8)),0);
    assert_eq!(v.sample(off),([1.,2.,3.],false));assert!(v.tiles().any(|t|!t.active&&t.value==&[7.,8.,9.]));
    assert!(g.affine_stream_view(SparseStreamBudget{max_tiles:1,..b}).is_err());
    assert!(g.affine_stream_view(SparseStreamBudget{max_source_bytes:s.source_bytes-1,..b}).is_err());
}
