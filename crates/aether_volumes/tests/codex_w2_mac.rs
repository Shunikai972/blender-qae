use aether_volumes::mac::*;
#[test]
fn closed_projection_separate_gauges_and_solid_wall(){
    let mut g=MacGrid::new([9,7,5],0.25).unwrap();
    for z in 0..5{for y in 0..7{for x in 0..9{g.set_cell([x,y,z],if x==4{Cell::Solid}else{Cell::Liquid}).unwrap();}}}
    for a in 0..3{let d=g.dims();let mut d=d;d[a]+=1;for z in 0..d[2]{for y in 0..d[1]{for x in 0..d[0]{let v=(x as f64*0.7+y as f64*1.3+z as f64*2.1+a as f64).sin();g.set_face(a,[x,y,z],v).unwrap();}}}}
    let p=g.project(0.05,1000,1e-10).unwrap();
    assert!(p.divergence_before>0.1);assert!(p.divergence_after<1e-7,"{p:?}");
    assert_eq!(g.face(0,[4,3,2]),Some(0.));assert_eq!(g.face(0,[5,3,2]),Some(0.));
}
#[test]
fn free_surface_projection_air_boundary(){
    let mut g=MacGrid::new([8,8,8],0.25).unwrap();for z in 1..4{for y in 2..6{for x in 2..6{g.set_cell([x,y,z],Cell::Liquid).unwrap();g.set_face(2,[x,y,z],(z as f64*2.).cos()).unwrap();}}}
    let r=g.project(0.1,500,1e-11).unwrap();
    assert!(r.divergence_after<1e-7,"{r:?}");assert!(r.divergence_before>1.);
}
#[test]
fn flip_transfer_conservation_wall_and_restart(){
    let mut grid=MacGrid::new([10,8,12],0.25).unwrap();for y in 0..8{for z in 0..12{grid.set_cell([7,y,z],Cell::Solid).unwrap();}}
    let mut f=FlipLiquid::new(grid);let mut id=0;for z in 5..8{for y in 2..5{for x in 2..5{for k in 0..8{
        let p=std::array::from_fn(|a|([x,y,z][a] as f64+if k&(1<<a)>0{0.75}else{0.25})*0.25);
        f.add_particle(LiquidParticle{position:p,velocity:[0.5,0.,0.],id}).unwrap();id+=1;
    }}}}
    let start:f64=f.particles.iter().map(|p|p.position[2]).sum();
    let s=FlipSettings{dt:1./48.,..Default::default()};
    for _ in 0..7{let r=f.step(s).unwrap();assert_eq!(r.particle_count,id as usize);assert!(r.divergence_after_max<1e-6);}
    assert!(f.particles.iter().map(|p|p.position[2]).sum::<f64>()<start);
    assert!(f.particles.iter().all(|p|p.position[0]<7.*0.25&&p.position[2]>=0.));
    // State cloning is deterministic; serialization is tested in the dedicated physics cache.
    let mut saved=f.clone();f.step(s).unwrap();saved.step(s).unwrap();
    assert!(f.particles.iter().zip(&saved.particles).all(|(a,b)|a.position==b.position&&a.velocity==b.velocity&&a.id==b.id));
    let before=f.particles[0].position;assert!(f.step(FlipSettings{dt:100.,max_substeps:1,..s}).is_err());assert_eq!(f.particles[0].position,before);
}
#[test]
fn pic_and_flip_constant_field_transfer(){
    let mut g=MacGrid::new([12,12,12],0.25).unwrap();for z in 4..8{for y in 4..8{for x in 4..8{g.set_cell([x,y,z],Cell::Liquid).unwrap()}}}
    let mut f=FlipLiquid::new(g);let mut id=0;for z in 4..8{for y in 4..8{for x in 4..8{f.add_particle(LiquidParticle{position:[(x as f64+0.5)*0.25,(y as f64+0.5)*0.25,(z as f64+0.5)*0.25],velocity:[0.2,-0.1,0.3],id}).unwrap();id+=1;}}}
    for ratio in [0.,1.]{let mut f=f.clone();let p=FlipSettings{gravity:[0.;3],flip_ratio:ratio,dt:0.01,..Default::default()};let r=f.step(p).unwrap();assert!(r.divergence_after_max<1e-6);for q in &f.particles{assert!(q.velocity.iter().zip([0.2,-0.1,0.3]).all(|(&a,b)|(a-b).abs()<1e-9),"{:?}",q.velocity);}}
}
