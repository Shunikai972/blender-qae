#![forbid(unsafe_code)]
use aether_io::{parse_vdb_header,ogawa_scene::{export_ogawa_stream,CurveBasis,OgawaStream},import_alembic_ogawa_sequences,AbcCurveSample,vdb_dense::*};
fn matrix()->[[f64;4];4]{[[1.,0.25,0.,0.],[-0.5,2.,0.,0.],[0.,0.,1.,0.],[2.,-3.,4.,1.]]}
#[test]
fn sparse_semantics_all_compressions(){
 let mut g=SparseGrid::from_background([0.125],matrix()).unwrap();
 let p=[i32::MIN+1,i32::MAX,-12345];g.set_voxel(p,[-1.5],false).unwrap();
 let q=[2,-3,4];g.set_voxel(q,[0.125],true).unwrap();
 for (s,k) in [(8,16),(128,256),(4096,4096)]{g.insert_tile([k;3],s,[k as f32],s==8).unwrap();}
 assert!(g.set_voxel([17;3],[1.],true).is_err());assert!(g.insert_tile([0;3],4096,[0.],false).is_err());
 for enc in [SparseEncoding::Raw,SparseEncoding::Zip,SparseEncoding::Active,SparseEncoding::ZipActive]{
    let b=write_sparse_archive(&[SparseArchiveGrid::Float("rho",&g)],enc).unwrap();
    let r=read_sparse_grid::<1>(&b,"rho").unwrap();assert_eq!(r.index_to_world,matrix());assert_eq!(r.leaf_count(),2);
    for c in [p,q,[0;3],[17;3],[300;3],[4500;3]]{assert_eq!(r.sample(c),g.sample(c));}
 }
}
#[test]
fn descriptors_truncation_and_invalid_input(){
 let mut g=SparseGrid::from_background([1.,0.,2.],matrix()).unwrap();
 g.set_voxel([2;3],[1.;3],true).unwrap();
 let data=write_sparse_archive(&[SparseArchiveGrid::Vec3s("flow",&g)],SparseEncoding::Active).unwrap();
 let desc=&parse_vdb_header(&data).unwrap().grids[0];
 for end in [0,8,19,21,56,desc.grid_pos as usize-1,data.len()-1] {assert!(parse_vdb_header(&data[..end]).is_err());assert!(read_sparse_grid::<3>(&data[..end],"flow").is_none());}
 let mut corrupt=data.clone();let off=desc.grid_pos as usize-24;corrupt[off..off+8].copy_from_slice(&u64::MAX.to_le_bytes());assert!(parse_vdb_header(&corrupt).is_err());
 assert!(g.set_voxel([0;3],[f32::NAN;3],true).is_err());assert!(g.insert_tile([1;3],8,[0.;3],true).is_err());assert!(SparseGrid::<1>::from_background([0.],[[0.;4];4]).is_err());
}
#[test]
fn rational_knots_cyclic_bezier_and_repeated_samples(){
 let s=AbcCurveSample{positions:vec![[0.;3],[1.,2.,3.],[2.,1.,3.],[3.,1.,2.]],n_vertices:vec![4],orders:vec![3],weights:vec![1.,0.25,2.,1.],knots:vec![0.,0.,0.,0.5,1.,1.,1.]};
 let samples=[s.clone(),s.clone(),s.clone()];let enc=export_ogawa_stream("Arc",OgawaStream::Curves{samples:&samples,basis:CurveBasis::Nurbs,cyclic:false},30.,-6).unwrap();
 let dec=import_alembic_ogawa_sequences(&enc).unwrap();let c=&dec.curves[0];assert_eq!(c.samples.len(),3);
 assert_eq!(c.basis_and_type,vec![Some([2,0,2,2]);3]);for x in &c.samples{assert_eq!(x.positions,s.positions);assert_eq!(x.knots,s.knots);assert_eq!(x.orders,s.orders);assert_eq!(x.weights,s.weights);}
 let mut invalid=s;invalid.knots.swap(0,6);assert!(export_ogawa_stream("Arc",OgawaStream::Curves{samples:&[invalid],basis:CurveBasis::Nurbs,cyclic:false},24.,1).is_err());
}

