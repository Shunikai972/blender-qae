#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face};
use aether_modifiers::{multires_w2::{MultiresControl,StackEntry,evaluate_stack_checked},ModifierSpec,cage_w2::{bind_triangle_surface,deform_triangle_surface}};
fn main(){
 let cube=Mesh::create_box("b",[2.;3]);let mut m=MultiresControl::new(cube.clone()).unwrap();let mut pos=vec![];
 for _ in 0..2{m.add_level().unwrap();let e=m.evaluate_surface(m.levels()).unwrap();pos.push(e.vertices)}
 let mut edited=m.evaluate_surface(1).unwrap();let i=(0..edited.vertices.len()).max_by(|&a,&b|edited.vertices[a][2].total_cmp(&edited.vertices[b][2])).unwrap();edited.vertices[i][2]+=0.08;
 m.replace_surface_level(1,&edited,1e-10).unwrap();let reshaped=m.evaluate_surface(1).unwrap();
 let stack=[StackEntry{name:"Array".into(),enabled:true,spec:ModifierSpec::Array{count:2,use_relative_offset:false,relative_offset:[1.,0.,0.],use_constant_offset:true,constant_offset:[3.,0.,0.],use_merge_vertices:false,merge_threshold:1e-6}},
 StackEntry{name:"Skip".into(),enabled:false,spec:ModifierSpec::Subsurf{levels:1}},
 StackEntry{name:"Smooth".into(),enabled:true,spec:ModifierSpec::Smooth{factor:0.2,iterations:2,use_axis:[true;3]}}];
 let (out,stats)=evaluate_stack_checked(&cube,&stack).unwrap();
 let target=Mesh::new("surf", vec![[-2.,-2.,0.],[2.,-2.,0.],[2.,2.,0.],[-2.,2.,0.]],vec![Face{vertices:vec![0,1,2,3],material_index:0,smooth:true}]);
 let m=Mesh::new("tri",vec![[0.4,-0.5,0.2],[-0.8,0.9,0.4],[0.8,0.7,0.3]],vec![Face{vertices:vec![0,1,2],smooth:true,material_index:0}]);
 let b=bind_triangle_surface(&m,&target).unwrap();let mut moved=target.clone();for p in &mut moved.vertices{*p=[p[0]+0.3,p[1]-0.45,p[2]+0.8]}
 let e=deform_triangle_surface(&m,&moved,&b,1.).unwrap();
 println!("{{\"levels\":{:?},\"stack\":{:?},\"stack_identity\":{:?},\"surface\":{:?},\"reshape\":{:?}}}",pos,out.vertices,stats.iter().map(|s|s.source_identity_preserved).collect::<Vec<_>>(),e.vertices,reshaped.vertices);
}