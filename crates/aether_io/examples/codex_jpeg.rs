#![forbid(unsafe_code)]
#[path="../src/codex_jpeg.rs"]
mod codec;
fn main(){
    let dir=std::path::PathBuf::from(std::env::args_os().nth(1).unwrap());
    for name in ["rust","blender"] {
        let path=dir.join(format!("{name}.jpg"));
        if name=="rust" {
            let rgb:Vec<_>=(0..23*19).map(|i|[(i%23*10) as u8,(i/23*12) as u8,(i%23*4+i/23*5) as u8]).collect();
            std::fs::write(&path,codec::encode(23,19,&rgb,92).unwrap()).unwrap();
        } else if !path.exists(){continue}
        let (w,h,p)=codec::decode(&std::fs::read(path).unwrap(),23*19).unwrap();
        assert_eq!((w,h),(23,19));
        std::fs::write(dir.join(format!("{name}.rgb")),p.as_flattened()).unwrap();
    }
}
