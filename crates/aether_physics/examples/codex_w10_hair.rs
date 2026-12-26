#![forbid(unsafe_code)]
use aether_physics::hair::sample_parent_hair;
use std::io::{self, BufRead};
fn main() -> Result<(),Box<dyn std::error::Error>> {
    for line in io::stdin().lock().lines() {
        let line = line?;
        let mut words = line.split_whitespace();
        let bspline = words.next().ok_or("mode")?.parse::<bool>()?;
        let segments = words.next().ok_or("segments")?.parse::<usize>()?;
        assert!((1..=4096).contains(&segments));
        let values = words.map(str::parse::<f64>).collect::<Result<Vec<_>,_>>()?;
        assert_eq!(values.len()%3,0);
        let keys: Vec<[f64;3]> = values.chunks_exact(3).map(|p| [p[0],p[1],p[2]]).collect();
        let path = (0..=segments).map(|i| sample_parent_hair(&keys,i as f64/segments as f64,bspline)).collect::<Result<Vec<_>,_>>()?;
        println!("{path:?}");
    }
    Ok(())
}
