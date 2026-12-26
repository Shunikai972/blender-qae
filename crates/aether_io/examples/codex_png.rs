#![forbid(unsafe_code)]
use aether_io::image_codecs::*;
fn main(){
 let data=Image16{width:13,height:9,has_alpha:false,rgba:(0..13*9*4).map(|k|if k%4==3{65535}else{(k*12347) as u16}).collect()};
 let path=std::env::args().nth(1).unwrap();
 let bytes=encode_png16(&data,true).unwrap();
 assert_eq!(decode_png16(&bytes).unwrap(),data);
 let path=std::path::PathBuf::from(path);
 std::fs::write(&path,bytes).unwrap();
 let rgb=Image8::new(13,9,false,data.rgba.iter().map(|v|(v>>8) as u8).collect()).unwrap();
 for zip in [false,true]{
     let encoded=encode_tiff(&rgb,zip).unwrap();
     assert_eq!(decode_tiff(&encoded).unwrap(),rgb);
     std::fs::write(path.with_file_name(if zip{"zip.tif"}else{"raw.tif"}),encoded).unwrap();
 }
 let lzw=path.with_file_name("lzw.tif");
 if lzw.exists(){
     let image=decode_tiff(&std::fs::read(lzw).unwrap()).unwrap();
     assert_eq!(image.rgba,rgb.rgba);
 }
 let raw=b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\nEXPOSURE=2.5\nEXPOSURE=0.5\nGAMMA=2.2\n\n-Y 1 +X 1\n\x80\x40\x20\x81";
 let (image,meta)=decode_hdr_with_metadata(raw).unwrap();
 assert_eq!(meta,HdrMetadata{exposure:1.25,gamma:Some(2.2)});
 assert_eq!(image.rgb[0],[1.,0.5,0.25]);
}
