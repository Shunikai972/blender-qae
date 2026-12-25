#![forbid(unsafe_code)]
use aether_io::vdb_dense::*;
fn mat()->[[f64;4];4]{[[1.,0.25,0.,0.],[-0.5,2.,0.,0.],[0.,0.,1.5,0.],[2.,-3.,4.,1.]]}
#[test]
fn full_double_and_signed_vector_never_narrow(){
 let mut d=SparseGrid::from_double_background([1e-100],mat()).unwrap();
 let mut v=SparseGrid::from_double_background([1e-100,-1e-99,-0.],mat()).unwrap();
 let mut i=SparseGrid::from_int_vector_background([i32::MIN,123,i32::MAX],mat()).unwrap();
 d.set_double_voxel([-17,2,3],[9007199254740996.],true).unwrap();
 d.set_double_voxel([-18,2,3],[1e-101],false).unwrap();
 d.insert_double_tile([8;3],8,[-1e-200],true).unwrap();
 v.set_double_voxel([-17,2,3],[9007199254740996.,-std::f64::consts::PI,1e-100],true).unwrap();
 v.insert_double_tile([8;3],8,[1e-100,1e100,-0.],false).unwrap();
 i.set_int_vector_voxel([-17,2,3],[i32::MAX,i32::MIN,16777217],true).unwrap();
 i.insert_int_vector_tile([4096;3],4096,[16777217,2,-3],true).unwrap();
 for enc in [SparseEncoding::Raw,SparseEncoding::Zip,SparseEncoding::Active,SparseEncoding::ZipActive]{
  let b=write_sparse_archive(&[SparseArchiveGrid::Double("d",&d),SparseArchiveGrid::Vec3d("v",&v),SparseArchiveGrid::Vec3i("i",&i)],enc).unwrap();
  let rd=read_sparse_f64::<1>(&b,"d").unwrap();let rv=read_sparse_f64::<3>(&b,"v").unwrap();let ri=read_sparse_vec3i(&b,"i").unwrap();
  for p in [[-17,2,3],[-18,2,3],[9;3],[4097;3],[0;3]]{
   let (a,on)=d.sample(p);let (x,xx)=rd.sample(p);assert_eq!((a.map(f64::to_bits),on),(x.map(f64::to_bits),xx));
   let (a,on)=v.sample(p);let (x,xx)=rv.sample(p);assert_eq!((a.map(f64::to_bits),on),(x.map(f64::to_bits),xx));
   assert_eq!(ri.sample(p),i.sample(p));
  }
  assert!(rd.affine_stream_view(SparseStreamBudget{max_tiles:1,max_leaf_blocks:1,max_source_bytes:1}).is_err());
  assert_eq!(rd.index_to_world,mat());assert_eq!(rv.index_to_world,mat());assert_eq!(ri.index_to_world,mat());
 }
}
#[test]
fn double_half_validates_quantization_and_width(){
 let mut d=SparseGrid::from_double_background([0.33333],mat()).unwrap();
 let mut v=SparseGrid::from_double_background([0.33333,-0.2,0.125],mat()).unwrap();
 d.set_double_voxel([1,2,3],[4.1273],true).unwrap();
 d.set_double_voxel([2,2,3],[-0.000000091],false).unwrap();
 d.insert_double_tile([4096;3],4096,[9007199254740996.],true).unwrap();
 v.set_double_voxel([1,2,3],[4.1273,0.33333,-0.000000091],true).unwrap();
 let b=write_sparse_archive(&[SparseArchiveGrid::DoubleHalf("d",&d),SparseArchiveGrid::Vec3dHalf("v",&v)],SparseEncoding::Raw).unwrap();
 let d2=read_sparse_f64::<1>(&b,"d").unwrap();let v2=read_sparse_f64::<3>(&b,"v").unwrap();
 assert_eq!(d2.sample([1,2,3]),([4.12890625],true));
 assert_eq!(d2.sample([2,2,3]),([-1.1920928955078125e-7],false));
 assert_eq!(d2.sample([4097;3]),([9007199254740996.],true));
 assert_eq!(v2.sample([1,2,3]),([4.12890625,0.333251953125,-1.1920928955078125e-7],true));
 v.set_double_voxel([1,2,3],[9007199254740996.,0.,0.],true).unwrap();
 assert!(write_sparse_archive(&[SparseArchiveGrid::Vec3dHalf("v",&v)],SparseEncoding::Raw).is_err());
}
