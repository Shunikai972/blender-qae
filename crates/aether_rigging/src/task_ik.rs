//! Bounded position-task inverse kinematics with a damped Jacobian.
//! This is an explicit rigid revolute-chain task, not a complete iTaSC engine.
use aether_core::AetherError;
use aether_math::{Mat4,Vec3};
#[derive(Clone,Copy,Debug)]
pub struct Joint {
    pub rest_local:Mat4,
    pub axis:[f64;3],
    pub initial:f64,
    pub min:f64,
    pub max:f64,
}
#[derive(Clone,Copy,Debug)]
pub struct PositionTask {
    pub root_world:Mat4,
    pub tip_local:[f64;3],
    pub target_world:[f64;3],
    pub iterations:usize,
    pub tolerance:f64,
    /// Maximum damping. Reduced continuously close to the target to avoid slow asymptotic convergence.
    pub damping:f64,
    pub max_step:f64,
}
#[derive(Clone,Debug)]
pub struct Solution {
    pub angles:Vec<f64>,pub matrices:Vec<Mat4>,pub points:Vec<[f64;3]>,
    pub residual:f64,pub iterations:usize,pub reached:bool,
}
fn bad()->AetherError{AetherError::InvalidInput("Invalid rigid IK task or joint".into())}
fn rigid(m:Mat4)->bool{
    if m.m.iter().flatten().any(|v|!v.is_finite())||m.m[3]!=[0.,0.,0.,1.]{return false;}
    let v:[Vec3;3]=std::array::from_fn(|i|m.transform_vector([Vec3::X,Vec3::Y,Vec3::Z][i]));
    (m.determinant_3x3()-1.).abs()<1e-6&&(0..3).all(|i|(0..3).all(|j|(v[i].dot(v[j])-if i==j{1.}else{0.}).abs()<1e-6))
}
fn rotation(axis:Vec3,a:f64)->Mat4{
    let [x,y,z]=axis.to_array();let(s,c)=a.sin_cos();let u=1.-c;
    Mat4{m:[[c+x*x*u,x*y*u-z*s,x*z*u+y*s,0.],[y*x*u+z*s,c+y*y*u,y*z*u-x*s,0.],
       [z*x*u-y*s,z*y*u+x*s,c+z*z*u,0.],[0.,0.,0.,1.]]}
}
struct Kinematics{world:Vec<Mat4>,origins:Vec<Vec3>,axes:Vec<Vec3>,end:Vec3}
fn forward(q:&[f64],joints:&[Joint],axes:&[Vec3],task:&PositionTask)->Kinematics{
    let mut parent=task.root_world;let mut world=Vec::with_capacity(joints.len());
    let mut origins=vec![];let mut world_axes=vec![];
    for (i,j) in joints.iter().enumerate(){
        let base=parent.mul_mat(j.rest_local);
        origins.push(base.transform_point(Vec3::ZERO));world_axes.push(base.transform_vector(axes[i]));
        parent=base.mul_mat(rotation(axes[i],q[i]));world.push(parent);
    }
    Kinematics{world,origins,axes:world_axes,end:parent.transform_point(Vec3::from_array(task.tip_local))}
}
// The DLS normal matrix is symmetric positive definite with positive damping.
// Cholesky solve avoids the determinant cut-off of generic affine inversion for
// nearly rank-deficient Jacobians (including planar chains in 3D).
fn solve_spd(a:[[f64;3];3],e:Vec3)->Result<Vec3,AetherError>{
    let mut l=[[0.0_f64;3];3];
    for i in 0..3{for j in 0..=i{
        let d=a[i][j]-(0..j).map(|k|l[i][k]*l[j][k]).sum::<f64>();
        l[i][j]=if i==j{if d<=0.||!d.is_finite(){return Err(bad());}d.sqrt()}else{d/l[j][j]};
    }}
    let e=e.to_array();let mut y=[0.;3];let mut x=[0.;3];
    for i in 0..3{y[i]=(e[i]-(0..i).map(|j|l[i][j]*y[j]).sum::<f64>())/l[i][i];}
    for i in (0..3).rev(){x[i]=(y[i]-(i+1..3).map(|j|l[j][i]*x[j]).sum::<f64>())/l[i][i];}
    if x.iter().any(|v|!v.is_finite()){return Err(bad());}Ok(Vec3::from_array(x))
}
pub fn solve(joints:&[Joint],task:PositionTask)->Result<Solution,AetherError>{
    if joints.is_empty()||joints.len()>512||task.iterations==0||task.iterations>10_000||!rigid(task.root_world)
        ||!task.tolerance.is_finite()||task.tolerance<=0.||!task.damping.is_finite()||task.damping<=0.
        ||!task.max_step.is_finite()||task.max_step<=0.||task.max_step>std::f64::consts::PI
        ||task.tip_local.iter().chain(&task.target_world).any(|x|!x.is_finite()){
        return Err(bad());
    }
    let mut axes=vec![];let mut angles=vec![];
    for j in joints{
        if !rigid(j.rest_local)||!j.initial.is_finite()||!j.min.is_finite()||!j.max.is_finite()
            ||j.min>j.max||j.axis.iter().any(|v|!v.is_finite()){return Err(bad());}
        axes.push(Vec3::from_array(j.axis).try_normalize().ok_or_else(bad)?);angles.push(j.initial.clamp(j.min,j.max));
    }
    let target=Vec3::from_array(task.target_world);
    let mut fk=forward(&angles,joints,&axes,&task);let mut residual=(target-fk.end).length();let mut iter=0;
    for _ in 0..task.iterations {
        if residual<=task.tolerance{break;}iter+=1;
        // J's i-th column is world joint axis crossed with lever arm.
        let jac=fk.axes.iter().zip(&fk.origins).map(|(&axis,&origin)|axis.cross(fk.end-origin).to_array()).collect::<Vec<_>>();
        let lambda=task.damping.min(residual.max(task.tolerance).sqrt().max(task.damping.min(1e-6)));
        let mut a=[[0.;3];3];
        for i in 0..3{for j in 0..3{
            a[i][j]=jac.iter().map(|p|p[i]*p[j]).sum::<f64>()+if i==j{lambda*lambda}else{0.};
        }}
        let e=target-fk.end;
        // DLS pseudoinverse: delta = J^T (J J^T + lambda^2 I)^-1 e.
        let delta_task=solve_spd(a,e)?;
        let mut step=jac.iter().map(|p|Vec3::from_array(*p).dot(delta_task)).collect::<Vec<_>>();
        let size=step.iter().map(|v|v.abs()).fold(0.,f64::max);
        if !size.is_finite(){return Err(bad());}
        if size>task.max_step{for s in &mut step{*s*=task.max_step/size;}}
        let mut scale=1.;let mut advance=None;
        for _ in 0..16{
            let q=angles.iter().zip(&step).zip(joints).map(|((&a,&s),j)|(a+s*scale).clamp(j.min,j.max)).collect::<Vec<_>>();
            let k=forward(&q,joints,&axes,&task);let r=(target-k.end).length();
            if r<residual&&residual-r>8.*f64::EPSILON*residual.max(1e-12) {advance=Some((q,k,r));break;}scale*=0.5;
        }
        let Some((q,k,r))=advance else{break;};
        angles=q;fk=k;residual=r;
    }
    if !residual.is_finite(){return Err(bad());}
    let mut points=fk.origins.iter().copied().map(Vec3::to_array).collect::<Vec<_>>();points.push(fk.end.to_array());
    Ok(Solution{angles,matrices:fk.world,points,residual,iterations:iter,reached:residual<=task.tolerance})
}
