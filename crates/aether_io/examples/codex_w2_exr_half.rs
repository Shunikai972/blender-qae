use aether_io::exr::{export_exr_rgba_f16,export_exr_rgba_f16_ordered,import_exr_rgba_f16,import_exr_rgba_f16_ordered,ScanlineOrder};
use serde_json::{json,Value};
use std::path::Path;
fn main(){
 let d=std::env::args().nth(1).unwrap();let d=Path::new(&d);
 let src:Value=serde_json::from_slice(&std::fs::read(d.join("reference.json")).unwrap()).unwrap();
 let flat:Vec<f32>=serde_json::from_value(src["samples"].clone()).unwrap();
 let(w,h)=(48u32,19u32);let bottom=flat.chunks_exact(4).map(|p|<[f32;4]>::try_from(p).unwrap()).collect::<Vec<_>>();
 let top=bottom.chunks_exact(w as usize).rev().flatten().copied().collect::<Vec<_>>();
 let bot_file=export_exr_rgba_f16_ordered(w,h,&bottom,ScanlineOrder::BottomUp).unwrap();
 let top_file=export_exr_rgba_f16(w,h,&top).unwrap();
 let explicit_top=export_exr_rgba_f16_ordered(w,h,&top,ScanlineOrder::TopDown).unwrap();
 std::fs::write(d.join("rs_bottom.exr"),&bot_file).unwrap();std::fs::write(d.join("rs_top.exr"),&top_file).unwrap();
 let (_,_,p)=import_exr_rgba_f16_ordered(&bot_file,ScanlineOrder::TopDown).unwrap();
 let mut out=json!({"same_authored_files":bot_file==top_file&&top_file==explicit_top,"native_top":p});
 for codec in ["NONE","RLE","ZIPS","ZIP","PIZ","PIZ_actual"]{
   let b=std::fs::read(d.join(format!("{codec}.exr"))).unwrap();
   match import_exr_rgba_f16(&b){Ok((w,h,p))=>{out[codec]=json!({"width":w,"height":h,"pixels":p});},Err(e)=>{out[codec]=json!({"error":e.to_string()});}}
 }
 println!("{out}");
}
