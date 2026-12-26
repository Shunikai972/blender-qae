#![forbid(unsafe_code)]
//! Diagnostic closed-surface correction. Keep production on every failed gate.
use aether_geometry::{Mesh,Face,TopologyGraph,quad_remesh::quad_remesh_orientation_trial_acceptable as accepts};
use serde_json::{Value,json};
fn decode(v:&Value)->Mesh {
    let faces:Vec<Vec<u32>>=serde_json::from_value(v["f"].clone()).unwrap();
    let points:Vec<[f64;3]>=serde_json::from_value(v["p"].clone()).unwrap();
    assert!(faces.iter().all(|f| f.len()==4 && f.iter().all(|&i|(i as usize)<points.len())));
    Mesh::new("probe",points,faces.into_iter().map(|vertices|Face{vertices,material_index:0,smooth:true}).collect())
}
fn periodic_grid(src:&Mesh,target:usize)->Option<Mesh>{
    let n=src.vertices.len();
    let w=*src.faces.first()?.vertices.get(1)? as usize;
    if w<3 || n%w!=0 || n/w<3 || src.faces.len()!=n {return None}
    let h=n/w;
    let quad=|i:usize,j:usize,r:usize,c:usize|{
        let at=|x:usize,y:usize| ((x%r)*c+y%c) as u32;
        vec![at(i,j),at(i+1,j),at(i+1,j+1),at(i,j+1)]
    };
    if src.faces.iter().enumerate().any(|(k,f)|f.vertices!=quad(k/w,k%w,h,w)){return None}
    let edge=|a:usize,b:usize| (0..3).map(|d|(src.vertices[a][d]-src.vertices[b][d]).powi(2)).sum::<f64>().sqrt();
    let u:f64=(0..n).map(|k|edge(k,(k+w)%n)).sum::<f64>()/w as f64;
    let v:f64=(0..n).map(|k|edge(k,k/w*w+(k+1)%w)).sum::<f64>()/h as f64;
    let cost=|r:usize| (u*(target/r)as f64/(v*r as f64)).ln().abs();
    let r=(3..=h).filter(|&x|target%x==0 && (3..=w).contains(&(target/x)))
        .min_by(|&a,&b|cost(a).total_cmp(&cost(b)))?;
    let c=target/r;
    let mut points=Vec::with_capacity(target);
    let mut faces=Vec::with_capacity(target);
    for i in 0..r {for j in 0..c {
        let x=(i*h) as f64/r as f64;
        let y=(j*w) as f64/c as f64;
        let q=quad(x as usize,y as usize,h,w);
        let (a,b)=(x.fract(),y.fract());
        let weights=[(1.-a)*(1.-b),a*(1.-b),a*b,(1.-a)*b];
        points.push(std::array::from_fn(|d|(0..4).map(|k|src.vertices[q[k] as usize][d]*weights[k]).sum()));
        faces.push(Face{vertices:quad(i,j,r,c),material_index:0,smooth:true});
    }}
    Some(Mesh::new("periodic",points,faces))
}
fn main(){
    let input:Value=serde_json::from_reader(std::io::stdin()).unwrap();
    let (src,base,trial)=(decode(&input["source"]),decode(&input["base"]),decode(&input["trial"]));
    let target=input["source"]["target"].as_u64().unwrap() as usize;
    for mesh in [&src,&base,&trial] {
        let t=TopologyGraph::from_mesh(mesh);
        assert!(t.is_watertight_manifold() && t.connected_components==1);
    }
    let timer=std::time::Instant::now();
    let trial=periodic_grid(&src,target).unwrap_or(trial);
    let ratio=src.signed_volume()/trial.signed_volume();
    assert!(ratio.is_finite()&&ratio>0.);
    let center:[f64;3]=std::array::from_fn(|i|trial.vertices.iter().map(|p|p[i]).sum::<f64>()/trial.vertices.len() as f64);
    let mut result=base.clone();
    let mut accepted=None;
    // Backtrack a uniform scale about the centroid. All exact edge ratios are invariant.
    for step in 0..8 {
        let scale=(1.+(ratio-1.)*0.5_f64.powi(step)).cbrt();
        let mut candidate=trial.clone();
        for p in &mut candidate.vertices {for j in 0..3{p[j]=center[j]+(p[j]-center[j])*scale;}}
        candidate.recompute_normals();
        if accepts(&src,&base,&candidate,target){
            accepted=Some(scale);
            result=candidate;
            break
        }
    }
    println!("{}",json!({"p":result.vertices,"f":result.faces.iter().map(|f|&f.vertices).collect::<Vec<_>>(),
        "seconds":timer.elapsed().as_secs_f64(),"scale":accepted,"ratio":ratio,
        "signed_volumes":[src.signed_volume(),base.signed_volume(),trial.signed_volume(),result.signed_volume()]}));
}
