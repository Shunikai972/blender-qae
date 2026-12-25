use aether_math::Mat4;
use aether_rigging::task_ik::{Joint,PositionTask,solve};
fn task()->PositionTask{PositionTask{root_world:Mat4::IDENTITY,tip_local:[0.,1.,0.],target_world:[1.,0.,0.],iterations:500,tolerance:1e-7,damping:0.05,max_step:0.2}}
fn joint()->Joint{Joint{rest_local:Mat4::IDENTITY,axis:[0.,0.,1.],initial:0.1,min:-2.,max:2.}}
#[test]
fn explicit_dls_task_converges_within_limit(){
 let s=solve(&[joint()],task()).unwrap();
 assert!(s.reached);assert!(s.residual<=1e-7);assert!((s.angles[0]+std::f64::consts::FRAC_PI_2).abs()<1e-6);
}
#[test]
fn hard_limit_reports_unreached_target_not_false_success(){
 let j=Joint{min:-0.1,max:0.1,..joint()};let s=solve(&[j],task()).unwrap();
 assert!(!s.reached&&s.residual>1.0);assert!(s.angles[0]>=j.min&&s.angles[0]<=j.max);
}
#[test]
fn malformed_ik_inputs_fail_closed(){
 assert!(solve(&[],task()).is_err());
 assert!(solve(&[Joint{axis:[0.;3],..joint()}],task()).is_err());
 assert!(solve(&[Joint{min:2.,max:1.,..joint()}],task()).is_err());
 assert!(solve(&[joint()],PositionTask{target_world:[f64::NAN,0.,0.],..task()}).is_err());
 assert!(solve(&[joint()],PositionTask{damping:0.,..task()}).is_err());
}
 
#[test]
fn three_dimensional_revolute_task_can_reach_generated_endpoint(){
 use aether_math::Vec3;
 let lengths=[0.,1.0,0.8];let axes=[[1.,0.,0.],[0.,0.,1.],[0.,1.,0.]];
 let goal=[0.25,0.4,-0.3];let initial=[0.1,0.2,-0.15];
 let mut m=Mat4::IDENTITY;
 let joints=std::array::from_fn::<_,3,_>(|i|Joint{
     rest_local:Mat4::from_translation(Vec3::new(0.,lengths[i],0.)),axis:axes[i],initial:initial[i],min:-1.3,max:1.3});
 for (j,a) in joints.iter().zip(goal){
    let e=Vec3::from_array(j.axis)*a;
    m=m.mul_mat(j.rest_local).mul_mat(Mat4::from_trs(Vec3::ZERO,e,Vec3::ONE));
 }
 let tip=[0.12,0.5,0.15];let target=m.transform_point(Vec3::from_array(tip)).to_array();
 let s=solve(&joints,PositionTask{tip_local:tip,target_world:target,..task()}).unwrap();
 assert!(s.reached, "residual {}",s.residual);assert!(s.residual<1e-7);
}
