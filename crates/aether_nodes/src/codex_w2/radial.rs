//! Native radial mesh primitives and captured selection fields.
use super::{P,R,F3,U2,Primitive,mesh,empty,line,face,check,int,scalar,text};
use crate::{CatalogValue as V,ListElementKind as K};
use crate::fields::mesh_fields::Domain;
use aether_geometry::{Mesh,Face};

#[derive(Debug)]
struct FieldMask {domain:Domain,values:Vec<bool>}
struct Radial {base:Primitive,top:Option<FieldMask>,side:Option<FieldMask>,bottom:Option<FieldMask>}

pub(super) fn face_normal_vertices(m:&mut Mesh)->R<()>{
    // BKE true vertex normals: angle weighted face normals in float32.
    let p=m.vertices.iter().map(|&v|crate::w2_mesh_ops::v32(v)).collect::<R<Vec<_>>>()?;
    let dot=|a:F3,b:F3|a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
    let norm=|a:F3|{let s=dot(a,a);if s>1e-35&&s.is_finite(){let l=s.sqrt();a.map(|v|v/l)}else{[0.;3]}};
    let sub=|a:F3,b:F3|std::array::from_fn(|i|a[i]-b[i]);
    let mut acc=vec![[0.;3];p.len()];
    let mut has=vec![false;p.len()];
    // BKE normals_calc_faces uses Newell even on triangles and quads.
    // RNA polygon.normal uses face_normal_calc instead. Keep both paths:
    // their rounding differs when opposing coplanar faces cancel.
    for f in &m.faces {
        let vs = &f.vertices;
        let k = vs.len();
        let mut sum = [0.0f32; 3];
        let mut prev = p[vs[k-1] as usize];
        for &idx in vs {
            let cur = p[idx as usize];
            sum[0] += (prev[1] - cur[1]) * (prev[2] + cur[2]);
            sum[1] += (prev[2] - cur[2]) * (prev[0] + cur[0]);
            sum[2] += (prev[0] - cur[0]) * (prev[1] + cur[1]);
            prev = cur;
        }
        let length_sq = dot(sum, sum);
        let normal = if length_sq > 1e-35 && length_sq.is_finite() {
            let scale = length_sq.sqrt().recip();
            sum.map(|x| x * scale)
        } else {
            [0., 0., 1.]
        };
        for (c,&v) in vs.iter().enumerate(){
            let v=v as usize;has[v]=true;
            let a=norm(sub(p[vs[(c+k-1)%k]as usize],p[v]));
            let b=norm(sub(p[vs[(c+1)%k]as usize],p[v]));
            let d=dot(a,b).clamp(-1.,1.);
            let mag=d.abs();let x=if mag<1.{1.-(1.-mag)}else{1.};
            let t=(1.-x).sqrt()*(1.5707963267+x*(-0.213300989+x*(0.077980478+x*(-0.02164095))));
            let angle=if d<0.{std::f32::consts::PI-t}else{t};
            for j in 0..3{acc[v][j]+=normal[j]*angle;}
        }
    }
    m.vertex_normals=acc.into_iter().enumerate().map(|(i,x)|norm(if has[i]{x}else{p[i]}).map(f64::from)).collect();
    Ok(())
}
pub(super) fn sphere(p:&P,with_uv:bool)->R<Primitive>{
    let s=int(p,"Segments",32)?;
    let r=int(p,"Rings",16)?;
    let radius=scalar(p,"Radius",1.)?;
    if s<3||r<2{return empty("Sphere");}
    let (s,r)=(s as u64,r as u64);
    let verts=s.checked_mul(r-1).and_then(|v|v.checked_add(2)).ok_or("sphere vertex count overflow")?;
    let edges=s.checked_mul(2*r-1).ok_or("sphere edge count overflow")?;
    let corners=s.checked_mul(4*r-2).ok_or("sphere corner count overflow")?;
    check(verts,edges,corners)?;
    let (s,r)=(s as u32,r as u32);
    let mut positions=Vec::with_capacity(verts as usize);
    let mut vertex_normals=Vec::<F3>::with_capacity(verts as usize);
    let mut es=Vec::with_capacity(edges as usize);
    let mut fs=Vec::with_capacity((s*r)as usize);
    let mut uv=with_uv.then(||Vec::with_capacity(corners as usize));
    let phi=(std::f64::consts::TAU/f64::from(s))as f32;
    let theta=(std::f64::consts::PI/f64::from(r))as f32;
    let longitude:Vec<_>=(1..=s).map(|i|((i as f32*phi).cos(),(i as f32*phi).sin())).collect();
    positions.push([0.,0.,radius]);vertex_normals.push([0.,0.,1.]);
    for i in 1..r {
        let t=i as f32*theta;let st=t.sin();let ct=t.cos();
        for &(c,d) in &longitude {
            let n=[st*c,st*d,ct];vertex_normals.push(n);positions.push(n.map(|v|v*radius));
        }
    }
    let south=positions.len()as u32;
    positions.push([0.,0.,-radius]);vertex_normals.push([0.,0.,-1.]);
    for j in 0..s{es.push([0,j+1]);}
    for i in 0..r-1 {
        let start=1+i*s;
        for j in 0..s{es.push([start+j,start+(j+1)%s]);}
        if i<r-2{for j in 0..s{es.push([start+j,start+j+s]);}}
    }
    for j in 0..s{es.push([south,south-s+j]);}
    let du=1./s as f32;let dv=1./r as f32;
    for j in 0..s{
        fs.push(face([0,1+j,1+(j+1)%s]));
        if let Some(uv)=uv.as_mut(){let u=j as f32;uv.extend([[(u+0.5)*du,0.],[u*du,dv],[(u+1.)*du,dv]]);}
    }
    for i in 1..r-1{
        let start=1+(i-1)*s;
        for j in 0..s{
            let next=(j+1)%s;
            fs.push(face([start+j,start+s+j,start+s+next,start+next]));
            if let Some(uv)=uv.as_mut(){
                let u=j as f32;let v=i as f32;let r=r as f32;
                uv.extend([[u*du,v/r],[u*du,(v+1.)/r],[(u+1.)*du,(v+1.)/r],[(u+1.)*du,v/r]]);
            }
        }
    }
    for j in 0..s{
        fs.push(face([south,south-s+(j+1)%s,south-s+j]));
        if let Some(uv)=uv.as_mut(){let u=j as f32;uv.extend([[(u+0.5)*du,1.],[(u+1.)*du,1.-dv],[u*du,1.-dv]]);}
    }
    let mut base=mesh("Sphere",positions,Some(es),fs,uv)?;
    base.mesh.vertex_normals=vertex_normals.into_iter().map(|n|n.map(f64::from)).collect();
    if radius>0.{base.mesh.analytical_source=Some(aether_geometry::AnalyticalPrimitive::Sphere{radius:radius.into()});}
    Ok(base)
}
fn no_masks(base:Primitive)->Radial{Radial{base,top:None,side:None,bottom:None}}
fn mask(domain:Domain,len:usize,start:usize,count:usize)->R<FieldMask>{
    let end=start.checked_add(count).ok_or("mask range overflow")?;
    if end>len{return Err("primitive mask range out of bounds".into());}
    let mut values=vec![false;len];values[start..end].fill(true);
    Ok(FieldMask{domain,values})
}
fn radial(node:&str,p:&P,with_uv:bool)->R<Radial>{
    let cone=node=="GeometryNodeMeshCone";
    let name=if cone{"Cone"}else{"Cylinder"};
    let n=int(p,"Vertices",32)?;
    let sides=int(p,"Side Segments",1)?;
    let fill=text(p,"Fill Type","NGON")?;
    if !matches!(fill,"NONE"|"NGON"|"TRIANGLE_FAN"){return Err("invalid radial fill type".into());}
    let rings=if fill=="NONE"{1}else{int(p,"Fill Segments",1)?};
    if n<3||sides<1||rings<1{return Ok(no_masks(empty(name)?));}
    let depth=scalar(p,"Depth",2.)?;
    let height=0.5*depth;
    let radius=if cone{0.}else{scalar(p,"Radius",1.)?};
    let rt=if cone{scalar(p,"Radius Top",0.)?}else{radius};
    let rb=if cone{scalar(p,"Radius Bottom",1.)?}else{radius};
    let top_tip=rt==0.;let bottom_tip=rb==0.;
    let translate=|m:&mut Mesh|{if cone{for v in &mut m.vertices{v[2]=f64::from(v[2]as f32+height);}}};
    if top_tip&&bottom_tip{
        let count=if height==0.{1}else{sides.checked_add(1).ok_or("radial line count overflow")?};
        let mut base=line(name,[0.,0.,height],[0.,0.,-2.*height/sides as f32],count)?;
        translate(&mut base.mesh);
        face_normal_vertices(&mut base.mesh)?;
        base.uv=with_uv.then(Vec::new);
        return Ok(no_masks(base));
    }
    let fan=fill=="TRIANGLE_FAN";let top_center=top_tip||fan;let bottom_center=bottom_tip||fan;
    let (n,sides,rings)=(n as u64,sides as u64,rings as u64);
    let ring_count=(if top_tip{0}else{rings})+sides-1+(if bottom_tip{0}else{rings});
    let verts=n.checked_mul(ring_count).and_then(|x|x.checked_add(top_center as u64+bottom_center as u64)).ok_or("radial vertex count overflow")?;
    let edge_strips=2*ring_count-1+top_center as u64+bottom_center as u64;
    let edges=n.checked_mul(edge_strips).ok_or("radial edge count overflow")?;
    let quad_corners=(ring_count-1).checked_mul(4).ok_or("radial corner count overflow")?;
    let corners=n.checked_mul(quad_corners+(if top_center{3}else if fill=="NGON"{1}else{0})+(if bottom_center{3}else if fill=="NGON"{1}else{0})).ok_or("radial corner count overflow")?;
    check(verts,edges,corners)?;
    let (n,sides,rings,ring_count)=(n as u32,sides as u32,rings as u32,ring_count as u32);
    let phi=(std::f64::consts::TAU/f64::from(n))as f32;
    let mut a=0f32;
    let circle:Vec<U2>=(0..n).map(|_|{let x=[a.cos(),a.sin()];a+=phi;x}).collect();
    let mut pos=Vec::with_capacity(verts as usize);
    let mut es=Vec::with_capacity(edges as usize);
    let mut fs=Vec::new();
    if top_center{pos.push([0.,0.,height]);}
    let mut ring=|radius:f32,z:f32|for &[x,y]in &circle{pos.push([x*radius,y*radius,z]);};
    if !top_tip{let dr=rt/rings as f32;for i in 1..=rings{ring(dr*i as f32,height);}}
    let dr=(rb-rt)/sides as f32;let dz=2.*height/sides as f32;
    for i in 1..sides{ring(rt+dr*i as f32,height-dz*i as f32);}
    if !bottom_tip{let dr=rb/rings as f32;for i in 0..rings{ring(rb-i as f32*dr,-height);}}
    if bottom_center{pos.push([0.,0.,-height]);}
    let first=top_center as u32;let last=pos.len()as u32-1;
    let last_ring=first+(ring_count-1)*n;
    if top_center{for j in 0..n{es.push([0,first+j]);}}
    for i in 0..ring_count{
        let start=first+i*n;
        for j in 0..n{es.push([start+j,start+(j+1)%n]);}
        if i+1<ring_count{for j in 0..n{es.push([start+j,start+n+j]);}}
    }
    if bottom_center{for j in 0..n{es.push([last_ring+j,last]);}}
    if top_center{for j in 0..n{fs.push(face([first+j,first+(j+1)%n,0]));}}
    else if fill=="NGON"{fs.push(Face{vertices:(0..n).collect(),material_index:0,smooth:false});}
    for i in 0..ring_count-1{
        let start=first+i*n;for j in 0..n{let next=(j+1)%n;fs.push(face([start+j,start+n+j,start+n+next,start+next]));}
    }
    if bottom_center{for j in 0..n{fs.push(face([last_ring+j,last,last_ring+(j+1)%n]));}}
    else if fill=="NGON"{fs.push(Face{vertices:(0..n).map(|i|last-i).collect(),material_index:0,smooth:false});}
    debug_assert_eq!(pos.len(),verts as usize);debug_assert_eq!(es.len(),edges as usize);
    let uv=with_uv.then(||{
        let mut uv=Vec::with_capacity(corners as usize);
        let circ:Vec<_>=circle.iter().map(|&[x,y]|[x*0.225,y*0.225]).collect();
        let uvp=|center:U2,r:f32,i:u32|{let c=circ[(i%n)as usize];[center[0]+r*c[0],center[1]+r*c[1]]};
        let left=[0.25,0.25];let right=[0.75,0.25];
        if top_tip||fill!="NONE"{
            let count=if top_tip{sides}else{rings};let dr=1./count as f32;
            if top_center{for j in 0..n{uv.extend([uvp(left,dr,j),uvp(left,dr,j+1),left]);}}
            else if fill=="NGON"{for j in 0..n{uv.push(uvp(left,dr,j));}}
            for i in 1..count{
                let inner=i as f32*dr;let outer=(i+1)as f32*dr;
                for j in 0..n{uv.extend([uvp(left,inner,j),uvp(left,outer,j),uvp(left,outer,j+1),uvp(left,inner,j+1)]);}
            }
        }
        if !top_tip&&!bottom_tip{
            let b=if fill=="NONE"{0.}else{0.5};let dx=1./n as f32;let dy=(1.-b)/sides as f32;
            for i in 0..sides{
                let y=i as f32*dy+b;let yn=(i+1)as f32*dy+b;
                for j in 0..n{let x=j as f32*dx;let xn=(j+1)as f32*dx;uv.extend([[x,y],[x,yn],[xn,yn],[xn,y]]);}
            }
        }
        if bottom_tip||fill!="NONE"{
            let count=if bottom_tip{sides}else{rings};let dr=1./count as f32;
            for i in 0..count-1{
                let outer=1.-i as f32*dr;let inner=1.-(i+1)as f32*dr;
                for j in 0..n{uv.extend([uvp(right,outer,j),uvp(right,inner,j),uvp(right,inner,j+1),uvp(right,outer,j+1)]);}
            }
            if bottom_center{for j in 0..n{uv.extend([uvp(right,dr,j),right,uvp(right,dr,j+1)]);}}
            else if fill=="NGON"{for j in 0..n{uv.push(uvp(right,dr,n-1-j));}}
        }
        // Blender source handles all the side rings as radial islands when one
        // endpoint is a tip. Verify ordering vs generated polygons, not nearest UV.
        uv
    });
    if uv.as_ref().is_some_and(|v|v.len()!=corners as usize){return Err("radial UV topology mismatch".into());}
    let top_faces=if top_tip||fill=="NONE"{0}else{(rings-1)*n+if fan{n}else{1}};
    let side_faces=sides*n;
    let bottom_faces=if bottom_tip||fill=="NONE"{0}else{(rings-1)*n+if fan{n}else{1}};
    let mut base=mesh(name,pos,Some(es),fs,uv)?;
    translate(&mut base.mesh);
    crate::w2_mesh_ops::normals(&mut base.mesh)?;
    face_normal_vertices(&mut base.mesh)?;
    if !cone&&radius>0.&&depth>0.&&fill!="NONE"{base.mesh.analytical_source=Some(aether_geometry::AnalyticalPrimitive::Cylinder{radius:radius.into(),depth:depth.into()});}
    let nv=base.mesh.vertices.len();let nf=base.mesh.faces.len();
    let top=if top_faces>0{mask(Domain::Face,nf,0,top_faces as usize)?}
        else if top_tip{mask(Domain::Point,nv,0,1)?}else{mask(Domain::Point,nv,first as usize,n as usize)?};
    let bottom=if bottom_faces>0{mask(Domain::Face,nf,(top_faces+side_faces)as usize,bottom_faces as usize)?}
        else if bottom_tip{mask(Domain::Point,nv,last as usize,1)?}else{mask(Domain::Point,nv,last_ring as usize,n as usize)?};
    let side=mask(Domain::Face,nf,top_faces as usize,side_faces as usize)?;
    Ok(Radial{base,top:Some(top),side:Some(side),bottom:Some(bottom)})
}
fn emit_list(k:K,values:Vec<V>)->R<V>{crate::w2_lists::validate(k,&values).map_err(str::to_owned)?;Ok(V::List{element:k,values})}
fn domain(x:Option<&FieldMask>)->&str{match x.map(|p|p.domain){Some(Domain::Point)=>"POINT",Some(Domain::Face)=>"FACE",_=>"NONE"}}
pub(super) fn route(node:&str,p:&P)->Option<V>{
    if !matches!(node,"GeometryNodeMeshUVSphere"|"GeometryNodeMeshCylinder"|"GeometryNodeMeshCone"){return None;}
    let run=||->R<V>{
        let out=text(p,"Output","Mesh")?;
        let uv=matches!(out,"UV Map"|"UV Map Domain");
        let s=if node=="GeometryNodeMeshUVSphere"{no_masks(sphere(p,uv)?)}else{radial(node,p,uv)?};
        if node=="GeometryNodeMeshUVSphere"&&!matches!(out,"Mesh"|"Geometry"|"UV Map"|"UV Map Domain"){return Err("UV Sphere has no radial selection outputs".into());}
        match out{
            "Mesh"|"Geometry"=>Ok(V::Geometry(s.base.mesh)),
            "UV Map"=>emit_list(K::Vec3,s.base.uv.unwrap_or_default().into_iter().map(|v|V::Vec3([v[0].into(),v[1].into(),0.])).collect()),
            "UV Map Domain"=>Ok(V::Text(if s.base.uv.is_some(){"CORNER"}else{"NONE"}.into())),
            "Top Domain"=>Ok(V::Text(domain(s.top.as_ref()).into())),
            "Side Domain"=>Ok(V::Text(domain(s.side.as_ref()).into())),
            "Bottom Domain"=>Ok(V::Text(domain(s.bottom.as_ref()).into())),
            "Top"|"Side"|"Bottom"=>{let v=match out{"Top"=>s.top,"Side"=>s.side,_=>s.bottom};emit_list(K::Bool,v.map(|x|x.values).unwrap_or_default().into_iter().map(V::Bool).collect())}
            _=>Err("unknown radial primitive output".into())
        }
    };
    Some(run().unwrap_or_else(V::InvalidInput))
}

