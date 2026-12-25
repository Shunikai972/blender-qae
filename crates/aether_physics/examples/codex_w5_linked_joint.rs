use aether_physics::rigid3d::*;
fn body(shape:RigidShape3D,mass:f64,p:[f64;3])->RigidBody3D{RigidBody3D{shape,mass,position:p,orientation:[0.,0.,0.,1.],velocity:[0.;3],angular_velocity:[0.;3],restitution:0.,friction:0.6,linear_damping:0.05,angular_damping:0.1}}
fn main()->Result<(),Box<dyn std::error::Error>>{
 let fixed=body(RigidShape3D::Sphere{radius:0.2},0.,[0.,0.,2.]);let b=body(RigidShape3D::Box{half:[0.1,0.1,0.3]},1.,[0.,0.,1.6]);
 let mut w=RigidWorld3D{bodies:vec![fixed,b],joints:vec![BallJoint3D{a:0,b:1,anchor_a:[0.,0.,-0.1],anchor_b:[0.,0.,0.3],compliance:0.,disable_collisions_between_linked_bodies:true}],gravity:[0.,0.,-9.81],ground_z:None,frame:0};
 println!("1 0 0 1.6 0 0");
 for frame in 2..=30{let r=w.step(RigidSettings3D{dt:1./24.,minimum_substeps:8,..Default::default()},&[])?;let p=w.bodies[1].position;println!("{frame} {} {} {} {} {}",p[0],p[1],p[2],r.max_joint_error_m,r.contacts)}
 Ok(())
}
