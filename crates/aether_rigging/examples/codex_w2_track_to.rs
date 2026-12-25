use aether_math::Transform;
use aether_rigging::constraints::track_to::{TrackAxis,track_to_matrix};
fn main(){
 let owner=Transform{location:[0.2,-0.4,0.7],rotation_euler:[0.3,-0.48,0.21],scale:[1.1,0.82,1.3]};
 let target=Transform{location:[1.3,1.1,-0.6],rotation_euler:[-0.2,0.37,1.2],scale:[0.7,1.3,1.7]};
 let mut rows=vec![];
 use aether_rigging::{ConstraintSpec,apply_constraint};
 for axis in 0..3{for negative in [false,true]{for up in 0..3{if up==axis{continue;}
    for uz in [false,true]{for w in [0.,0.37,1.]{
        let m=track_to_matrix(owner,target,TrackAxis{axis,negative},up,uz,w).unwrap();
        rows.push(format!("\"{axis}.{}.{up}.{}.{w:?}\":{:?}",u8::from(negative),u8::from(uz),m.m));
    }}
 }}}
 for w in [0.,0.37,1.]{
    let m=apply_constraint(owner,&ConstraintSpec::TrackTo{target_pos:target.location,influence:w}).to_matrix();
    rows.push(format!("\"legacy.{w:?}\":{:?}",m.m));
 }
 println!("{{{}}}",rows.join(","));
}
