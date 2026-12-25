use aether_io::vdb_dense::manta_cache::*;
#[test]
fn manta_uni_typed_records_and_gzip_integrity(){
 let h=UniHeader{resolution:[2,2,2],info:vec![0;252],timestamp:12345};
 let p=UniHeader{resolution:[16,16,16],info:vec![0;256],timestamp:65789};
 let records=[
   MantaUni::Grid{header:h.clone(),grid_type:1,values:UniGridValues::Int(vec![0,16_777_217,-1,i32::MIN,9,10,11,12])},
   MantaUni::Grid{header:h.clone(),grid_type:2,values:UniGridValues::Scalar(vec![-0.,1.5,2.,-3.,4.,5.,6.,7.])},
   MantaUni::Grid{header:h,grid_type:12,values:UniGridValues::Vec3(vec![[3.,4.,-5.];8])},
   MantaUni::Particles{header:p.clone(),particles:vec![UniParticle{position:[4.,2.,-1.],flags:i32::MAX},UniParticle{position:[2.,1.5,0.],flags:1}]},
   MantaUni::ParticleAttribute{header:p.clone(),values:UniParticleValues::Vec3(vec![[3.,4.,5.]])},
   MantaUni::ParticleAttribute{header:p,values:UniParticleValues::Words(vec![0xffff_ffff,0x7fc0_0000,123])}
 ];
 for r in records{let b=write_manta_uni(&r).unwrap();assert_eq!(read_manta_uni(&b).unwrap(),r);for i in [0,5,10,b.len()-1]{assert!(read_manta_uni(&b[..i]).is_err());}let mut b=b;let i=b.len()-8;b[i]^=7;assert!(read_manta_uni(&b).is_err());}
}
