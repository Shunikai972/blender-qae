#![forbid(unsafe_code)]
use aether_bmesh::edit::grid_fill_rails;
use aether_geometry::Mesh;
fn main() {
    let mut mesh=Mesh::new("Unequal",vec![[0.,0.,0.],[2.,0.,0.],[0.,1.,0.],[1.,1.,0.],[2.,1.,0.]],vec![]);
    mesh.edges=vec![[0,1],[2,3],[3,4],[0,2],[1,4]];
    let (result,_)=grid_fill_rails(&mesh,&[[0,1]],&[[2,3],[3,4]],None,0,true).unwrap();
    let mut ids:Vec<_>=result.faces.into_iter().map(|f|f.vertices).collect();
    for row in &mut ids {row.sort();}
    ids.sort();
    println!("{ids:?}");
}
