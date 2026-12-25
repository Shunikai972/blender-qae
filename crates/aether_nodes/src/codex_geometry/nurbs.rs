//! Rational B-spline evaluation at each *nonzero* knot interval. Endpoints of
//! uniform unclamped curves are not, in general, their end control points.
use aether_geometry::{AttributeValues as A,Mesh};

pub(super) fn evaluate(m:&Mesh,cyclic:bool,order:usize,resolution:usize,mode:i32,custom:Option<&A>,weight:Option<&A>)->Option<Mesh>{
    let n=m.vertices.len();let degree=order.checked_sub(1)?;if order<2||order>6{return None}
    if n<order{let mut o=m.clone();if o.edges.is_empty(){o.edges=(1..n as u32).map(|i|[i-1,i]).collect();}return Some(o)}
    let count=n.checked_add(if cyclic{degree}else{0})?;
    let knot_len=count.checked_add(order)?;if knot_len>1_000_012{return None}
    let mut knots=vec![0.;knot_len];
    if let Some(attr)=custom{
        let A::Float(v)=attr else{return None};if v.len()!=n+order{return None}
        for(i,&t)in v.iter().enumerate(){knots[i]=t as f64;}
        if cyclic{let shift=knots[v.len()-1]-knots[degree];for j in 0..degree{knots[v.len()+j]=knots[order+j]+shift;}}
    }else{
        let endpoint=matches!(mode,1|3);let bezier=matches!(mode,2|3);
        if !(0..=3).contains(&mode){return None}
        if bezier&&((mode==2&&n<=order)||(cyclic&&n%degree!=0)){return Some(m.clone())}
        let rep=if bezier{degree}else{1};let mut remaining=if endpoint{order-usize::from(cyclic)}else if bezier{2.min(rep)}else{1};
        let tail=if cyclic{2*order-1}else if endpoint{order}else{0};
        let start=usize::from(endpoint&&cyclic);let mut current=start as f64;
        for t in &mut knots[start..knot_len-tail]{*t=current;remaining-=1;if remaining==0{current+=1.;remaining=rep;}}
        for i in 0..tail{knots[knot_len-tail+i]=current+knots[i]-knots[0];}
    }
    if knots.iter().any(|t|!t.is_finite())||knots.windows(2).any(|s|s[1]<s[0]){return None}
    let weights=match weight{None=>None,Some(A::Float(w)) if w.len()==n&&w.iter().all(|x|x.is_finite())=>Some(w),_=>return None};
    let spans:Vec<_>=(degree..count).filter(|&j|knots[j+1]>knots[j]).collect();
    let num=spans.len().checked_mul(resolution)?.checked_add(usize::from(!cyclic))?;
    if spans.is_empty()||num>1_000_000{return None}
    // The pinned implementation samples each interval in f32, then builds
    // normalized rational basis weights. A mathematically equivalent f64
    // de Boor recurrence is observably different near the periodic seam.
    let knots: Vec<f32> = knots.into_iter().map(|x|x as f32).collect();
    let eval=|span:usize,u:f32| {
        let mut basis=[0.0f32;6];let mut left=[0.0f32;6];let mut right=[0.0f32;6];
        basis[0]=1.;
        for j in 1..=degree {
            left[j]=u-knots[span+1-j];right[j]=knots[span+j]-u;
            let mut carry=0.;
            for k in 0..j {
                let divisor=right[k+1]+left[j-k];
                if divisor==0. {return None;}
                let ratio=basis[k]/divisor;
                basis[k]=carry+right[k+1]*ratio;
                carry=left[j-k]*ratio;
            }
            basis[j]=carry;
        }
        let mut sum=[0.0f32;3];let mut total=0.0f32;
        for (j,&b) in basis[..order].iter().enumerate() {
            let i=(span-degree+j)%n;
            let w=b*weights.map_or(1.,|ws|ws[i]);
            for (dst,&v) in sum.iter_mut().zip(&m.vertices[i]){*dst+=v as f32*w;}
            total+=w;
        }
        if !total.is_finite()||total<=0.{return None;}
        let inv=total.recip();
        let value=sum.map(|x|(x*inv) as f64);
        value.iter().all(|x|x.is_finite()).then_some(value)
    };
    let mut verts=Vec::with_capacity(num);
    for &s in &spans {
        let step=(knots[s+1]-knots[s])/resolution as f32;
        for j in 0..resolution{verts.push(eval(s,knots[s]+j as f32*step)?);}
    }
    if !cyclic{let &s=spans.last()?;verts.push(eval(s,knots[s+1])?);}
    let mut result=Mesh::new(&m.name,verts,vec![]);result.edges=(1..num as u32).map(|i|[i-1,i]).collect();if cyclic{result.edges.push([num as u32-1,0])};Some(result)
}
