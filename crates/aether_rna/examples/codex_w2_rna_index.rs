use aether_rna::{get_property,RNA_CORE_PROPS};
use std::time::Instant;
use std::hint::black_box;
fn main(){
    let cases:Vec<_>=(0..257usize).map(|i|{
        let p=&RNA_CORE_PROPS[(i*997)%RNA_CORE_PROPS.len()];(p.struct_id,p.id)
    }).collect();
    let start=Instant::now();
    for &(s,p) in &cases{assert!(get_property(s,p).is_some())}
    let cold=start.elapsed().as_secs_f64()*1000.;
    let mut measurements=vec![];
    for _ in 0..3{
        let t=Instant::now();
        for _ in 0..3{for &(s,p) in &cases{let s=black_box(s);let p=black_box(p);black_box(RNA_CORE_PROPS.iter().find(|x|x.struct_id==s&&x.id==p).unwrap());}}
        let linear=t.elapsed().as_secs_f64()*1000.;
        let t=Instant::now();
        for _ in 0..3{for &(s,p) in &cases{black_box(get_property(black_box(s),black_box(p)).unwrap());}}
        let indexed=t.elapsed().as_secs_f64()*1000.;
        measurements.push((linear,indexed));
    }
    for (linear,indexed) in measurements{println!("linear_ms={linear:.9},indexed_ms={indexed:.9},queries={}",cases.len()*3);}
    println!("cold_index_plus_257_queries_ms={cold:.9}");
}
