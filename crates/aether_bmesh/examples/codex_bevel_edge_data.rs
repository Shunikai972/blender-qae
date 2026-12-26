#![forbid(unsafe_code)]
use aether_bmesh::bevel::{bevel_mesh,bevel_mesh_with_edge_data,BevelParams,BevelEdgeDataOptions};
use aether_geometry::{Mesh,AttributeValues,CustomAttribute};
fn pair(m:&Mesh,e:[u32;2],p:[f64;3],q:[f64;3])->bool{
 let a=m.vertices[e[0] as usize];let b=m.vertices[e[1] as usize];(a==p&&b==q)||(a==q&&b==p)
}
fn main(){
 for selected in ["all","single","corner","loop"] {
  for seg in [1,2,3] {
   for (mark_seam,mark_sharp) in [(false,false),(true,false),(false,true),(true,true)]{
    let mut m=Mesh::create_box("cube",[2.;3]);
    let seam:Vec<_>=m.edges.iter().map(|&e|pair(&m,e,[-1.,-1.,-1.],[-1.,-1.,1.])||pair(&m,e,[-1.,-1.,-1.],[-1.,1.,-1.])||pair(&m,e,[1.,1.,-1.],[1.,1.,1.])).collect();
    let sharp:Vec<_>=m.edges.iter().map(|&e|pair(&m,e,[-1.,-1.,-1.],[1.,-1.,-1.])||pair(&m,e,[-1.,-1.,-1.],[-1.,1.,-1.])).collect();
    m.custom_attributes.push(CustomAttribute{name:"uv_seam".into(),domain:"EDGE".into(),values:AttributeValues::Bool(seam)});
    m.custom_attributes.push(CustomAttribute{name:"sharp_edge".into(),domain:"EDGE".into(),values:AttributeValues::Bool(sharp)});
    for f in &mut m.faces{f.smooth=true;}
    let edges:Vec<_>=m.edges.iter().filter(|&&e|match selected{
        "all"=>true,
        "single"=>pair(&m,e,[-1.,-1.,-1.],[-1.,-1.,1.]),
        "corner"=>e.iter().any(|&i|m.vertices[i as usize]==[-1.;3]),
        "loop"=>e.iter().all(|&i|m.vertices[i as usize][2]==-1.),_=>false}).copied().collect();
    let params=BevelParams{offset:0.2_f64,segments:seg,..Default::default()};
    let out=if !mark_seam&&!mark_sharp{
        bevel_mesh(&m,&edges,&[],params).unwrap()
    }else{
        bevel_mesh_with_edge_data(&m,&edges,&[],params,BevelEdgeDataOptions{mark_seam,mark_sharp}).unwrap()
    };
    let flags=|name:&str| {
        let attr=out.custom_attributes.iter().find(|a|a.name==name).unwrap();
        let AttributeValues::Bool(v)=&attr.values else{panic!("wrong flag layer type")};
        assert_eq!(v.len(),out.edges.len());
        out.edges.iter().zip(v).filter_map(|(&e,&b)|b.then_some(e)).collect::<Vec<_>>()
    };
    let faces:Vec<_>=out.faces.iter().map(|f|&f.vertices).collect();
    println!("{{\"selected\":\"{selected}\",\"seg\":{seg},\"mark_seam\":{mark_seam},\"mark_sharp\":{mark_sharp},\"verts\":{:?},\"faces\":{:?},\"seam\":{:?},\"sharp\":{:?}}}",out.vertices,faces,flags("uv_seam"),flags("sharp_edge"));
   }
  }
 }
}
