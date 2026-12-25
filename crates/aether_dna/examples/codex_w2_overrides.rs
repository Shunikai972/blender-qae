use aether_dna::BlendFile;
use std::path::Path;
fn main(){
 let arg:Vec<_>=std::env::args().skip(1).collect();
 let mut bf=BlendFile::open(Path::new(&arg[0])).unwrap();
 if arg.get(1).map(String::as_str)==Some("--cycle"){
    let details=bf.extract_override_details().unwrap();
    let ov=bf.extract_library_overrides();
    assert_eq!(details.len(),1);assert_eq!(ov.len(),1);
    let st=bf.sdna.get_struct("IDOverrideLibrary").unwrap();
    let ob=bf.block_by_old_ptr[&ov[0].override_ptr];
    let x=bf.blocks[ob].data_offset+st.field_offset("properties").unwrap();
    assert_eq!(bf.header.pointer_size,8);assert!(bf.header.little_endian);
    let first=u64::from_le_bytes(bf.raw[x..x+8].try_into().unwrap());
    let p=&bf.blocks[bf.block_by_old_ptr[&first]];
    let at=p.data_offset+bf.sdna.get_struct("IDOverrideLibraryProperty").unwrap().field_offset("next").unwrap();
    bf.raw[at..at+8].copy_from_slice(&first.to_le_bytes());
    assert!(bf.extract_override_details().is_err());println!("REJECTED_CYCLE");return;
 }
 for l in bf.extract_libraries(){println!("LIB\t{}",l.filepath);}
 for a in bf.extract_override_details().unwrap(){
    let o=bf.extract_objects().into_iter().find(|o|o.old_ptr==a.old_ptr).unwrap();
    println!("ID\t{}\t{}\t{}\t{}",a.id_name,a.reference_name,a.old_ptr,a.reference_ptr);
    println!("TRANSFORM\t{}\t{}\t{}\t{}\t{}\t{}",o.transform.location[0],o.transform.location[1],o.transform.location[2],o.transform.scale[0],o.transform.scale[1],o.transform.scale[2]);
    for (name,_) in &o.modifiers{println!("MOD\t{}",name);}
    for p in a.properties{for o in p.operations{
        println!("OP\t{}\t{}\t{}\t{}\t{}\t{}",p.path,o.operation,o.reference_index,o.local_index,o.reference_name,o.local_name);
    }}
 }
}
