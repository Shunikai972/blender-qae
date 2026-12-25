//! Explicit typed function sockets for color, 3D rotations and 4x4 matrices.
//! Evaluations use bounded native arithmetic; SVD uses orthogonal Jacobi
//! column sweeps and returns basis vectors, not column length estimates.
use crate::CatalogValue as V;
use std::collections::BTreeMap;
type Inputs=BTreeMap<String,V>;
type V3=[f64;3];
type Q=[f64;4];
type M=[f64;16];
type R<T>=Result<T,String>;
const IDQ:Q=[1.,0.,0.,0.];
const IDM:M=[1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.];
const AXES:[V3;3]=[[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]];
const ZERO:V3=[0.;3];
fn checked(x:f64)->R<f64>{let y=x as f32;if y.is_finite(){Ok(y as f64)}else{Err("nonfinite float socket/result".into())}}
fn checked_arr<const N:usize>(x:[f64;N])->R<[f64;N]>{let mut a=x;for y in &mut a{*y=checked(*y)?;}Ok(a)}
fn f(p:&Inputs,k:&str,d:f64)->R<f64>{checked(match p.get(k){None=>d,Some(V::Float(x))=>*x,Some(V::Int(x))=>*x as f64,_=>return Err(format!("{k}: expected float"))})}
fn text<'a>(p:&'a Inputs,k:&str,d:&'a str)->R<&'a str>{match p.get(k){None=>Ok(d),Some(V::Text(s))=>Ok(s),_=>Err(format!("{k}: expected enum/text"))}}
fn vec(p:&Inputs,k:&str,d:V3)->R<V3>{checked_arr(match p.get(k){None=>d,Some(V::Vec3(x))=>*x,_=>return Err(format!("{k}: expected vector"))})}
fn matrix(p:&Inputs,k:&str)->R<M>{checked_arr(match p.get(k){None=>IDM,Some(V::Matrix4(x))=>*x,_=>return Err(format!("{k}: expected matrix"))})}
fn norm<const N:usize>(a:[f64;N])->f64{a.iter().map(|x|x*x).sum::<f64>().sqrt()}
fn dot(a:V3,b:V3)->f64{(0..3).map(|i|a[i]*b[i]).sum()}
fn cross(a:V3,b:V3)->V3{[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]]}
fn scale(a:V3,k:f64)->V3{a.map(|x|x*k)}
fn sub(a:V3,b:V3)->V3{std::array::from_fn(|i|a[i]-b[i])}
fn unit(a:V3)->V3{let n=norm(a);if n<=1e-17{ZERO}else{scale(a,1./n)}}
fn q_unit(q:Q)->Q{let n=norm(q);if n<=1e-17{IDQ}else{q.map(|x|x/n)}}
fn q_mul(a:Q,b:Q)->Q{
    [a[0]*b[0]-a[1]*b[1]-a[2]*b[2]-a[3]*b[3],
    a[0]*b[1]+a[1]*b[0]+a[2]*b[3]-a[3]*b[2],
    a[0]*b[2]-a[1]*b[3]+a[2]*b[0]+a[3]*b[1],
    a[0]*b[3]+a[1]*b[2]-a[2]*b[1]+a[3]*b[0]]
}
fn q_conj(q:Q)->Q{[q[0],-q[1],-q[2],-q[3]]}
fn q_axis(axis:V3,angle:f64)->Q{let a=unit(axis);if a==ZERO{return IDQ;}
    let(s,c)=(angle*0.5).sin_cos();[c,s*a[0],s*a[1],s*a[2]]}
