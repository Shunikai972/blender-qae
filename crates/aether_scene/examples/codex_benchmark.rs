#![forbid(unsafe_code)]
use aether_depsgraph::evaluation::EvaluationGraph;
use aether_scene::Scene;
use aether_geometry::Mesh;
use aether_math::Transform;
use serde_json::json;
use std::{time::Instant,sync::Arc,hint::black_box};

fn main(){
 let n:usize=std::env::args().nth(1).unwrap().parse().unwrap();
 assert!(n>=10 && n%10==0);
 let mut s=Scene::new("bench");
 for i in 0..10{
 let points=(0..n/10).map(|k|[(k%100) as f64,(k/100) as f64,i as f64]).collect();
 s.add_object(format!("obj{i}"),Mesh::new("points",points,vec![]),Transform::default());
 }
 let mut g=EvaluationGraph::default();
 let keys:Vec<_>=s.objects.keys().copied().collect();
 g.replace_topology(keys.iter().map(|&k|(k,Default::default())).collect()).unwrap();
 let start=Instant::now();
 assert_eq!(g.evaluate(1,|k,_|Ok(s.objects[k].evaluate_world_mesh().0)).unwrap().len(),10);
 let full=start.elapsed().as_nanos();
 let start=Instant::now();
 for _ in 0..1000{assert!(black_box(g.evaluate(1,|_,_|panic!()).unwrap()).is_empty());}
 let cached=start.elapsed().as_nanos()/1000;
 let start=Instant::now();
 let old=g.clone();
 let snapshot=start.elapsed().as_nanos();
 s.translate_object("obj0",[0.5,-1.,2.]).unwrap();
 let start=Instant::now();
 assert_eq!(g.invalidate(&keys[0]),1);
 assert_eq!(g.invalidate(&keys[1]),1);
 let dirty=start.elapsed().as_nanos();
 let start=Instant::now();
 assert_eq!(g.evaluate_targets(&keys[..1],1,|k,_|Ok(s.objects[k].evaluate_world_mesh().0)).unwrap(),keys[..1]);
 let lazy=start.elapsed().as_nanos();
 assert_eq!(g.dirty().len(),1);
 assert!(Arc::ptr_eq(g.get(&keys[2]).unwrap(),old.get(&keys[2]).unwrap()));
 assert_eq!(old.get(&keys[0]).unwrap().vertices[0],[0.;3]);
 let point=g.get(&keys[0]).unwrap().vertices[0];
 assert_eq!(point,[0.5,-1.,2.]);
 println!("{}",json!({"vertices":n,"objects":10,"world_point":point,"full_ns":full,"cache_hit_mean_ns":cached,"arc_snapshot_ns":snapshot,"invalidate_two_ns":dirty,"lazy_one_ns":lazy}));
 let mut line=String::new();
 std::io::stdin().read_line(&mut line).unwrap();
 black_box((&s,&old,&g));
}
