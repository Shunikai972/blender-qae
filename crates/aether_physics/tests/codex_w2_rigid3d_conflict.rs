use aether_physics::rigid3d::*;
#[test]
fn incompatible_inner_anchor_remains_unresolved_in_diagnostics(){
 fn body(shape:RigidShape3D,mass:f64,p:[f64;3])->RigidBody3D{RigidBody3D{shape,mass,position:p,orientation:[0.,0.,0.,1.],velocity:[0.;3],angular_velocity:[0.;3],restitution:0.,friction:0.6,linear_damping:0.05,angular_damping:0.1}}
 let fixed=body(RigidShape3D::Sphere{radius:0.2},0.,[0.,0.,2.]);
 let b=body(RigidShape3D::Box{half:[0.1,0.1,0.3]},1.,[0.4,0.,1.5]);
 // Anchor 0.1 m from the sphere center is inside the 0.2 m sphere. Without
 // disabling connected-body collisions, this requests mutually conflicting constraints.
 let mut w=RigidWorld3D{bodies:vec![fixed,b],joints:vec![BallJoint3D{a:0,b:1,anchor_a:[0.,0.,-0.1],anchor_b:[0.,0.,0.3],compliance:0.,disable_collisions_between_linked_bodies:false}],gravity:[0.,0.,-9.81],ground_z:None,frame:0};
 for _ in 0..120{w.step(RigidSettings3D{dt:1./120.,..Default::default()},&[]).unwrap();}
 let r=w.step(RigidSettings3D{dt:1./120.,..Default::default()},&[]).unwrap();
 // This negative test checks that a finite frame is not misread as successful convergence.
 assert!(r.max_joint_error_m>0.03&&r.max_penetration_m>0.02,"{r:?}");
 assert!(r.kinetic_j.is_finite());
}