fn q_euler(e:V3)->Q{q_mul(q_axis(AXES[2],e[2]),q_mul(q_axis(AXES[1],e[1]),q_axis(AXES[0],e[0])))}
fn q(p:&Inputs,k:&str)->R<Q>{Ok(match p.get(k){None=>IDQ,Some(V::Quat(x))=>q_unit(checked_arr(*x)?),Some(V::Vec3(e))=>q_euler(checked_arr(*e)?),_=>return Err(format!("{k}: expected rotation"))})}
fn q_rotate(q:Q,v:V3)->V3{let t=q_mul(q_mul(q,[0.,v[0],v[1],v[2]]),q_conj(q));[t[1],t[2],t[3]]}
fn q_matrix(q:Q)->M{let q=q_unit(q);let mut m=IDM;for c in 0..3{let v=q_rotate(q,AXES[c]);for r in 0..3{m[r*4+c]=v[r];}}m}
fn columns(m:M)->[V3;3]{std::array::from_fn(|c|[m[c],m[4+c],m[8+c]])}
fn from_columns(c:[V3;3])->M{let mut m=IDM;for j in 0..3{for r in 0..3{m[4*r+j]=c[j][r];}}m}
fn matrix_euler(m:M)->V3{
    // Both XYZ decompositions represent the same orthogonal transform;
    // choose the minimal L1 angle representation, including the gimbal pole.
    let cy=m[0].hypot(m[4]);
    if cy <= 16.*f32::EPSILON as f64{return [(-m[6]).atan2(m[5]),(-m[8]).atan2(cy),0.];}
    let a=[m[9].atan2(m[10]),(-m[8]).atan2(cy),m[4].atan2(m[0])];
    let b=[(-m[9]).atan2(-m[10]),(-m[8]).atan2(-cy),(-m[4]).atan2(-m[0])];
    let l1=|v:V3|v.iter().map(|x|x.abs()).sum::<f64>();
    if l1(a)>l1(b){b}else{a}
}
fn matrix_q_basis(m:M)->Q{
    // Largest-diagonal formulation of the quaternion of an orthonormal basis.
    let t=m[0]+m[5]+m[10];let q=if t>0.{
        let d=2.*(1.+t).sqrt();[d*0.25,(m[9]-m[6])/d,(m[2]-m[8])/d,(m[4]-m[1])/d]
    }else if m[0]>m[5]&&m[0]>m[10]{
        let d=2.*(1.+m[0]-m[5]-m[10]).max(0.).sqrt();if d==0.{return IDQ;}
        [(m[9]-m[6])/d,d*0.25,(m[1]+m[4])/d,(m[2]+m[8])/d]
    }else if m[5]>m[10]{
        let d=2.*(1.+m[5]-m[0]-m[10]).max(0.).sqrt();if d==0.{return IDQ;}
        [(m[2]-m[8])/d,(m[1]+m[4])/d,d*0.25,(m[6]+m[9])/d]
    }else{
        let d=2.*(1.+m[10]-m[0]-m[5]).max(0.).sqrt();if d==0.{return IDQ;}
        [(m[4]-m[1])/d,(m[2]+m[8])/d,(m[6]+m[9])/d,d*0.25]
    };
    q_unit(if q[0]<0.{q.map(|x|-x)}else{q})
}
fn axis_index(s:&str)->R<usize>{match s{"X"=>Ok(0),"Y"=>Ok(1),"Z"=>Ok(2),_=>Err(format!("invalid axis {s}"))}}
fn orthogonal(v:V3)->V3{
    if v[0]!=-v[1]{[-v[1],v[0],0.]}else if v[0]!=-v[2]{[-v[2],0.,v[0]]}else{[0.,-v[2],v[1]]}
}
fn axes_rotation(p:usize,s:usize,a:V3,b:V3)->Q{
    if p==s{return IDQ;}
    let(mut a,mut b)=(unit(a),b);let mut c;
    match (a==ZERO,b==ZERO){
        (true,true)=>return IDQ,
        (false,true)=>{b=unit(orthogonal(a));c=cross(a,b);},
        (true,false)=>{b=unit(b);a=unit(orthogonal(b));c=cross(a,b);},
        (false,false)=>{c=cross(a,b);if norm(c)<=1e-15*norm(b){c=orthogonal(a);}c=unit(c);b=cross(c,a);}
    }
    if (s+1)%3==p{c=scale(c,-1.);}
    let mut basis=[ZERO;3];basis[p]=a;basis[s]=b;basis[3-p-s]=c;
    matrix_q_basis(from_columns(basis))
}
fn align(base:Q,main:usize,pivot:Option<usize>,v:V3,factor:f64)->Q{
    if v==ZERO||pivot==Some(main){return base;}
    let a=q_rotate(base,AXES[main]);let b=unit(v);
    let(axis,angle)=if let Some(p)=pivot{
        let ax=unit(q_rotate(base,AXES[p]));
        let ap=unit(sub(a,scale(ax,dot(ax,a))));let bp=unit(sub(b,scale(ax,dot(ax,b))));
        let sin=dot(ax,cross(ap,bp));
        let cos=dot(ap,bp).clamp(-1.,1.);
        (ax,if bp==ZERO||ap==ZERO{std::f64::consts::FRAC_PI_2}else{sin.atan2(cos)})
    }else{
        let mut ax=cross(a,b);if norm(ax)<=1e-15{ax=cross(a,AXES[0]);if norm(ax)<=1e-15{ax=cross(a,AXES[1]);}}
        (unit(ax),dot(a,b).clamp(-1.,1.).acos())
    };
    q_mul(q_axis(axis,angle*factor),base)
}
fn mat_mul(a:M,b:M)->M{std::array::from_fn(|i|{let r=i/4;let c=i%4;(0..4).map(|k|a[4*r+k]*b[4*k+c]).sum()})}
fn determinant_inverse(m:M)->(f64,Option<M>){
    let mut a=[[0.;8];4];let mut det=1.;
    for r in 0..4{for c in 0..4{a[r][c]=m[4*r+c];}a[r][4+r]=1.;}
    for c in 0..4{
        let p=(c..4).max_by(|&r,&s|a[r][c].abs().total_cmp(&a[s][c].abs())).unwrap();
        if a[p][c]==0.{return (0.,None);}
        if p!=c{a.swap(p,c);det=-det;}
        let d=a[c][c];det*=d;for j in 0..8{a[c][j]/=d;}
        for r in 0..4{if r!=c{let k=a[r][c];for j in 0..8{a[r][j]-=k*a[c][j];}a[r][c]=0.;}}
    }
    (det,Some(std::array::from_fn(|i|a[i/4][4+i%4])))
}
fn project_or_transform(m:M,v:V3,mode:&str)->R<V3>{
    let d=mode=="FunctionNodeTransformDirection";
    let x:V3=std::array::from_fn(|r|(0..3).map(|c|m[4*r+c]*v[c]).sum::<f64>()+if d{0.}else{m[4*r+3]});
    if mode=="FunctionNodeProjectPoint"{
        let w=(dot([m[12],m[13],m[14]],v)+m[15]).abs();
        if w==0.{Err("project point at zero homogeneous W".into())}else{Ok(scale(x,1./w))}
    }else{Ok(x)}
}
fn svd(m:M)->R<(M,V3,M)>{
    // One-sided Jacobi SVD: rotate pairs of A's columns while
    // accumulating the same rotations in V, avoiding A^T A condition squaring.
    let mut a=columns(m);let mut v=AXES;
    let pairs=[(0,1),(0,2),(1,2)];
    for _ in 0..64{
        let mut changed=false;
        for (i,j) in pairs{
            let(aa,bb,ab)=(dot(a[i],a[i]),dot(a[j],a[j]),dot(a[i],a[j]));
            if aa==0.||bb==0.||ab.abs()<=1e-14*(aa*bb).sqrt(){continue;}
            let tau=(bb-aa)/(2.*ab);
            let t=if tau>=0.{1./(tau+tau.hypot(1.))}else{-1./(-tau+tau.hypot(1.))};
            let c=1./(1.+t*t).sqrt();let s=t*c;
            for x in [&mut a,&mut v]{
                let(l,r)=(x[i],x[j]);
                x[i]=std::array::from_fn(|k|c*l[k]-s*r[k]);x[j]=std::array::from_fn(|k|s*l[k]+c*r[k]);
            }
            changed=true;
        }
        if !changed{break;}
    }
    let mut order=[0,1,2];order.sort_by(|&i,&j|norm(a[j]).total_cmp(&norm(a[i])));
    let mut s:V3=order.map(|i|norm(a[i]));let mut u=[ZERO;3];
    let cutoff=s[0]*1e-12;
    for (i,&j) in order.iter().enumerate(){
        if s[i]>cutoff{
            u[i]=scale(a[j],1./s[i]);
        }else{
            s[i]=0.;
            let mut best=ZERO;
            for mut axis in AXES{
                for old in &u[..i]{axis=sub(axis,scale(*old,dot(axis,*old)));}
                if norm(axis)>norm(best){best=axis;}
            }
            if norm(best)<1e-12{return Err("SVD nullspace basis failure".into());}
            u[i]=unit(best);
        }
        for j in 0..i{if dot(u[i],u[j]).abs()>1e-8{return Err("SVD did not converge".into());}}
    }
    Ok((from_columns(u),s,from_columns(order.map(|i|v[i]))))
}
fn combine_color(mode:&str,c:[f32;4])->R<[f32;4]>{
    let[h,s,x,a]=c;
    if mode=="RGB"{return Ok(c);}
    let h6=6.*h;
    let basis=[(h6-3.).abs()-1.,2.-(h6-2.).abs(),2.-(h6-4.).abs()].map(|v|v.clamp(0.,1.));
    let rgb=match mode{
        "HSV"=>basis.map(|v|((v-1.)*s+1.)*x),
        "HSL"=>basis.map(|v|(v-0.5)*(1.-(2.*x-1.).abs())*s+x),
        _=>return Err(format!("invalid color mode {mode}"))
    };
    Ok([rgb[0],rgb[1],rgb[2],a])
}
fn separate_color(mode:&str,c:[f32;4])->R<[f32;4]>{
    let[r,g,b,a]=c;
    if mode=="RGB"{return Ok(c);}
    let hi=r.max(g).max(b);let lo=r.min(g).min(b);let d=hi-lo;
    let hue=if d==0.{0.}else{
        let h=if hi==r{(g-b)/d+if g<b{6.}else{0.}}else if hi==g{(b-r)/d+2.}else{(r-g)/d+4.};
        h/6.
    };
    match mode{
        "HSV"=>Ok([hue,d/(hi+1e-20),hi,a]),
        "HSL"=>{let l=((hi+lo)/2.).min(1.);let s=if d==0.{0.}else if l>0.5{d/(2.-hi-lo)}else{d/(hi+lo)};Ok([hue,s,l,a])},
        _=>Err(format!("invalid color mode {mode}"))
    }
}
fn out_vec(a:V3)->R<V>{Ok(V::Vec3(checked_arr(a)?))}
fn out_q(a:Q)->R<V>{Ok(V::Quat(checked_arr(a)?))}
fn out_m(a:M)->R<V>{Ok(V::Matrix4(checked_arr(a)?))}
fn out_f(x:f64)->R<V>{Ok(V::Float(checked(x)?))}
fn out_color(a:[f32;4])->R<V>{if a.iter().all(|x|x.is_finite()){Ok(V::Color(a))}else{Err("nonfinite color result".into())}}
fn output_error(s:&str)->R<V>{Err(format!("invalid output socket {s}"))}
const NODES:&[&str]=&["FunctionNodeCombineColor","FunctionNodeSeparateColor","FunctionNodeCombineMatrix","FunctionNodeSeparateMatrix",
    "FunctionNodeMatrixDeterminant","FunctionNodeInvertMatrix","FunctionNodeMatrixMultiply","FunctionNodeTransposeMatrix","FunctionNodeMatrixSVD",
    "FunctionNodeProjectPoint","FunctionNodeTransformPoint","FunctionNodeTransformDirection","FunctionNodeCombineTransform","FunctionNodeSeparateTransform",
    "FunctionNodeAxisAngleToRotation","FunctionNodeEulerToRotation","FunctionNodeQuaternionToRotation","FunctionNodeInvertRotation",
    "FunctionNodeRotateVector","FunctionNodeRotationToAxisAngle","FunctionNodeRotationToEuler","FunctionNodeRotationToQuaternion",
    "FunctionNodeAlignEulerToVector","FunctionNodeAlignRotationToVector","FunctionNodeAxesToRotation","FunctionNodeRotateEuler","FunctionNodeRotateRotation",
    "FunctionNodeInputSpecialCharacters","FunctionNodeInputBool","FunctionNodeInputInt","FunctionNodeInputString",
    "FunctionNodeInputColor","FunctionNodeInputRotation","FunctionNodeInputVector"];
