#![forbid(unsafe_code)]
use aether_geometry::{Face,Mesh};
use aether_math::Vec3;
use aether_physics::{ClothSimulation,implicit::{Step,pressure,blender_laws::{BlenderMaterial,BlenderSprings,signed_panel_volume}}};
use serde::Deserialize;
use std::io::Read;
#[derive(Deserialize)]
struct Rest{
 verts:Vec<[f64;3]>,faces:Vec<Vec<u32>>,tris:Vec<[u32;3]>,edges:Vec<[u32;2]>,
 tension:f64,compression:f64,shear:f64,bend:f64,tension_d:f64,compression_d:f64,shear_d:f64,bend_d:f64,
 mass:f64,quality:u32,air:f64,time_scale:f64,
}
fn faces(a:&[Vec<u32>])->Vec<Face>{a.iter().map(|vertices|Face{vertices:vertices.clone(),material_index:0,smooth:false}).collect()}
fn main(){
 let mut raw=String::new();std::io::stdin().read_to_string(&mut raw).unwrap();let r:Rest=serde_json::from_str(&raw).unwrap();
 let mut mesh=Mesh::new("input",r.verts.clone(),faces(&r.faces));mesh.edges=r.edges;
 let mut tri=Mesh::new("pressure surface",r.verts.clone(),faces(&r.tris.iter().map(|t|t.to_vec()).collect::<Vec<_>>()));
 let initial=tri.signed_volume();
 let laws=BlenderMaterial{tension:r.tension,compression:r.compression,shear:r.shear,bend:r.bend,tension_damping:r.tension_d,compression_damping:r.compression_d,shear_damping:r.shear_d,bend_damping:r.bend_d};
 let model=BlenderSprings::from_mesh(&mesh,laws).unwrap();
 for reference_cg in [true,false]{for p in [0_f64,3.,-3.]{
    let mut s=ClothSimulation::from_mesh(mesh.clone(),[],0.);
    s.gravity=if p==0. {[0.,0.,-0.00981]} else {[0.;3]};
    let mut v=vec![Vec3::ZERO;s.mesh.vertices.len()];
    let step=Step{dt:r.time_scale/f64::from(r.quality),mass:r.mass,drag:r.air*0.01,thickness:0.,max_iterations:100};
    let mut frames=Vec::new();
    for frame in 1..=6{
        if frame>1 {for _ in 0..r.quality {
            tri.vertices.clone_from(&s.mesh.vertices);let ratio=initial/tri.signed_volume();
            let common=p+(ratio-1.).min(p.abs()+200.);
            let f=pressure(&tri,common,0.,ratio,Vec3::ZERO,Vec3::ZERO,None).unwrap();
            if reference_cg {model.step(step,&mut s,&mut v,&f)} else {model.step_with_solver(step,&mut s,&mut v,&f,false)}.unwrap();
        }}
        frames.push(s.mesh.vertices.clone());
    }
    let native_volume:Vec<_>=frames.iter().map(|v|signed_panel_volume(v,&s.mesh.faces).ok()).collect();
    println!("{}",serde_json::json!({"frames":frames,"native_volume":native_volume}));
 }}
}
