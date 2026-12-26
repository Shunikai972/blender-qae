#![forbid(unsafe_code)]
// Indexed surface workload for a Blender differential. Each frame writes all
// positions, then all face normals for each object; no rendering or GPU claims.
use aether_geometry::{Face,Mesh};
use aether_math::Transform;
use aether_scene::Scene;
use serde_json::json;
use std::io::{BufWriter,Write};
use std::time::Instant;

fn main() -> Result<(),Box<dyn std::error::Error>>{
    let mut args=std::env::args().skip(1);
    let total=args.next().ok_or("missing vertex count")?.parse::<usize>()?;
    let out=args.next().ok_or("missing new binary output path")?;
    if !matches!(total,10_000|100_000|1_000_000){return Err("select 10k, 100k or 1M".into())}
    let n=total/10;
    let pts=(0..n).map(|k|[(k%100) as f64/8.,(k/100) as f64/8.,((k%100+k/100)%8) as f64/16.]).collect();
    let mut faces=Vec::with_capacity((n/100-1)*99*2);
    for row in 0..n/100-1{for col in 0..99{
        let a=(100*row+col) as u32;
        for v in [[a,a+1,a+101],[a,a+101,a+100]]{faces.push(Face{vertices:v.to_vec(),material_index:0,smooth:false});}
    }}
    let source=Mesh::new("relief",pts,faces);
    let nf=source.faces.len();
    let mut scene=Scene::new("surface");
    let mut ids=Vec::new();
    for i in 0..10{
        let obj=scene.add_object(format!("object{i}"),source.clone(),Transform{
            location:[(i+1) as f64/4.,-(i as f64)/2.,(i%3) as f64/8.],
            scale:[1.25,1.5,0.75],..Default::default()
        });
        if i!=0{scene.set_parent(obj,Some(ids[0]))?;}
        ids.push(obj);
    }
    drop(source);
    let file=std::fs::OpenOptions::new().create_new(true).write(true).open(out)?;
    let mut dest=BufWriter::with_capacity(1024*1024,file);
    let mut ns=Vec::new();
    for t in 0..2{
        if t==1{scene.translate_object("object0",[0.5,-1.,2.])?;}
        let mut elapsed=0u128;
        for &id in &ids{
            let time=Instant::now();
            let (m,_)=scene.evaluated_object_world_mesh(id)?;
            elapsed+=time.elapsed().as_nanos();
            assert_eq!(m.vertices.len(),n);
            assert_eq!(m.face_normals.len(),nf);
            for v in m.vertices.iter().chain(&m.face_normals){for x in v{dest.write_all(&x.to_le_bytes())?}}
        }
        ns.push(elapsed);
    }
    dest.flush()?;
    println!("{}",json!({"vertices":total,"triangles":10*nf,"objects":10,"frames":2,"full_world_mesh_ns":ns,"precision":"f64 little endian XYZ","includes_file_io_in_timings":false}));
    Ok(())
}