pub(crate) fn route(node:&str,p:&Inputs)->Option<V>{
    if !NODES.contains(&node){return None;}
    Some(eval(node,p).unwrap_or_else(V::InvalidInput))
}
fn eval(node:&str,p:&Inputs)->R<V>{
    let o=text(p,"Output","")?;
    match node{
        "FunctionNodeCombineColor"=>{
            let c=[f(p,"Red",0.)? as f32,f(p,"Green",0.)? as f32,f(p,"Blue",0.)? as f32,f(p,"Alpha",1.)? as f32];
            out_color(combine_color(text(p,"Mode","RGB")?,c)?)
        }
        "FunctionNodeSeparateColor"=>{
            let c=match p.get("Color"){None=>[0.,0.,0.,1.],Some(V::Color(c))=>*c,_=>return Err("Color socket must be color".into())};
            if !c.iter().all(|x|x.is_finite()){return Err("nonfinite color input".into());}
            let x=separate_color(text(p,"Mode","RGB")?,c)?;
            let index=match o{""|"Red"|"Hue"=>0,"Green"|"Saturation"=>1,"Blue"|"Value"|"Lightness"=>2,"Alpha"=>3,_=>return output_error(o)};
            out_f(x[index] as f64)
        }
        "FunctionNodeCombineMatrix"=>{
            let mut m=IDM;
            for c in 0..4{
                // Retain legacy column-vector input without losing any of the
                // actual 16 scalar identifiers.
                if p.contains_key(&format!("Column {}",c+1)){
                    let v=vec(p,&format!("Column {}",c+1),ZERO)?;
                    for r in 0..3{m[4*r+c]=v[r];}
                }
                for r in 0..4{let k=format!("Column {} Row {}",c+1,r+1);m[4*r+c]=f(p,&k,m[4*r+c])?;}
            }
            out_m(m)
        }
        "FunctionNodeSeparateMatrix"=>{
            let m=matrix(p,"Matrix")?;
            if o.is_empty(){return out_vec([m[0],m[4],m[8]]);}
            for c in 0..4{for r in 0..4{if o==format!("Column {} Row {}",c+1,r+1){return out_f(m[4*r+c]);}}}
            output_error(o)
        }
        "FunctionNodeMatrixDeterminant"=>out_f(determinant_inverse(matrix(p,"Matrix")?).0),
        "FunctionNodeInvertMatrix"=>{
            let(_,m)=determinant_inverse(matrix(p,"Matrix")?);
            match o{""|"Matrix"=>out_m(m.unwrap_or(IDM)),"Invertible"=>Ok(V::Bool(m.is_some())),_=>output_error(o)}
        }
        "FunctionNodeMatrixMultiply"=>out_m(mat_mul(matrix(p,"Matrix")?,matrix(p,"Matrix_001")?)),
        "FunctionNodeTransposeMatrix"=>{let m=matrix(p,"Matrix")?;out_m(std::array::from_fn(|i|m[4*(i%4)+i/4]))}
        "FunctionNodeMatrixSVD"=>{
            let(u,s,v)=svd(matrix(p,"Matrix")?)?;
            match o{""|"S"=>out_vec(s),"U"=>out_m(u),"V"=>out_m(v),_=>output_error(o)}
        }
        "FunctionNodeProjectPoint"|"FunctionNodeTransformPoint"|"FunctionNodeTransformDirection"=>{
            let v=if node=="FunctionNodeTransformDirection"&&p.contains_key("Direction"){vec(p,"Direction",ZERO)?}else{vec(p,"Vector",ZERO)?};
            out_vec(project_or_transform(matrix(p,"Transform")?,v,node)?)
        }
        "FunctionNodeCombineTransform"=>{
            let(t,r,s)=(vec(p,"Translation",ZERO)?,q(p,"Rotation")?,vec(p,"Scale",[1.;3])?);
            let mut m=q_matrix(r);
            for j in 0..3{for i in 0..3{m[4*i+j]*=s[j];}m[4*j+3]=t[j];}
            out_m(m)
        }
        "FunctionNodeSeparateTransform"=>{
            let m=matrix(p,"Transform")?;let c=columns(m);
            match o{""|"Translation"=>out_vec([m[3],m[7],m[11]]),"Scale"=>out_vec(c.map(norm)),
                "Rotation"=>out_q(q_euler(matrix_euler(from_columns(c.map(unit))))),_=>output_error(o)}
        }
        "FunctionNodeAxisAngleToRotation"=>out_q(q_axis(vec(p,"Axis",AXES[2])?,f(p,"Angle",0.)?)),
        "FunctionNodeEulerToRotation"=>out_q(q_euler(vec(p,"Euler",ZERO)?)),
        "FunctionNodeQuaternionToRotation"=>out_q(q_unit([f(p,"W",1.)?,f(p,"X",0.)?,f(p,"Y",0.)?,f(p,"Z",0.)?])),
        "FunctionNodeInvertRotation"=>out_q(q_conj(q(p,"Rotation")?)),
        "FunctionNodeRotateVector"=>out_vec(q_rotate(q(p,"Rotation")?,vec(p,"Vector",ZERO)?)),
        "FunctionNodeRotationToAxisAngle"=>{
            let q=q(p,"Rotation")?;let v=[q[1],q[2],q[3]];let n=norm(v);let angle=2.*n.atan2(q[0]);
            match o{""|"Axis"=>out_vec(if n<=1e-17{if q[0]<0.{scale(AXES[1],-1.)}else{AXES[1]}}else{unit(v)}),"Angle"=>out_f(if n<=1e-17{0.}else{angle}),_=>output_error(o)}
        }
        "FunctionNodeRotationToEuler"=>out_vec(matrix_euler(q_matrix(q(p,"Rotation")?))),
        "FunctionNodeRotationToQuaternion"=>{
            let q=q(p,"Rotation")?;
            match o{""=>out_q(q),"W"=>out_f(q[0]),"X"=>out_f(q[1]),"Y"=>out_f(q[2]),"Z"=>out_f(q[3]),_=>output_error(o)}
        }
        "FunctionNodeAlignEulerToVector"|"FunctionNodeAlignRotationToVector"=>{
            let euler=node=="FunctionNodeAlignEulerToVector";
            let main=axis_index(text(p,"Axis","Z")?)?;
            let pivot=match text(p,"Pivot Axis","AUTO")?{"AUTO"=>None,s=>Some(axis_index(s)?)};
            let v=vec(p,"Vector",AXES[2])?;
            let factor=f(p,"Factor",1.)?;
            if euler{
                let raw=vec(p,"Rotation",ZERO)?;
                if v==ZERO||pivot==Some(main){out_vec(raw)}else{out_vec(matrix_euler(q_matrix(align(q_euler(raw),main,pivot,v,factor))))}
            }else{out_q(align(q(p,"Rotation")?,main,pivot,v,factor))}
        }
        "FunctionNodeAxesToRotation"=>{
            let main=axis_index(text(p,"Primary Axis Mode","Z")?)?;
            let secondary=axis_index(text(p,"Secondary Axis Mode","X")?)?;
            out_q(axes_rotation(main,secondary,vec(p,"Primary Axis",AXES[2])?,vec(p,"Secondary Axis",AXES[0])?))
        }
        "FunctionNodeRotateEuler"=>{
            let a=q_euler(vec(p,"Rotation",ZERO)?);
            let b=match text(p,"Rotation Type","EULER")?{"EULER"=>q_euler(vec(p,"Rotate By",ZERO)?),"AXIS_ANGLE"=>q_axis(vec(p,"Axis",AXES[2])?,f(p,"Angle",0.)?),s=>return Err(format!("invalid Euler rotation type {s}"))};
            let q=match text(p,"Space","OBJECT")?{"OBJECT"=>q_mul(b,a),"LOCAL"=>q_mul(a,b),s=>return Err(format!("invalid Euler rotation space {s}"))};
            out_vec(matrix_euler(q_matrix(q)))
        }
        "FunctionNodeRotateRotation"=>{
            let(a,b)=(q(p,"Rotation")?,q(p,"Rotate By")?);
            match text(p,"Rotation Space","GLOBAL")?{"GLOBAL"=>out_q(q_mul(b,a)),"LOCAL"=>out_q(q_mul(a,b)),s=>Err(format!("invalid rotation space {s}"))}
        }
        "FunctionNodeInputBool"=>match p.get("Value"){None=>Ok(V::Bool(false)),Some(V::Bool(x))=>Ok(V::Bool(*x)),_=>Err("Boolean constant expects bool".into())},
        "FunctionNodeInputInt"=>match p.get("Value"){None=>Ok(V::Int(0)),Some(V::Int(x))if i32::try_from(*x).is_ok()=>Ok(V::Int(*x)),_=>Err("Integer constant expects signed 32-bit Int".into())},
        "FunctionNodeInputString"=>{let s=text(p,"Value","")?;if s.len()>1_000_000{Err("string constant exceeds byte budget".into())}else{Ok(V::Text(s.to_owned()))}},
        "FunctionNodeInputColor"=>{
            match p.get("Value"){
                Some(V::Color(c))=>out_color(*c),Some(_)=>Err("Color constant expects Color".into()),
                None=>out_color([f(p,"Red",0.)? as f32,f(p,"Green",0.)? as f32,f(p,"Blue",0.)? as f32,f(p,"Alpha",1.)? as f32])
            }
        }
        "FunctionNodeInputRotation"=>{
            if p.contains_key("Value"){out_q(q(p,"Value")?)}else if p.contains_key("Euler"){out_q(q_euler(vec(p,"Euler",ZERO)?))}else{out_q(q(p,"Rotation")?)}
        }
        "FunctionNodeInputVector"=>{
            if f(p,"Dimensions",3.)?!=3.{return Err("only typed 3D vector constant supported".into());}
            out_vec(vec(p,"Value",ZERO)?)
        }
        "FunctionNodeInputSpecialCharacters"=>match o{""|"Line Break"=>Ok(V::Text("\n".into())),"Tab"=>Ok(V::Text("\t".into())),_=>output_error(o)},
        _=>Err("function not implemented".into())
    }
}

