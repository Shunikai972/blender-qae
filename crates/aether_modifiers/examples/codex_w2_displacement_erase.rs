#![forbid(unsafe_code)]
use aether_geometry::Mesh;
use aether_modifiers::multires_w2::MultiresControl;
fn main(){let mut first=true;print!("{{");for(name,alpha)in [("full",1f64),("half",0.5)]{
 let mut m=MultiresControl::new(Mesh::create_box("b",[0.2;3])).unwrap();m.add_level().unwrap();let rest=m.evaluate_surface(1).unwrap();let mut edit=rest.clone();for p in &mut edit.vertices{p[2]+=0.03}
 m.replace_surface_level(1,&edit,1e-10).unwrap();let before=m.evaluate_surface(1).unwrap();m.erase_surface_detail(1,&vec![1.;before.vertices.len()],alpha*alpha,1e-10).unwrap();let after=m.evaluate_surface(1).unwrap();
 if !first{print!(",")}first=false;print!("\"{name}\":{{\"rest\":{:?},\"before\":{:?},\"after\":{:?}}}",rest.vertices,before.vertices,after.vertices);
 }println!("}}");
}