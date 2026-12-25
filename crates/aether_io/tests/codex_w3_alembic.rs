use aether_io::{AbcPointsSample,alembic_seq::{inspect_ogawa,OgawaTimeSelect},ogawa_scene::{OgawaSampling,OgawaStream,export_ogawa_stream_timed}};
#[test]
fn explicit_acyclic_and_cyclic_clocks_and_invalid_schedules(){
 let p:Vec<_>=(0..4).map(|i|AbcPointsSample{positions:vec![[i as f64,0.,0.]],ids:vec![1]}).collect();
 for (s,expected) in [
  (OgawaSampling::Acyclic{times:&[-0.5,-0.25,0.5,2.]},[-0.5,-0.25,0.5,2.]),
  (OgawaSampling::Cyclic{first_cycle:&[-0.5,-0.25],period:1.},[-0.5,-0.25,0.5,0.75]),
 ]{
   let b=export_ogawa_stream_timed("P",OgawaStream::Points(&p),24.,s).unwrap();
   let index=inspect_ogawa(&b).unwrap();
   let c=&index.clocks[1];assert_eq!((0..4).map(|i|c.seconds(i).unwrap()).collect::<Vec<_>>(),expected);
 }
 for s in [OgawaSampling::Acyclic{times:&[1.,2.,3.]},OgawaSampling::Acyclic{times:&[1.,1.,2.,3.]},OgawaSampling::Cyclic{first_cycle:&[0.,2.],period:1.}]{assert!(export_ogawa_stream_timed("P",OgawaStream::Points(&p),24.,s).is_err());}
}
#[test]
fn actual_alembic_translation_inheritance(){
 let path=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../upstream/blender/tests/files/alembic/T52022-inheritance.abc");
 let b=std::fs::read(path).unwrap();let ix=inspect_ogawa(&b).unwrap();
 let p=ix.objects.iter().find(|o|o.path=="/locator1/locator2").unwrap();
 let f=p.xform_sample(0).unwrap().unwrap();assert_eq!(f.operations,[0x10]);assert!(!f.inherits_parent);// The fixture stores 1.9999999552965164 in f64; Blender displays/imports this as f32 2.0.
 assert_eq!(&f.local_abc[12..15],&[0.,1.9999999552965164,0.]);
 let w=ix.world_xform_at("/locator1/locator2/locatorShape2",1./24.,OgawaTimeSelect::Nearest).unwrap();assert_eq!(&w[12..15],&f.local_abc[12..15]);
 assert!(ix.world_xform_at("/NoSuchObject",1.,OgawaTimeSelect::Floor).is_err());
}

#[test]
fn actual_matrix_rotation_constant_ops_logical_counts(){
 let path=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../upstream/blender/tests/files/alembic/cube-rotating1.abc");
 let b=std::fs::read(path).unwrap();let ix=inspect_ogawa(&b).unwrap();
 let p=ix.objects.iter().find(|o|o.path=="/Cube").unwrap();
 let ops=p.properties.get("/.xform/.ops").unwrap();assert_eq!(ops.count,10);assert_eq!(ops.clock,0);assert_eq!(ix.clocks[0].max_samples,1);
 let mut worlds=vec![];
 for i in 0..10{
  let sample=p.xform_sample(i).unwrap().unwrap();let w=ix.world_xform_at("/Cube",(i+1) as f64/24.,OgawaTimeSelect::Nearest).unwrap();
  assert_eq!(sample.operations,[0x30]);assert_eq!(w,sample.local_abc);worlds.push(w);
 }
 assert_ne!(worlds[0],worlds[9]);
}
