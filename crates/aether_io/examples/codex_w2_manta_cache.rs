use aether_io::vdb_dense::manta_cache::*;
use std::{fs,path::Path};
fn main()->Result<(),Box<dyn std::error::Error>>{
 let dir=std::env::args().nth(1).ok_or("directory")?;let d=Path::new(&dir);
 let target=d.join("manta_roundtrip");fs::create_dir(&target)?;
 let mut n=0;
 for family in ["liquid","gas"]{
    let source=d.join(format!("{family}_cache/data"));
    for entry in fs::read_dir(source)?{
        let path=entry?.path();if path.extension().and_then(|x|x.to_str())!=Some("uni"){continue}
        let b=fs::read(&path)?;let record=read_manta_uni(&b).map_err(|e|format!("{path:?}: {e}"))?;let out=write_manta_uni(&record)?;
        assert_eq!(read_manta_uni(&out)?,record);
        let mut bad=b.clone();let last=bad.len()-8;bad[last]^=1;assert!(read_manta_uni(&bad).is_err());
        let name=format!("{family}_{}",path.file_name().unwrap().to_string_lossy());fs::write(target.join(name),out)?;n+=1
    }
 }
 println!("{n} UNI records");Ok(())
}
