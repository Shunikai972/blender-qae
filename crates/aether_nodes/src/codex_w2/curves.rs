#![forbid(unsafe_code)]
//! One spline per generator. Bezier geometry retains control points for downstream editing.
use super::{int,scalar,text,vector,P,R,V};
use aether_geometry::{Mesh,CustomAttribute,AttributeValues as A};
use aether_math::Vec3 as D;
use std::f64::consts::TAU;

pub(crate) fn handles(id:&str)->bool {
    matches!(id,"GeometryNodeCurvePrimitiveLine"|"GeometryNodeCurvePrimitiveCircle"|
        "GeometryNodeCurvePrimitiveQuadrilateral"|"GeometryNodeCurvePrimitiveBezierSegment"|"GeometryNodeCurveArc")
}

fn spline(name:&str, pts:Vec<D>, cyclic:bool)->R<V>{
    let n=pts.len() as u32;
    let verts:Vec<_>=pts.into_iter().map(|p|p.to_array().map(|x|x as f32 as f64)).collect();
    if verts.iter().flatten().any(|x|!x.is_finite()){return Err("nonfinite spline".into())}
    let mut m=Mesh::new(name,verts,vec![]);
    m.edges=(1..n).map(|i|[i-1,i]).collect();
    if cyclic && n>2 {m.edges.push([n-1,0]);}
    Ok(V::Geometry(m))
}

