use aether_volumes::{gas::{GasFire,GasSettings},mac::{MacGrid,Cell}};
#[test]
fn fire_conserves_mass_balance_and_obstacle_zero(){
    let g=MacGrid::new([8,8,12],0.25).unwrap();let mut f=GasFire::new(g).unwrap();
    f.grid.set_cell([4,4,4],Cell::Solid).unwrap();f.inject([3,3,2],0.5,1.0,2.).unwrap();let h3=0.25f64.powi(3);
    let s=GasSettings{dt:0.02,cooling:0.,dissipation:0.,..Default::default()};
    let mut burned=0.;
    for _ in 0..20{let r=f.step(s).unwrap();assert!(r.projection.divergence_after<1e-6);assert!((r.smoke_mass_after-r.smoke_mass_before-r.fuel_burned*s.smoke_yield).abs()<1e-10);burned+=r.fuel_burned;}
    assert!((f.fuel.iter().sum::<f64>()*h3+burned-2.*h3).abs()<1e-10);assert!(burned>0.);
    let solid=(4*8+4)*8+4;assert_eq!(f.density[solid],0.);assert_eq!(f.fuel[solid],0.);
}
