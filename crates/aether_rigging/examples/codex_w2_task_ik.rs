use aether_math::{Mat4,Vec3};
use aether_rigging::task_ik::{Joint,PositionTask,solve};
fn main(){
 let inputs=[([-0.65,1.3,0.],[-0.15,0.85],[[-1.4,1.3],[0.2,2.4]]),([0.65,1.3,0.],[0.12,-0.7],[[-1.3,1.4],[-2.4,-0.2]]),
    ([-0.2,1.82,0.],[-0.3,0.7],[[-1.4,1.3],[0.15,2.3]]),([0.,2.8,0.],[-0.1,0.3],[[-1.4,1.3],[-2.,2.]])];
 let mut rows=vec![];
 for (i,(target,initial,limits)) in inputs.into_iter().enumerate(){
    let joints=std::array::from_fn::<_,2,_>(|j|Joint{rest_local:Mat4::from_translation(Vec3::new(0.,if j==0{0.}else{1.1},0.)),axis:[0.,0.,1.],initial:initial[j],min:limits[j][0],max:limits[j][1]});
    let task=PositionTask{root_world:Mat4::IDENTITY,tip_local:[0.,0.8,0.],target_world:target,iterations:1000,tolerance:1e-7,damping:0.05,max_step:0.2};
    let start=std::time::Instant::now();let x=solve(&joints,task).unwrap();let ms=start.elapsed().as_secs_f64()*1000.;
    let matrices=x.matrices.iter().map(|m|m.m).collect::<Vec<_>>();
    rows.push(format!("\"{i}\":{{\"joints\":{:?},\"matrices\":{:?},\"target_error\":{},\"angles\":{:?},\"iterations\":{},\"reached\":{},\"time_ms\":{ms}}}",x.points,matrices,x.residual,x.angles,x.iterations,x.reached));
 }
 println!("{{{}}}",rows.join(","));
}
