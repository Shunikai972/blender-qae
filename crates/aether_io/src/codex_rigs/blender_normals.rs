//! Blender 5.2.2 short2 corner-normal representation for flat (one-corner fan) faces.
//! Port of the basis/encode/decode path in mesh_normals.cc, based on the Blender GPL source.
#![forbid(unsafe_code)]
use aether_core::AetherError;
use aether_geometry::Mesh;
type V=[f32;3];
fn dot(a:V,b:V)->f32{a[0]*b[0]+a[1]*b[1]+a[2]*b[2]}
fn sub(a:V,b:V)->V{std::array::from_fn(|i|a[i]-b[i])}
fn scale(v:V,k:f32)->V{v.map(|a|a*k)}
fn norm(v:V)->V{let l=dot(v,v).sqrt();if l>0.{scale(v,1./l)}else{[0.;3]}}
fn cross(a:V,b:V)->V{[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]]}
fn approx_cos_inv(x:f32)->f32{
    let f=x.abs();let m=if f<1.{1.-(1.-f)}else{1.};
    let a=(1.-m).sqrt()*(std::f32::consts::FRAC_PI_2+m*(-0.213300989+m*(0.077980478-m*0.02164095)));
    if x<0.{std::f32::consts::PI-a}else{a}
}
fn pack(a:f32,reference:f32)->f32{
    let full=std::f32::consts::TAU;
    let x=if a>reference{-(full-a)/(full-reference)}else{a/reference};
    (x*32767.+0.5).floor()/32767.
}
fn unpack(x:f32,reference:f32)->f32{x*(if x>0.{reference}else{std::f32::consts::TAU-reference})}
fn one(n:V,first:V,last:V,authored:V)->V{
    let full=std::f32::consts::TAU;let t=0.9999;
    let d1=dot(first,n);let d2=dot(last,n);
    if d1.abs()>=t||d2.abs()>=t||(0..3).all(|i|(n[i]-authored[i]).abs()<1e-4)||authored==[0.;3]{return n;}
    let alpha_ref=(approx_cos_inv(d1)+approx_cos_inv(d2))*0.5;
    let u=norm(sub(first,scale(n,d1)));let v=norm(cross(n,u));
    let last=norm(sub(last,scale(n,d2)));let cos=dot(u,last);
    let beta_ref=if cos<t {let a=approx_cos_inv(cos);if dot(v,last)<0.{full-a}else{a}}else{full};
    if alpha_ref==0.||beta_ref==0.{return n;}
    let cos=dot(n,authored);let xa=pack(approx_cos_inv(cos),alpha_ref);if xa==0.{return n;}
    let xy=norm(sub(authored,scale(n,cos)));
    let cosb=dot(u,xy);let xb=if cosb<t{let a=approx_cos_inv(cosb);pack(if dot(v,xy)<0.{full-a}else{a},beta_ref)}else{0.};
    let alpha=unpack(xa,alpha_ref);let beta=unpack(xb,beta_ref);let(sa,ca)=alpha.sin_cos();let(sb,cb)=beta.sin_cos();
    std::array::from_fn(|i|n[i]*ca+u[i]*(sa*cb)+v[i]*(sa*sb))
}
/// Return the evaluated corner normals Blender can actually store, retaining the source arrays separately.
pub fn flat_corner_normals(mesh:&Mesh,authored:&[V])->Result<Vec<V>,AetherError>{
    let err=||AetherError::InvalidInput("Blender single-fan normal requires valid flat faces and finite unit corners".into());
    if mesh.faces.len()!=mesh.face_normals.len() || mesh.faces.iter().map(|f|f.vertices.len()).sum::<usize>()!=authored.len()||
       authored.iter().any(|&v|v.iter().any(|x|!x.is_finite())||(dot(v,v)-1.).abs()>1e-4){return Err(err());}
    let mut out=vec![];
    for (i,f) in mesh.faces.iter().enumerate(){
        if f.smooth||f.vertices.len()<3{return Err(err());}
        let vs=f.vertices.iter().map(|&i|mesh.vertices.get(i as usize).map(|p|p.map(|x|x as f32)).ok_or_else(err)).collect::<Result<Vec<_>,_>>()?;
        let n=mesh.face_normals[i].map(|x|x as f32);let len=vs.len();
        for j in 0..len{out.push(one(n,norm(sub(vs[(j+1)%len],vs[j])),norm(sub(vs[(j+len-1)%len],vs[j])),authored[out.len()]));}
    }Ok(out)
}

