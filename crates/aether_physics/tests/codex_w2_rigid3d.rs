use aether_physics::rigid3d::*;
fn body(shape:RigidShape3D,mass:f64,p:[f64;3])->RigidBody3D{RigidBody3D{shape,mass,position:p,orientation:[0.,0.,0.,1.],velocity:[0.;3],angular_velocity:[0.;3],restitution:0.,friction:0.6,linear_damping:0.05,angular_damping:0.1}}
#[test]
fn tilted_box_floor_contact_generates_rotation_and_settles(){
 let mut b=body(RigidShape3D::Box{half:[0.6,0.4,0.2]},2.,[0.,0.,1.4]);
 b.orientation=[0.,(0.25_f64).sin(),0.,(0.25_f64).cos()];
 let mut w=RigidWorld3D{bodies:vec![b],joints:vec![],gravity:[0.,0.,-9.81],ground_z:Some(0.),frame:0};let mut contact=0;let mut max_w=0f64;
 for _ in 0..120{let r=w.step(RigidSettings3D{dt:1./60.,..Default::default()},&[]).unwrap();contact+=r.contacts;max_w=max_w.max(w.bodies[0].angular_velocity.iter().map(|x|x.abs()).fold(0.,f64::max));}
 assert!(contact>0&&max_w>0.1);let b=&w.bodies[0];assert!(b.position[2]<0.7);
 assert!(b.extreme_points().iter().all(|p|p[2]>=-0.02));
 assert!((b.orientation.iter().map(|x|x*x).sum::<f64>()-1.).abs()<1e-10);
}
#[test]
fn displaced_ball_joint_and_obb_sphere_contact(){
 let fixed=body(RigidShape3D::Sphere{radius:0.2},0.,[0.,0.,2.]);
 let b=body(RigidShape3D::Box{half:[0.1,0.1,0.3]},1.,[0.4,0.,1.5]);
 let mut w=RigidWorld3D{bodies:vec![fixed,b],joints:vec![BallJoint3D{a:0,b:1,anchor_a:[0.,0.,-0.25],anchor_b:[0.,0.,0.3],compliance:0.,disable_collisions_between_linked_bodies:false}],gravity:[0.,0.,-9.81],ground_z:None,frame:0};
 for _ in 0..120{w.step(RigidSettings3D{dt:1./120.,..Default::default()},&[]).unwrap();}
 let r=w.step(RigidSettings3D{dt:1./120.,..Default::default()},&[]).unwrap();
 assert!(r.max_joint_error_m<0.03,"{r:?}");
 assert_eq!(w.bodies[0].position,[0.,0.,2.]);assert!(w.bodies[1].orientation!=[0.,0.,0.,1.]);
 let mut a=body(RigidShape3D::Sphere{radius:0.4},1.,[-1.,0.1,1.]);a.velocity=[4.,0.,0.];
 let b=body(RigidShape3D::Box{half:[0.25,0.4,0.4]},0.,[0.,0.,1.]);
 let mut w=RigidWorld3D{bodies:vec![a,b],joints:vec![],gravity:[0.;3],ground_z:None,frame:0};let mut hits=0;
 for _ in 0..30{hits+=w.step(RigidSettings3D{dt:1./120.,..Default::default()},&[]).unwrap().contacts;}
 assert!(hits>0&&w.bodies[0].position[0]< -0.5);
}

#[test]
fn same_inner_anchor_resolves_when_linked_collisions_explicitly_disabled(){
 let fixed=body(RigidShape3D::Sphere{radius:0.2},0.,[0.,0.,2.]);
 let b=body(RigidShape3D::Box{half:[0.1,0.1,0.3]},1.,[0.4,0.,1.5]);
 let mut w=RigidWorld3D{bodies:vec![fixed,b],joints:vec![BallJoint3D{a:0,b:1,anchor_a:[0.,0.,-0.1],anchor_b:[0.,0.,0.3],compliance:0.,disable_collisions_between_linked_bodies:true}],gravity:[0.,0.,-9.81],ground_z:None,frame:0};
 for _ in 0..120{let r=w.step(RigidSettings3D{dt:1./120.,..Default::default()},&[]).unwrap();assert_eq!(r.contacts,0);}
 let r=w.step(RigidSettings3D{dt:1./120.,..Default::default()},&[]).unwrap();
 assert!(r.max_joint_error_m<0.03,"{r:?}");
}