pub(super) fn generate(id:&str,p:&P)->R<V>{
    let v=|k:&str,d:D|vector(p,k,d.to_array().map(|x|x as f32)).map(|a|D::from_array(a.map(f64::from)));
    let f=|k:&str,d:f32|scalar(p,k,d).map(f64::from);
    let flag=|k:&str|match p.get(k){
        None=>Ok(false),Some(V::Bool(b))=>Ok(*b),_=>Err(format!("expected boolean {k}"))
    };
    let output=text(p,"Output","Curve")?;
    let geometry=matches!(output,"Curve"|"Geometry");
    let mode=text(p,"Mode","")?;
    let invalid=||Err("unsupported curve mode or output".into());
    let z=D::ZERO;
    let xy=|x,y|D::new(x,y,0.);
    match id {
        "GeometryNodeCurvePrimitiveLine" if geometry=>{
            let a=v("Start",z)?;
            let b=match mode{
                ""|"POINTS"=>v("End",D::Z)?,
                "DIRECTION"=>a+v("Direction",D::Z)?.normalize()*f("Length",1.)?,
                _=>return invalid(),
            };
            spline("CurveLine",vec![a,b],false)
        }
        "GeometryNodeCurvePrimitiveBezierSegment" if geometry=>{
            let a=v("Start",-D::X)?;
            let b=v("End",D::X)?;
            let mut r=v("Start Handle",xy(-0.5,0.5))?;
            let mut l=v("End Handle",z)?;
            match mode{
                ""|"POSITION"=>{},
                "OFFSET"=>{r=a+r;l=b+l;},
                _=>return invalid(),
            }
            let res=int(p,"Resolution",16)?.max(1);
            if res>1024{return Err("Bezier resolution exceeds evaluator limit".into())}
            let V::Geometry(mut m)=spline("Bezier",vec![a,b],false)? else{unreachable!()};
            for (name,value) in [("curve_type",1),("resolution",res)]{
                m.custom_attributes.push(CustomAttribute{name:name.into(),domain:"CURVE".into(),values:A::Int(vec![value])});
            }
            for (name,points) in [("handle_left",[a*2.-r,l]),("handle_right",[r,b*2.-l])]{
                let values:Vec<_>=points.iter().map(|x|x.to_array().map(|c|c as f32)).collect();
                if values.iter().flatten().any(|x|!x.is_finite()){return Err("nonfinite handle".into())}
                m.custom_attributes.push(CustomAttribute{name:name.into(),domain:"POINT".into(),values:A::Vec3(values)});
            }
            Ok(V::Geometry(m))
        }
        "GeometryNodeCurvePrimitiveQuadrilateral" if geometry=>{
            let w=f("Width",2.)?.max(0.)/2.;
            let h=f("Height",2.)?.max(0.)/2.;
            let pts=match mode{
                ""|"RECTANGLE"|"PARALLELOGRAM"=>{
                    let o=if mode=="PARALLELOGRAM"{f("Offset",1.)?/2.}else{0.};
                    vec![xy(w+o,h),xy(-w+o,h),xy(-w-o,-h),xy(w-o,-h)]
                },
                "TRAPEZOID"=>{
                    let t=f("Top Width",2.)?.max(0.)/2.;
                    let b=f("Bottom Width",4.)?.max(0.)/2.;
                    let o=f("Offset",1.)?;
                    vec![xy(t+o,h),xy(-t+o,h),xy(-b,-h),xy(b,-h)]
                },
                "KITE"=>vec![xy(0.,-f("Bottom Height",3.)?.max(0.)),xy(w,0.),xy(0.,f("Top Height",1.)?),xy(-w,0.)],
                "POINTS"=>vec![v("Point 1",xy(-1.,-1.))?,v("Point 2",xy(1.,-1.))?,v("Point 3",xy(1.,1.))?,v("Point 4",xy(-1.,1.))?],
                _=>return invalid(),
            };
            spline("Quadrilateral",pts,true)
        }
        "GeometryNodeCurvePrimitiveCircle"|"GeometryNodeCurveArc"=>{
            let arc=id=="GeometryNodeCurveArc";
            let key=if !arc && !p.contains_key("Resolution"){"Vertices"}else{"Resolution"};
            let n=int(p,key,if arc{16}else{32})?.max(if arc{2}else{3});
            if n>100_000{return Err("curve sample budget exceeded".into())}
            let connect=arc && flag("Connect Center")?;
            let invert=arc && flag("Invert Arc")?;
            let mut center=z;
            let mut normal=z;
            let mut radius=0.;
            let mut pts=Vec::with_capacity(n as usize+1);
            let steps=if arc{n-1}else{n} as f64;
            match mode{
                ""|"RADIUS" if geometry=>{
                    radius=f("Radius",1.)?;
                    let start=if arc{f("Start Angle",0.)?}else{0.};
                    let mut sweep=if arc{f("Sweep Angle",(TAU*0.875) as f32)?}else{TAU};
                    if invert{sweep-=TAU}
                    for i in 0..n{
                        let t=start+sweep*i as f64/steps;
                        pts.push(xy(t.cos()*radius,t.sin()*radius));
                    }
                },
                "POINTS"=>{
                    let (a,b,c)=if arc{(v("Start",-D::X)?,v("Middle",D::Y*2.)?,v("End",D::X)?)}
                        else{(v("Point 1",-D::X)?,v("Point 2",D::Y)?,v("Point 3",D::X)?)};
                    let u=b-a;let w=c-a;let cross=u.cross(w);
                    let axis=cross.normalize();
                    normal=if axis.z<0.{-axis}else{axis};
                    if cross.length_sq()==0. || n==2 {
                        if arc{
                            center=(a+c)*0.5;
                            let (ab,ac,bc)=(u.length_sq(),w.length_sq(),(c-b).length_sq());
                            let (p0,p1)=if ab>ac&&ab>bc{(a,b)}else if bc>ab&&bc>ac{(b,c)}else{(a,c)};
                            for i in 0..n{pts.push(p0+(p1-p0)*(i as f64/steps));}
                        }
                    }else{
                        center=a+(w.cross(cross)*u.length_sq()+cross.cross(u)*w.length_sq())/(2.*cross.length_sq());
                        radius=(a-center).length();
                        let (x,y,start,mut sweep)=if arc{
                            let x=a-center;
                            let y=axis.cross(x);
                            let delta=c-center;
                            (x,y,f("Offset Angle",0.)?,delta.dot(y).atan2(delta.dot(x)).rem_euclid(TAU))
                        }else{
                            let y=u.normalize()*radius;
                            (axis.cross(y),y,0.,TAU)
                        };
                        if invert{sweep-=TAU}
                        for i in 0..n{
                            let t=start+sweep*i as f64/steps;
                            pts.push(center+x*t.cos()+y*t.sin());
                        }
                    }
                },
                _=>return invalid(),
            }
            if connect{pts.push(center)}
            match output{
                "Center"=>Ok(V::Vec3(center.to_array())),
                "Normal" if arc=>Ok(V::Vec3(normal.to_array())),
                "Radius" if arc=>Ok(V::Float(radius)),
                "Curve"|"Geometry"=>spline(if arc{"Arc"}else{"Circle"},pts,!arc||connect),
                _=>invalid(),
            }
        }
        _=>invalid(),
    }
}

