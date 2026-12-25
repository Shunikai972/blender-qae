#![forbid(unsafe_code)]
use aether_dna::BlendFile;
fn main(){
 let args:Vec<_>=std::env::args().skip(1).collect();let p=std::path::Path::new(&args[0]);
 if args.get(1).map(String::as_str)==Some("--negative"){
    let data=std::fs::read(p).unwrap();assert!(data.starts_with(&[0x1f,0x8b]));
    let mut broken=data;let n=broken.len();broken[n-8]^=0x40;
    assert!(BlendFile::from_bytes(&broken).is_err());println!("REJECTED_CRC");return;
 }
 let b=BlendFile::open(p).unwrap();let meshes=b.extract_meshes();
 let rows=meshes.iter().map(|m|{
    let Some(s)=&m.mesh else{return format!("{{\"error\":{:?},\"name\":{:?}}}",m.storage_source,m.name)};
    let faces=s.faces.iter().map(|f|format!("{{\"vertices\":{:?},\"smooth\":{},\"material\":{}}}",f.vertices,f.smooth,f.material_index)).collect::<Vec<_>>().join(",");
    format!("{{\"name\":{:?},\"vertices\":{:?},\"faces\":[{}],\"edges\":{:?},\"storage\":{:?}}}",m.name,s.vertices,faces,s.edges,m.storage_source)
 }).collect::<Vec<_>>().join(",");
 println!("{{\"version\":{},\"pointer_size\":{},\"little_endian\":{},\"compression\":{:?},\"meshes\":[{}]}}",b.header.file_version,b.header.pointer_size,b.header.little_endian,b.header.compressed,rows);
}
