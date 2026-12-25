#![forbid(unsafe_code)]
use aether_geometry::{quad_remesh,Face,Mesh,QuadOptions,VertexGroup,UvLayer,ShapeKey,AttributeValues,CustomAttribute};
use aether_geometry::quad_remesh::{quad_remesh_advanced,QuadTarget,cross_field};
fn f(vertices:Vec<u32>)->Face{Face{vertices,material_index:0,smooth:true}}
fn grid(n:u32)->Mesh{
    let mut p=vec![]; let mut faces=vec![];
    for j in 0..=n{for i in 0..=n{p.push([i as f64/n as f64,j as f64/n as f64,0.])}}
    for j in 0..n{for i in 0..n{let a=j*(n+1)+i;let b=a+n+1;faces.push(f(vec![a,a+1,b+1]));faces.push(f(vec![a,b+1,b]));}}
    Mesh::new("open",p,faces)
}
fn opt(n:usize)->QuadOptions{QuadOptions{target_faces:n,..Default::default()}}
#[test]fn reduce_open_preserves_boundary_and_orientation(){
    let m=grid(15);let r=quad_remesh(&m,opt(256)).unwrap();assert!(r.faces.len()<m.faces.len());assert!(r.faces.iter().all(|p|p.vertices.len()==4));assert!((r.surface_area()-1.).abs()<1e-8);
    assert!(r.face_normals.iter().all(|p|p[2]>0.999));assert_eq!(r.vertices.len()+r.faces.len(),r.edges.len()+1);
    for v in m.vertices.iter().filter(|v|[v[0],v[1]].iter().any(|&a|a==0.||a==1.)){assert!(r.vertices.contains(v))}
}
#[test]fn mirror_axes_weld_and_reflect(){
    let m=Mesh::create_box("b",[2.,1.,1.5]);let r=quad_remesh_advanced(&m,opt(96),QuadTarget::Faces(96),[true,true,true]).unwrap();
    assert_eq!(r.vertices.len()+r.faces.len(),r.edges.len()+2);assert!((r.signed_volume()-3.).abs()<1e-8);
    for v in &r.vertices{for a in 0..3{let mut p=*v;p[a]= -p[a];assert!(r.vertices.contains(&p));}}
}
#[test]fn interpolated_and_discrete_attributes_and_uv_seams(){
    let mut m=grid(1);m.vertex_groups.push(VertexGroup{name:"joint".into(),weights:vec![(1,1.),(3,1.)]});
    m.vertex_colors.insert("colour".into(),m.vertices.iter().map(|p|[p[0]as f32,p[1]as f32,0.,1.]).collect());
    m.shape_keys.push(ShapeKey{name:"lift".into(),value:0.25,offsets:m.vertices.iter().map(|p|[0.,0.,p[1]]).collect()});
    m.custom_attributes.push(CustomAttribute{name:"tag".into(),domain:"FACE".into(),values:AttributeValues::Int(vec![4,7])});
    for (n,offs)in [("seam",10.),("base",0.)]{m.uv_layers.push(UvLayer{name:n.into(),face_corner_uvs:m.faces.iter().enumerate().map(|(i,f)|f.vertices.iter().map(|&v|[m.vertices[v as usize][0]as f32+i as f32*offs,m.vertices[v as usize][1]as f32]).collect()).collect()})}
    let r=quad_remesh(&m,QuadOptions{iterations:0,..opt(54)}).unwrap();
    for(i,p)in r.vertices.iter().enumerate(){
        let w=r.vertex_groups[0].weights.iter().find(|(j,_)|*j as usize==i).map_or(0.,|i|i.1);
        assert!((w as f64-p[0]).abs()<1e-6);assert!((r.vertex_colors["colour"][i][1]as f64-p[1]).abs()<1e-6);
        assert!((r.shape_keys[0].offsets[i][2]-p[1]).abs()<1e-8);
    }
    let AttributeValues::Int(tags)=&r.custom_attributes[0].values else{panic!("wrong type")};
    for(i,f)in r.faces.iter().enumerate(){for(j,&v)in f.vertices.iter().enumerate(){let x=r.vertices[v as usize][0];let add=if tags[i]==4{0.}else{10.};
        assert!((r.uv_layers[0].face_corner_uvs[i][j][0]as f64-x-add).abs()<2e-6);}}
}
#[test]fn budgets_concavity_and_negative_cases(){
    let mut m=Mesh::new("concave",vec![[0.,0.,0.],[2.,0.,0.],[2.,1.,0.],[1.,1.,0.],[1.,2.,0.],[0.,2.,0.]],vec![f(vec![0,1,2,3,4,5])]);
    let r=quad_remesh(&m,opt(54)).unwrap();assert!((r.surface_area()-3.).abs()<1e-8);
    assert_eq!(QuadTarget::Ratio(5.5).faces(&m).unwrap(),5);
    assert!(QuadTarget::EdgeLength(-1.).faces(&m).unwrap_err().to_string().contains("invalid target"));
    m.uv_layers.push(UvLayer{name:"bad".into(),face_corner_uvs:vec![]});assert!(quad_remesh(&m,opt(20)).unwrap_err().to_string().contains("UV loop length"));
}
#[test]fn field_is_tangent_and_unit(){
    let m=grid(3);let fld=cross_field(&m,12).unwrap();for v in fld.directions{assert!(v[2].abs()<1e-12);assert!((v[0]*v[0]+v[1]*v[1]-1.).abs()<1e-12);}
}

#[test]
fn edge_tags_follow_nearest_midpoint_on_source_face() {
    let mut m=grid(1);
    let lookup:std::collections::BTreeMap<_,_>=m.edges.iter().enumerate().map(|(i,&[a,b])|((a.min(b),a.max(b)), i as i32+17)).collect();
    m.custom_attributes.push(CustomAttribute{name:"ridge".into(),domain:"EDGE".into(),values:AttributeValues::Int((0..m.edges.len()).map(|i|i as i32+17).collect())});
    let r=quad_remesh(&m,QuadOptions{iterations:0,..opt(54)}).unwrap();
    let AttributeValues::Int(tags)=&r.custom_attributes[0].values else{panic!("wrong type")};
    for (&[a,b],&val) in r.edges.iter().zip(tags){
        let mid=|p:&[[f64;3]],a:u32,b:u32|[(p[a as usize][0]+p[b as usize][0])*0.5,(p[a as usize][1]+p[b as usize][1])*0.5];
        let h=mid(&r.vertices,a,b);
        let fs:Vec<_>=if (h[0]-h[1]).abs()<1e-12{vec![0,1]}else if h[0]>h[1]{vec![0]}else{vec![1]};
        assert!(fs.iter().any(|&i|{let v=&m.faces[i].vertices;
            let ds:Vec<_>=(0..v.len()).map(|j|{let (a,b)=(v[j],v[(j+1)%v.len()]);let p=mid(&m.vertices,a,b);
                ((h[0]-p[0]).powi(2)+(h[1]-p[1]).powi(2),lookup[&(a.min(b),a.max(b))])}).collect();
            let min=ds.iter().map(|x|x.0).fold(f64::INFINITY,f64::min);ds.iter().any(|&(d,k)|k==val && (d-min).abs()<1e-12)}));
    }
}
