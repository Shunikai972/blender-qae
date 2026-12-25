#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face,UvLayer,AttributeValues,CustomAttribute};
use aether_bmesh::modal_w2::{loop_cut,knife_plane,vertex_slide};
use std::collections::BTreeMap;
fn grid()->Mesh{let mut p=vec![];for y in 0..=2{for x in 0..=3{p.push([x as f64,y as f64,0.])}}
    let mut fs=vec![];for y in 0..2{for x in 0..3{let i=y*4+x;fs.push(Face{vertices:vec![i,i+1,i+5,i+4],smooth:false,material_index:0})}}
    let mut m=Mesh::new("grid",p,fs);m.uv_layers.push(UvLayer{name:"UV".into(),face_corner_uvs:m.faces.iter().map(|f|f.vertices.iter().map(|&i|[m.vertices[i as usize][0]as f32,m.vertices[i as usize][1]as f32]).collect()).collect()});
    m.custom_attributes.push(CustomAttribute{name:"point".into(),domain:"POINT".into(),values:AttributeValues::Float(m.vertices.iter().map(|p|p[0]as f32).collect())});m
}
fn write(name:&str,m:&Mesh){let uv=m.uv_layers.first().map(|x|x.face_corner_uvs.clone()).unwrap_or_default();
    let vals=m.custom_attributes.iter().find(|x|x.name=="point").and_then(|a|match &a.values{AttributeValues::Float(v)=>Some(v.clone()),_=>None}).unwrap_or_default();
    println!("\"{name}\":{{\"p\":{:?},\"f\":{:?},\"e\":{:?},\"uv\":{:?},\"point\":{:?}}}",m.vertices,m.faces.iter().map(|f|&f.vertices).collect::<Vec<_>>(),m.edges,uv,vals);}
fn main(){let m=grid();let cut=loop_cut(&m,[1,5],&[1./3.,2./3.]).unwrap();let knife=knife_plane(&m,[0.47,0.,0.],[1.,0.,0.],1e-8).unwrap();
    let slide=vertex_slide(&m,&BTreeMap::from([(5,[None,Some(6)])]),0.25,true).unwrap();
    print!("{{");write("loopcut",&cut.mesh);print!(",");write("knife",&knife.mesh);print!(",");write("slide",&slide);println!("}}");
}