/// Evaluate smooth/mixed-fan corner normals using Blender 5.2.2 LTS `mesh_normals.cc`
/// fan grouping (bounded by flat faces or `sharp_edges`) and short2 basis encoding.
/// Authored source normals are preserved separately; returns the decoded normals Blender stores.
pub fn smooth_corner_normals(mesh:&Mesh,authored:&[V],sharp_edges:&[[u32;2]])->Result<Vec<V>,AetherError>{
    use std::collections::{BTreeMap,BTreeSet};
    let err=||AetherError::InvalidInput("Blender smooth-fan normal requires valid faces and finite unit corners".into());
    let mut corner_offsets=Vec::with_capacity(mesh.faces.len()+1);
    corner_offsets.push(0usize);
    for f in &mesh.faces{
        if f.vertices.len()<3||f.vertices.iter().any(|&v|v as usize>=mesh.vertices.len()){return Err(err());}
        corner_offsets.push(corner_offsets.last().unwrap()+f.vertices.len());
    }
    let total_corners=*corner_offsets.last().unwrap();
    if mesh.faces.len()!=mesh.face_normals.len()||authored.len()!=total_corners
        ||authored.iter().any(|&v|v.iter().any(|x|!x.is_finite())||(dot(v,v)-1.).abs()>1e-4){return Err(err());}
    let canon=|a:u32,b:u32|if a<b{[a,b]}else{[b,a]};
    let mut sharp:BTreeSet<[u32;2]>=sharp_edges.iter().map(|&[a,b]|canon(a,b)).collect();
    // Map each edge -> list of incident face indices.
    let mut edge_faces:BTreeMap<[u32;2],Vec<usize>>=BTreeMap::new();
    let mut corner_vert=vec![0u32;total_corners];
    let mut corner_face=vec![0usize;total_corners];
    let mut corner_prev=vec![0usize;total_corners];
    let mut corner_next=vec![0usize;total_corners];
    for (fi,f) in mesh.faces.iter().enumerate(){
        let base=corner_offsets[fi];let len=f.vertices.len();
        for j in 0..len{
            let ci=base+j;
            corner_vert[ci]=f.vertices[j];
            corner_face[ci]=fi;
            corner_prev[ci]=base+(j+len-1)%len;
            corner_next[ci]=base+(j+1)%len;
            edge_faces.entry(canon(f.vertices[j],f.vertices[(j+1)%len])).or_default().push(fi);
        }
    }
    let mut vert_corners:Vec<Vec<usize>>=vec![vec![];mesh.vertices.len()];
    for (ci,&vi) in corner_vert.iter().enumerate(){vert_corners[vi as usize].push(ci);}
    let build_fans=|sharp:&BTreeSet<[u32;2]>|->Vec<Vec<usize>>{
        let edge_is_smooth=|a:u32,b:u32|->bool{
            let key=canon(a,b);
            if sharp.contains(&key){return false;}
            match edge_faces.get(&key).map(Vec::as_slice){
                Some(&[f0,f1])=>mesh.faces[f0].smooth&&mesh.faces[f1].smooth,
                _=>false,
            }
        };
        let mut corner_space=vec![usize::MAX;total_corners];
        let mut fans:Vec<Vec<usize>>=vec![];
        for start in 0..total_corners{
            if corner_space[start]!=usize::MAX{continue;}
            let fi0=corner_face[start];
            let v=corner_vert[start];
            if !mesh.faces[fi0].smooth{
                corner_space[start]=fans.len();
                fans.push(vec![start]);
                continue;
            }
            let sid=fans.len();
            let mut fan=vec![];
            let mut stack=vec![start];
            corner_space[start]=sid;
            while let Some(ci)=stack.pop(){
                fan.push(ci);
                let e1_other=corner_vert[corner_next[ci]];
                let e2_other=corner_vert[corner_prev[ci]];
                for other in [e1_other,e2_other]{
                    if !edge_is_smooth(v,other){continue;}
                    let key=canon(v,other);
                    if let Some(adj)=edge_faces.get(&key){
                        for &af in adj{
                            if af==corner_face[ci]{continue;}
                            if let Some(&nc)=vert_corners[v as usize].iter().find(|&&c|corner_face[c]==af){
                                if corner_space[nc]==usize::MAX{corner_space[nc]=sid;stack.push(nc);}
                            }
                        }
                    }
                }
            }
            fan.sort_unstable();
            fans.push(fan);
        }
        fans
    };
    // Port Blender `mesh_normals.cc:1505-1538`: split edges inside a smooth fan whenever
    // authored corner normals diverge beyond `LNOR_SPACE_TRIGO_THRESHOLD` (1 - 1e-4).
    const LNOR_SPACE_TRIGO_THRESHOLD:f32=1.0-1e-4;
    let initial_fans=build_fans(&sharp);
    for fan in initial_fans{
        if fan.len()<2{continue;}
        let mut newly_sharp=vec![];
        for &a in &fan{
            let va=corner_vert[a];
            for other in [corner_vert[corner_next[a]],corner_vert[corner_prev[a]]]{
                let key=canon(va,other);
                if sharp.contains(&key){continue;}
                if let Some(&[f0,f1])=edge_faces.get(&key).map(Vec::as_slice){
                    if let (Some(&c0),Some(&c1))=(fan.iter().find(|&&c|corner_face[c]==f0),fan.iter().find(|&&c|corner_face[c]==f1)){
                        if dot(authored[c0],authored[c1])<LNOR_SPACE_TRIGO_THRESHOLD{newly_sharp.push(key);}
                    }
                }
            }
        }
        for e in newly_sharp{sharp.insert(e);}
    }
    let fans=build_fans(&sharp);
    let mut out=vec![[0.;3];total_corners];
    for fan in fans{
        if fan.len()==1{
            let ci=fan[0];let fi=corner_face[ci];
            let p=mesh.vertices[corner_vert[ci] as usize].map(|x|x as f32);
            let first=norm(sub(mesh.vertices[corner_vert[corner_next[ci]] as usize].map(|x|x as f32),p));
            let last=norm(sub(mesh.vertices[corner_vert[corner_prev[ci]] as usize].map(|x|x as f32),p));
            let fnrm=mesh.face_normals[fi].map(|x|x as f32);
            out[ci]=one(fnrm,first,last,authored[ci]);
        }else{
            // Angle-weighted average of face normals defines the fan's smooth reference normal,
            // matching Blender `normals_calc_corners`; authored normals in the fan are averaged
            // before encoding into the fan's tangent space (mesh_normals.cc:1584-1595).
            let mut ref_n=[0f32;3];
            let mut avg_auth=[0f32;3];
            let mut ref_e1=[0f32;3];let mut ref_e2=[0f32;3];
            for (k,&ci) in fan.iter().enumerate(){
                let fi=corner_face[ci];
                let p=mesh.vertices[corner_vert[ci] as usize].map(|x|x as f32);
                let e1=norm(sub(mesh.vertices[corner_vert[corner_next[ci]] as usize].map(|x|x as f32),p));
                let e2=norm(sub(mesh.vertices[corner_vert[corner_prev[ci]] as usize].map(|x|x as f32),p));
                let w=approx_cos_inv(dot(e1,e2).clamp(-1.,1.));
                let fnrm=mesh.face_normals[fi].map(|x|x as f32);
                for d in 0..3{ref_n[d]+=fnrm[d]*w;avg_auth[d]+=authored[ci][d];}
                if k==0{ref_e1=e1;ref_e2=e2;}
            }
            let base_n=norm(ref_n);
            let target=norm(scale(avg_auth,1./fan.len() as f32));
            let enc=if dot(base_n,base_n)>0.&&dot(target,target)>0.{
                one(base_n,ref_e1,ref_e2,target)
            }else{base_n};
            for ci in fan{out[ci]=enc;}
        }
    }
    Ok(out)
}
