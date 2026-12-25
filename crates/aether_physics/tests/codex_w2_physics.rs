use aether_physics::{*,xpbd::ClothStepSettings,particles::{SurfaceEmitter,EmissionClock,ParticleStepSettings},checkpoint::*};
use aether_geometry::{Mesh,Face};
fn body(name:&str,x:f64,v:f64,m:f64)->RigidBody{RigidBody{name:name.into(),position:[x,0.,2.],velocity:[v,0.,0.],mass:m,radius:0.5,restitution:1.,friction:0.}}
fn plane()->Mesh{Mesh::new("plane",vec![[-10.,-10.,0.],[10.,-10.,0.],[10.,10.,0.],[-10.,10.,0.]],vec![Face{vertices:vec![0,1,2,3],material_index:0,smooth:false}])}
#[test]
fn continuous_pair_crossing_and_momentum(){
    let mut w=RigidBodyWorld{bodies:vec![body("A",-5.,100.,1.),body("B",5.,-100.,2.)],gravity:[0.;3],ground_z:-20.,frame:0};
    let r=w.step_continuous(0.1,&[],16).unwrap();assert_eq!(r.contacts.len(),1);assert!(r.ccd_clamps>0);
    assert!((w.bodies[0].velocity[0]+166.66666666666667).abs()<1e-10);
    assert!((w.bodies[1].velocity[0]-33.33333333333333).abs()<1e-10);
    assert!((r.total_kinetic_j-15000.).abs()<1e-8);
    assert!(w.bodies[0].position[0]<w.bodies[1].position[0]-1.);
}
#[test]
fn continuous_static_sphere_and_ground_residual_time(){
    let mut w=RigidBodyWorld{bodies:vec![body("A",-4.,100.,1.),body("static",0.,0.,0.)],gravity:[0.;3],ground_z:-10.,frame:0};
    let r=w.step_continuous(0.08,&[],16).unwrap();assert_eq!(r.contacts.len(),1);assert_eq!(w.bodies[0].velocity[0],-100.);assert_eq!(w.bodies[1].position,[0.,0.,2.]);
    let b=&mut w.bodies[0];b.position=[0.,0.,3.];b.velocity=[0.,0.,-50.];w.bodies.truncate(1);w.ground_z=0.;
    let r=w.step_continuous(0.1,&[],16).unwrap();assert_eq!(r.contacts.len(),1);assert!((w.bodies[0].position[2]-3.).abs()<1e-10);assert_eq!(w.bodies[0].velocity[2],50.);
}
#[test]
fn xpbd_sweeps_open_plane_and_pin_weights(){
    let mesh=Mesh::new("cloth",vec![[0.,0.,1.],[1.,0.,1.],[1.,1.,1.],[0.,1.,1.]],vec![Face{vertices:vec![0,1,2,3],material_index:0,smooth:false}]);
    let mut cloth=ClothSimulation::from_mesh(mesh,[0],1e-4);cloth.gravity=[0.;3];cloth.ground_z=None;cloth.damping=1.;
    for i in [1,2,3]{cloth.prev_positions[i][2]=4.;}
    let s=ClothStepSettings{dt:0.1,substeps:1,iterations:10,thickness:0.025,..Default::default()};
    let r=cloth.step_xpbd(s,0.1,&[1.,1.,1.,0.],&[],Some(&plane())).unwrap();
    assert!(r.external_contacts>0);assert_eq!(cloth.mesh.vertices[0],[0.,0.,1.]);assert_eq!(cloth.mesh.vertices[3],[0.,1.,1.]);assert!(cloth.mesh.vertices.iter().all(|v|v[2]>=0.025-1e-8));
}
#[test]
fn xpbd_compliance_accumulated_lambda_is_not_iteration_dependent_for_one_constraint(){
    let m=Mesh::new("edge",vec![[0.,0.,0.],[1.,0.,0.]],vec![]);let mut c=ClothSimulation::from_mesh(m,[0],0.01);
    c.constraints=vec![DistanceConstraint{a:0,b:1,rest_length:1.,compliance:0.01}];c.gravity=[0.;3];c.ground_z=None;c.damping=1.;c.prev_positions[1]=[0.,0.,0.];
    let mut d=c.clone();
    let s=ClothStepSettings{dt:0.1,substeps:1,iterations:1,..Default::default()};
    c.step_xpbd(s,0.1,&[1.,1.],&[],None).unwrap();
    d.step_xpbd(ClothStepSettings{iterations:20,..s},0.1,&[1.,1.],&[],None).unwrap();
    assert!((c.mesh.vertices[1][0]-1.5).abs()<1e-10);
    assert_eq!(c.mesh.vertices[1],d.mesh.vertices[1]);
}
#[test]
fn particle_surface_area_and_checkpoint_restart(){
    let m=Mesh::new("areas",vec![[0.,0.,1.],[1.,0.,1.],[0.,1.,1.],[10.,0.,1.],[12.,0.,1.],[10.,2.,1.]],vec![Face{vertices:vec![0,1,2],material_index:0,smooth:false},Face{vertices:vec![3,4,5],material_index:0,smooth:false}]);
    let e=SurfaceEmitter::from_mesh(&m).unwrap();let mut p=ParticleSystem::new(73,[0.;3]);let mut clock=EmissionClock::default();
    for _ in 0..10{e.emit(&mut p,&mut clock,2000.,0.01,2.,4.).unwrap();}
    assert_eq!(p.particles.len(),200);let large=p.particles.iter().filter(|v|v.position[0]>=10.).count();assert!((145..=176).contains(&large),"{large}");
    p.step_swept(ParticleStepSettings{dt:0.073,..Default::default()},&[],None).unwrap();
    let c=FrameCheckpoint{frame:41,time:0.073,state:SimulationState::Particles(p.clone())};let b=c.to_bytes().unwrap();
    let mut corrupt=b.clone();let last=corrupt.len()-1;corrupt[last]^=1;assert!(FrameCheckpoint::from_bytes(&corrupt).is_err());assert!(FrameCheckpoint::from_bytes(&b[..b.len()-1]).is_err());
    let SimulationState::Particles(mut r)=FrameCheckpoint::from_bytes(&b).unwrap().state else{panic!()};
    assert_eq!(p.rng_state,r.rng_state);
    p.emit(8,3.,1.);r.emit(8,3.,1.);
    let s=ParticleStepSettings{dt:0.113,..Default::default()};p.step_swept(s,&[],None).unwrap();r.step_swept(s,&[],None).unwrap();
    assert!(p.particles.iter().zip(&r.particles).all(|(p,r)|p.position.map(f64::to_bits)==r.position.map(f64::to_bits)&&p.velocity.map(f64::to_bits)==r.velocity.map(f64::to_bits)&&p.age.to_bits()==r.age.to_bits()&&p.lifetime.to_bits()==r.lifetime.to_bits()));
}
#[test]
fn swept_particles_bounce_and_expire(){
    let mut p=ParticleSystem::new(1,[0.;3]);p.gravity=[0.;3];p.drag=0.;p.particles.push(Particle{position:[0.,0.,1.],velocity:[0.,0.,-100.],age:0.,lifetime:1.});
    let hits=p.step_swept(ParticleStepSettings{dt:0.02,radius:0.01,substeps:1,restitution:1.,friction:0.},&[],None).unwrap();
    assert_eq!(hits,1);assert!((p.particles[0].position[2]-1.02).abs()<1e-10);
    p.step_swept(ParticleStepSettings{dt:1.,..Default::default()},&[],None).unwrap();assert!(p.particles.is_empty());
}