#[test]
fn numeric_geomparams_exact_with_indices_and_corner_winding(){
 use aether_io::alembic_seq::{inspect_ogawa,OgawaValues};
 use aether_geometry::{Mesh,Face,CustomAttribute,AttributeValues,UvLayer};
 let mut m=Mesh::new("Patch",vec![[0.,0.,0.],[1.,0.,0.],[1.,1.,0.],[0.,1.,0.]],vec![
 Face{vertices:vec![0,1,2],smooth:false,material_index:0},Face{vertices:vec![0,2,3],smooth:false,material_index:0}]);
 m.uv_layers.push(UvLayer{name:"UVMap".into(),face_corner_uvs:vec![vec![[0.,0.],[1.,0.],[1.,1.]],vec![[0.25,0.5],[1.,1.],[0.,1.]]]});
 m.custom_attributes.extend([
 CustomAttribute{name:"groups".into(),domain:"POINT".into(),values:AttributeValues::Int(vec![24,16777217,-7,42])},
 CustomAttribute{name:"selected".into(),domain:"CORNER".into(),values:AttributeValues::Bool(vec![true,false,false,false,true,true])},
 CustomAttribute{name:"flow".into(),domain:"POINT".into(),values:AttributeValues::Vec3(vec![[1.,2.,3.];4])}]);
 let bytes=aether_io::ogawa_scene::export_ogawa_scene(&[("Patch",&[m])],24.,1).unwrap();
 let ix=inspect_ogawa(&bytes).unwrap();let mesh=ix.objects.iter().find(|o|o.path=="/Patch/PatchShape").unwrap();
 let f=|name:&str|mesh.geom_param(&format!("/.geom/.arbGeomParams/{name}"),0).unwrap().unwrap();
 assert_eq!(f("groups").values,OgawaValues::I32(vec![24,16777217,-7,42]));
 let b=f("selected");assert!(b.metadata.contains("geoScope=fvr"));assert_eq!(b.values,OgawaValues::Bool(vec![false,false,true,true,true,false]));
 assert_eq!(f("flow").values,OgawaValues::F32([1.,3.,-2.].repeat(4)));
 let uv=mesh.geom_param("/.geom/uv",0).unwrap().unwrap();assert_eq!(uv.extent,2);assert_eq!(uv.indices,Some((0..6).collect()));assert_eq!(uv.values,OgawaValues::F32(vec![1.,1.,1.,0.,0.,0.,0.,1.,1.,1.,0.25,0.5]));
}
#[test]
fn bounded_empty_geometry_is_a_real_animated_sample(){
 use aether_geometry::{Mesh,Face};
 let m=Mesh::new("one",vec![[0.;3],[1.,0.,0.],[0.,2.,0.]],vec![Face{vertices:vec![0,1,2],smooth:false,material_index:0}]);
 let e=Mesh::new("empty",vec![],vec![]);let seq=[m.clone(),e,m];
 let b=aether_io::ogawa_scene::export_ogawa_scene(&[("Animated",&seq)],25.,-10).unwrap();
 let x=import_alembic_ogawa_sequences(&b).unwrap();
 assert_eq!(x.meshes[0].frames.iter().map(|m|m.faces.len()).collect::<Vec<_>>(),[1,0,1]);
 assert_eq!(x.meshes[0].frames.iter().map(|m|m.vertices.len()).collect::<Vec<_>>(),[3,0,3]);
 let idx=aether_io::alembic_seq::inspect_ogawa(&b).unwrap();assert!((idx.clocks[1].seconds(2).unwrap()+8./25.).abs()<1e-12);
 let mut trunc=b.clone();trunc.truncate(trunc.len()-1);assert!(aether_io::alembic_seq::inspect_ogawa(&trunc).is_err());
}
