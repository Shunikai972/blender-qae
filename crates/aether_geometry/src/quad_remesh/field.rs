//! Face-centred 4-RoSy smoothing. Transport uses the hinge tangent as a common frame.
use super::*;
#[derive(Clone,Debug)]
pub struct CrossField { pub directions:Vec<[f64;3]>, pub singular_vertices:Vec<(u32,i32)> }
fn frame(t:Vec3,n:Vec3,v:Vec3)->f64{v.dot(n.cross(t)).atan2(v.dot(t))}
fn dir(t:Vec3,n:Vec3,a:f64)->Vec3{t*a.cos()+n.cross(t)*a.sin()}
fn wrap(a:f64)->f64{let p=std::f64::consts::PI;(a+p).rem_euclid(2.*p)-p}
pub fn cross_field(mesh:&Mesh,iterations:usize)->Result<CrossField>{
    if iterations>128 || mesh.vertices.len()>MAX_VERTS || mesh.faces.len()>MAX_FACES ||
        mesh.faces.iter().try_fold(0usize,|n,f|n.checked_add(f.vertices.len())).is_none_or(|n|n>4*MAX_FACES){return Err(invalid("cross field iteration or size budget"))}
    let mut inc=BTreeMap::<[u32;2],Vec<usize>>::new(); let mut normals=vec![]; let mut bases=vec![];
    let mut vf=vec![Vec::<usize>::new();mesh.vertices.len()]; let mut centers=vec![];
    for (i,f) in mesh.faces.iter().enumerate(){
        if f.vertices.len()<3||f.vertices.iter().any(|&v|v as usize>=mesh.vertices.len()){return Err(invalid("invalid field polygon"))}
        let vs:Vec<_>=f.vertices.iter().map(|&v|Vec3::from_array(mesh.vertices[v as usize])).collect();
        let c=vs.iter().fold(Vec3::ZERO,|a,&v|a+v)/vs.len() as f64;
        let n=(0..vs.len()).fold(Vec3::ZERO,|a,j|a+(vs[j]-c).cross(vs[(j+1)%vs.len()]-c)).try_normalize().ok_or_else(||invalid("degenerate field face"))?;
        let edge=vs[1]-vs[0]; let t=(edge-n*edge.dot(n)).try_normalize().ok_or_else(||invalid("zero field base"))?;
        centers.push(c); normals.push(n); bases.push(t);
        for (j,&a) in f.vertices.iter().enumerate(){ vf[a as usize].push(i);
            let e=inc.entry(canon_edge(a,f.vertices[(j+1)%vs.len()])).or_default();e.push(i);
            if e.len()>2{return Err(invalid("non-manifold field edge"))}
        }
    }
    let mut dual=vec![vec![];bases.len()];let mut anchor=vec![[0.,0.];bases.len()];let mut bd=vec![false;vf.len()];
    for ([a,b],list) in &inc{
        let edge=Vec3::from_array(mesh.vertices[*b as usize])-Vec3::from_array(mesh.vertices[*a as usize]);
        let len=edge.length();let hv=edge.try_normalize().ok_or_else(||invalid("zero field edge"))?;
        let feature=list.len()==1||normals[list[0]].dot(normals[list[1]])<std::f64::consts::FRAC_1_SQRT_2;
        if list.len()==1{bd[*a as usize]=true;bd[*b as usize]=true}
        if feature{for &i in list{let angle=4.*frame(bases[i],normals[i],hv);anchor[i][0]+=len*angle.cos();anchor[i][1]+=len*angle.sin();}}
        else{let(i,j)=(list[0],list[1]);let shift=frame(bases[i],normals[i],hv)-frame(bases[j],normals[j],hv);
            dual[i].push((j,shift,len));dual[j].push((i,-shift,len));}
    }
    // Least-squares shape operator dN = -S dX in the local tangent frame.
    // Its eigenvectors supply principal-direction anchors only where anisotropic.
    for (i,edges) in dual.iter().enumerate(){
        let t=bases[i];let u=normals[i].cross(t);let(mut g00,mut g01,mut g11)=(0.,0.,0.);
        let(mut h00,mut h01,mut h10,mut h11)=(0.,0.,0.,0.);
        for &(j,_,w)in edges{let d=centers[j]-centers[i];let dn=normals[i]-normals[j];
            let(x,y)=(d.dot(t),d.dot(u));let(nx,ny)=(dn.dot(t),dn.dot(u));
            let w=w/(x*x+y*y).max(1e-30);
            g00+=w*x*x;g01+=w*x*y;g11+=w*y*y;h00+=w*nx*x;h01+=w*nx*y;h10+=w*ny*x;h11+=w*ny*y;
        }
        let det=g00*g11-g01*g01;
        if det<=1e-12*(g00+g11).powi(2){continue}
        let a=(h00*g11-h01*g01)/det;let c=(h11*g00-h10*g01)/det;
        let b=0.5*((h01*g00-h00*g01)+(h10*g11-h11*g01))/det;
        let gap=(a-c).hypot(2.*b);let reliability=gap/(gap+(a+c).abs()+1e-12);
        let four=2.*(2.*b).atan2(a-c);let w=reliability*(g00+g11)*0.45;
        anchor[i][0]+=w*four.cos();anchor[i][1]+=w*four.sin();
    }
    // Global relaxed least-squares on the connection Laplacian: each unknown
    // represents exp(4i theta), transported by exp(4i hinge_shift).
    let stencil:Vec<Vec<_>>=dual.iter().map(|ns|ns.iter().map(|&(j,s,w)|{let(sn,cs)=(4.*s).sin_cos();(j,w*cs,w*sn)}).collect()).collect();
    let mut diag=vec![];let mut rhs=vec![];
    for(i,ns)in dual.iter().enumerate(){let sum=ns.iter().map(|e|e.2).sum::<f64>();let pin=1e-4*sum.max(1e-12);
        diag.push(sum+3.*anchor[i][0].hypot(anchor[i][1])+pin);rhs.push(Vec3::new(3.*anchor[i][0]+pin,3.*anchor[i][1],0.));}
    let op=|x:&[Vec3]| -> Vec<Vec3>{stencil.iter().enumerate().map(|(i,ns)|{let mut b=x[i]*diag[i];
        for &(j,c,s)in ns{let a=x[j];b.x-=c*a.x-s*a.y;b.y-=s*a.x+c*a.y;}b}).collect()};
    let dot=|a:&[Vec3],b:&[Vec3]|a.iter().zip(b).map(|(&x,&y)|x.dot(y)).sum::<f64>();
    let mut solution=vec![Vec3::X;diag.len()];let mut r:Vec<_>=rhs.iter().zip(op(&solution)).map(|(&b,ax)|b-ax).collect();
    let mut z:Vec<_>=r.iter().zip(&diag).map(|(&x,&d)|x/d).collect();let mut delta=z.clone();let mut rho=dot(&r,&z);let start=rho;
    for _ in 0..(2*iterations).min(96){if rho<=1e-18*start || rho<=0.{break}
        let ad=op(&delta);let den=dot(&delta,&ad);if den<=0.{break}
        let a=rho/den;for i in 0..r.len(){solution[i]=solution[i]+delta[i]*a;r[i]=r[i]-ad[i]*a;z[i]=r[i]/diag[i];}
        let next=dot(&r,&z);let beta=next/rho;for i in 0..r.len(){delta[i]=z[i]+delta[i]*beta;}rho=next;
    }
    let mut ang:Vec<_>=solution.into_iter().map(|q|q.y.atan2(q.x)*0.25).collect();
    for _ in 0..iterations {let old=ang.clone();for(i,edges)in dual.iter().enumerate(){
        let mut x=anchor[i][0]*3.;let mut y=anchor[i][1]*3.;
        for &(j,s,w) in edges{let a=4.*(old[j]+s);x+=w*a.cos();y+=w*a.sin();}
        // Inertial Jacobi term prevents alternating updates on bipartite dual graphs.
        let w=edges.iter().map(|e|e.2).sum::<f64>()*0.5;
        x+=w*(4.*old[i]).cos();y+=w*(4.*old[i]).sin();
        if x.abs()+y.abs()>1e-14{ang[i]=y.atan2(x)*0.25;}
    }}
    let directions:Vec<_>=(0..ang.len()).map(|i|dir(bases[i],normals[i],ang[i])).collect();
    let mut singular_vertices=vec![];
    for(i,faces)in vf.iter_mut().enumerate(){if bd[i]||faces.len()<3{continue}
        let Some(n)=faces.iter().fold(Vec3::ZERO,|s,&j|s+normals[j]).try_normalize() else{continue};
        let ref_axis=if n.x.abs()<0.8{Vec3::X}else{Vec3::Y};
        let t=(ref_axis-n*n.dot(ref_axis)).normalize();let center=Vec3::from_array(mesh.vertices[i]);
        faces.sort_by(|&a,&b|frame(t,n,centers[a]-center).total_cmp(&frame(t,n,centers[b]-center)));
        let angle=|j:usize|4.*frame(t,n,directions[j]);
        let turn=(0..faces.len()).map(|k|wrap(angle(faces[(k+1)%faces.len()])-angle(faces[k]))).sum::<f64>();
        let winding=(turn/std::f64::consts::TAU).round() as i32;
        if winding!=0{singular_vertices.push((i as u32,winding));}
    }
    Ok(CrossField{directions:directions.into_iter().map(Vec3::to_array).collect(),singular_vertices})
}