use aether_io::blosc_decompress;
use std::path::Path;
fn expected(pattern:&str,n:usize)->Vec<u8>{
    match pattern{
        "regular"=>(0..n).map(|i|((i/4)%131) as u8).collect(),
        "planes"=>(0..n/4).flat_map(|i|(0x7f000000u32|(i as u32%131)).to_le_bytes()).collect(),
        "zeros"=>vec![0;n],
        "value"=>[0x7f,0x12,0,0x19].repeat(n/4),
        "memcpy"=>(0..n).map(|i|(((i*73+19)^((i>>3)*151))&255) as u8).collect(),
        "official"=>(0..n/4).flat_map(|i|(i as i32).to_le_bytes()).collect(),
        _=>panic!("unknown fixture"),
    }
}
#[test]
fn authentic_blosc_extended_chunks(){
    let root=Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures_codex_w2_volumes/blosc2");
    let mut count=0;
    for entry in std::fs::read_dir(root).unwrap(){
        let path=entry.unwrap().path();if path.extension().and_then(|x|x.to_str())!=Some("bin"){continue}
        let b=std::fs::read(&path).unwrap();let n=u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize;
        let name=path.file_stem().unwrap().to_str().unwrap();
        let p=if name.contains("_official_"){"official"}else{name.split('_').next_back().unwrap()};
        let decoded=blosc_decompress(&b,n).unwrap_or_else(|e|panic!("{name}: {e}"));
        assert!(decoded==expected(p,n),"{name} contents");
        assert!(blosc_decompress(&b,n-1).is_err());assert!(blosc_decompress(&b[..b.len()-1],n).is_err());count+=1;
    }
    assert!(count>=22,"authentic chunks {count}");
}
