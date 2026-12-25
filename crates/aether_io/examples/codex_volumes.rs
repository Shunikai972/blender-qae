#![forbid(unsafe_code)]
use aether_io::{alembic_seq::import_alembic_ogawa_sequences,ogawa_scene::{export_ogawa_stream,CurveBasis,OgawaStream},vdb_dense::{read_sparse_grid,write_sparse_archive,SparseArchiveGrid,SparseEncoding,SparseGrid}};
use serde_json::{json,Value};
use std::path::Path;
fn req(v:Option<&Value>)->Result<&Value,String>{v.ok_or_else(||"missing argument".into())}
fn dump<const N:usize>(g:&SparseGrid<N>,coords:&[[i32;3]])->Value{
    json!({"transform":g.index_to_world,"background":g.background.as_slice(),"metadata":g.metadata.get("artist").map(|(_,b)|String::from_utf8_lossy(b)),
       "samples":coords.iter().map(|&p|{let(v,a)=g.sample(p);json!([v.as_slice(),a])}).collect::<Vec<_>>(),"leaves":g.leaf_count()})
}
fn main()->Result<(),Box<dyn std::error::Error>>{
 let dir=std::env::args_os().nth(1).ok_or("directory required")?;let d=Path::new(&dir);
 let reqs:Value=serde_json::from_slice(&std::fs::read(d.join("request.json"))?)?;
 let coords:Vec<[i32;3]>=serde_json::from_value(req(reqs.get("coords"))?.clone())?;
 let mut out=serde_json::Map::new();
 for v in req(reqs.get("archives"))?.as_array().ok_or("archives list")?{
     let name=v.as_str().ok_or("archive")?;let b=std::fs::read(d.join(format!("{name}.abc")))?;
     let s=import_alembic_ogawa_sequences(&b)?;let c=s.curves.first().ok_or("no curve")?;
     let desc=c.basis_and_type[0].ok_or("missing basis")?;
     let basis=match desc[2]{0=>CurveBasis::Polyline,1=>CurveBasis::Bezier,2=>CurveBasis::Nurbs,_=>return Err("basis not supported".into())};
     if c.basis_and_type.iter().any(|&v|v!=Some(desc)){return Err("basis changes between frames".into())}
     let dest=export_ogawa_stream("RustCurve",OgawaStream::Curves{samples:&c.samples,basis,cyclic:desc[1]!=0},24.,1)?;
     std::fs::write(d.join(format!("{name}-rust.abc")),dest)?;
     let q=&c.samples[0];
     out.insert(name.to_string(),json!({"basis":desc,"counts":q.n_vertices,"orders":q.orders,"weights":q.weights,"knots":q.knots,"points":q.positions}));
 }
 {
   use aether_io::ogawa_scene::{OgawaMeshNode as Node,export_ogawa_hierarchy};
   use aether_geometry::{Face,Mesh};
   let tr=|x,y,z|[1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.,0.,x,y,z,1.];
   let frames=[tr(0.,0.,0.),tr(0.,0.,0.),tr(2.,0.,0.),tr(2.,0.,0.)];
   let local=[tr(0.,1.5,0.)];let tip=[tr(0.,0.,-1.)];
   let m=Mesh::new("Marker",vec![[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]],vec![Face{vertices:vec![0,1,2],smooth:false,material_index:0}]);
   let seq=vec![m.clone();4];
   let nodes=[Node{name:"Root",parent:None,meshes:&[],local_abc:&frames},Node{name:"Offset",parent:Some(0),meshes:&[],local_abc:&local},Node{name:"Marker",parent:Some(1),meshes:&seq,local_abc:&tip}];
   std::fs::write(d.join("hier-rust.abc"),export_ogawa_hierarchy(&nodes,24.,1)?)?;
   for (label,file) in [("hier_source","hier.abc"),("hier_native","hier-rust.abc"),("hier_again","hier-again.abc")]{
     if !d.join(file).exists(){continue}
     let bytes=std::fs::read(d.join(file))?;let index=aether_io::alembic_seq::inspect_ogawa(&bytes)?;
     let mut tracks=serde_json::Map::new();
     for obj in index.objects {
       if let Some(p)=obj.properties.get("/.xform/.vals"){
          let mut t=Vec::new();
          for i in 0..p.count{let raw=p.payload(i).ok_or("missing matrix")?;let m:Vec<_>=raw.chunks_exact(8).map(|b|f64::from_le_bytes(b.try_into().unwrap())).collect();
             if m.len()!=16{return Err("nonmatrix transform".into())}t.push(json!([m[12],-m[14],m[13]]));}
          tracks.insert(obj.path,json!(t));
       }
     }
     out.insert(label.into(),json!(tracks));
   }
 }
 {
   use aether_io::ogawa_scene::{OgawaMeshNode as Node,OgawaMeshExtras,export_ogawa_hierarchy_with_extras};
   use aether_geometry::{AttributeValues,CustomAttribute,Face,Mesh,UvLayer};
   let mut panel=Mesh::new("Patch",vec![[0.,0.,0.],[1.,0.,0.],[1.,1.,0.],[0.,1.,0.]],vec![Face{vertices:vec![0,1,2],smooth:false,material_index:0},Face{vertices:vec![0,2,3],smooth:false,material_index:0}]);
   let uv=vec![vec![[0.,0.],[1.,0.],[1.,1.]],vec![[0.25,0.5],[1.,1.],[0.,1.]]];
   for (name,off) in [("UVMap",0.),("Detail",0.125)]{
      panel.uv_layers.push(UvLayer{name:name.into(),face_corner_uvs:uv.iter().map(|f|f.iter().map(|&[u,v]|[u+off,v-off]).collect()).collect()});
   }
   for (name,values) in [("mass",AttributeValues::Float(vec![0.125,0.5,2.,4.])),("group_id",AttributeValues::Int(vec![23,16777217,14,-99])),("enabled",AttributeValues::Bool(vec![true,false,true,false])),("wind",AttributeValues::Vec3(vec![[3.,1.,-2.];4]))]{
       panel.custom_attributes.push(CustomAttribute{name:name.into(),domain:"POINT".into(),values});
   }
   let node=Node{name:"Patch",parent:None,meshes:std::slice::from_ref(&panel),local_abc:&[]};
   let mut extra=OgawaMeshExtras::default();extra.corner_colors.insert("Tint".into(),vec![vec![[1.,0.,0.,1.],[0.,1.,0.,1.],[0.,0.,1.,1.],[0.,1.,1.,1.],[1.,0.,1.,1.],[1.,1.,0.,1.]]]);
   extra.velocities=vec![vec![[1.,2.,3.];4]];extra.point_vec2.insert("flow2".into(),vec![vec![[0.25,0.5];4]]);
   let mut map=std::collections::BTreeMap::from([(0,extra)]);
   for (n,sub) in [("panel",false),("cage",true)]{
     map.get_mut(&0).unwrap().subdivision_cage=sub;let native=export_ogawa_hierarchy_with_extras(std::slice::from_ref(&node),&map,24.,1)?;
     std::fs::write(d.join(format!("{n}-rust.abc")),native)?;
     for suffix in ["","-rust","-again"]{
        let file=d.join(format!("{n}{suffix}.abc"));if !file.exists(){continue}let bytes=std::fs::read(file)?;
        let idx=aether_io::alembic_seq::inspect_ogawa(&bytes)?;let obj=idx.objects.iter().find(|o|o.compound_metadata.contains_key("/.geom")).ok_or("no shape")?;
        let controls=import_alembic_ogawa_sequences(&bytes)?;
        let mut a=json!({"subd":obj.metadata.contains("schema=AbcGeom_SubD_v1"),"vertices":controls.meshes[0].frames[0].vertices,"faces":controls.meshes[0].frames[0].faces.iter().map(|f|&f.vertices).collect::<Vec<_>>()});
        for (k,key) in [("Tint","/.geom/.arbGeomParams/Tint"),("UVMap","/.geom/uv"),("Detail","/.geom/.arbGeomParams/Detail")]{
            if let Some(p)=obj.geom_param(key,0)?{
              if let aether_io::alembic_seq::OgawaValues::F32(v)=p.values{
                let dim=p.extent as usize;let order=p.indices.unwrap_or_else(||(0..(v.len()/dim) as u32).collect());let all=order.iter().map(|&i|v[(i as usize*dim)..(i as usize+1)*dim].to_vec()).collect::<Vec<_>>();
                a[k]=json!(all.chunks(3).flat_map(|f|f.iter().rev()).collect::<Vec<_>>());
              }
            }
        }
        out.insert(format!("{n}{suffix}"),a);
     }
   }
 }
 {
   use aether_io::{AbcCurveSample,AbcPointsSample};
   let coords=vec![[0.,0.,0.],[1.,1.,0.5],[1.,3.,1.],[2.,4.,0.5],[3.,5.,1.]];
   let nurbs=AbcCurveSample{positions:coords.clone(),n_vertices:vec![5],orders:vec![3],weights:vec![0.25,1.,2.,3.,1.],knots:vec![0.,0.,0.,0.25,0.875,1.,1.,1.]};
   std::fs::write(d.join("rational-rust.abc"),export_ogawa_stream("Arc",OgawaStream::Curves{samples:&[nurbs],basis:CurveBasis::Nurbs,cyclic:false},24.,1)?)?;
   let polys:Vec<_>=[vec![5],vec![2,3],vec![3,2]].into_iter().map(|n_vertices|AbcCurveSample{positions:coords.clone(),n_vertices,orders:vec![],weights:vec![],knots:vec![]}).collect();
   std::fs::write(d.join("variable-rust.abc"),export_ogawa_stream("Lines",OgawaStream::Polylines(&polys),24.,1)?)?;
   let pts=vec![AbcPointsSample{positions:coords[..2].to_vec(),ids:vec![23,(1u64<<54)+17]},AbcPointsSample{positions:coords[..3].to_vec(),ids:vec![(1u64<<54)+17,23,117]}];
   std::fs::write(d.join("points-rust.abc"),export_ogawa_stream("Dust",OgawaStream::Points(&pts),24.,1)?)?;
 }
 {
   let f=Path::new(env!("CARGO_MANIFEST_DIR")).join("../../upstream/blender/tests/files/alembic/compare/point_attributes.abc");
   let b=std::fs::read(f)?;let ix=aether_io::alembic_seq::inspect_ogawa(&b)?;
   let particle=ix.objects.iter().find(|o|o.path=="/particles").ok_or("missing upstream particles")?;
   let mut frames=vec![];
   for si in 0..3{
     let p=particle.pointcloud_sample(si)?.ok_or("not a pointcloud")?;
     let mut frame=json!({"position":p.positions,"radius":p.radius});
     for (name,values) in p.attributes{if let aether_io::alembic_seq::OgawaValues::F32(v)=values{
       let n=p.extents[&name] as usize;frame[&name]=if n==1{json!(v)}else{json!(v.chunks_exact(n).collect::<Vec<_>>())};
     }}
     frames.push(frame);
   }
   out.insert("official_points".into(),json!(frames));
 }
 let held=import_alembic_ogawa_sequences(&std::fs::read(d.join("held.abc"))?)?;let mesh=held.meshes.first().ok_or("held mesh missing")?;
 out.insert("held".into(),json!(mesh.frames.iter().map(|m|&m.vertices).collect::<Vec<_>>()));
 let t=std::fs::read(d.join("typed.vdb"))?;
 macro_rules! typed {($k:literal,$reader:path)=>{{
   let value=$reader(&t,$k).map(|g|json!({"background":g.background[0],"transform":g.index_to_world,
       "samples":coords.iter().map(|&p|{let(v,a)=g.sample(p);json!([v[0],a])}).collect::<Vec<_>>(),"leaves":g.leaf_count()}));
   out.insert($k.into(),value.unwrap_or(Value::Null));
 }}}
 typed!("group_id",aether_io::vdb_dense::read_sparse_i32);
 typed!("persistent_id",aether_io::vdb_dense::read_sparse_i64);
 typed!("occupied",aether_io::vdb_dense::read_sparse_bool);
 if let(Some(i),Some(l),Some(v))=(aether_io::vdb_dense::read_sparse_i32(&t,"group_id"),aether_io::vdb_dense::read_sparse_i64(&t,"persistent_id"),aether_io::vdb_dense::read_sparse_bool(&t,"occupied")){
   let bytes=write_sparse_archive(&[SparseArchiveGrid::Int32("group_id",&i),SparseArchiveGrid::Int64("persistent_id",&l),SparseArchiveGrid::Bool("occupied",&v)],SparseEncoding::ZipActive)?;
   std::fs::write(d.join("typed-rust.vdb"),bytes)?;
 }
 let g=std::fs::read(d.join("source.vdb"))?;
 let a=read_sparse_grid::<1>(&g,"density").ok_or("density decode")?;
 let b=read_sparse_grid::<3>(&g,"velocity").ok_or("velocity decode")?;
 out.insert("density".into(),dump(&a,&coords));out.insert("velocity".into(),dump(&b,&coords));
 for (n,c) in [("raw",SparseEncoding::Raw),("zip",SparseEncoding::Zip),("mask",SparseEncoding::Active),("zipmask",SparseEncoding::ZipActive)]{
    let f=write_sparse_archive(&[SparseArchiveGrid::Float("density",&a),SparseArchiveGrid::Vec3s("velocity",&b)],c)?;
    std::fs::write(d.join(format!("{n}.vdb")),f)?;
 }
 if d.join("half.vdb").exists(){
   let h=std::fs::read(d.join("half.vdb"))?;
   out.insert("half_density".into(),read_sparse_grid::<1>(&h,"density").map(|g|dump(&g,&coords)).unwrap_or(Value::Null));
   out.insert("half_velocity".into(),read_sparse_grid::<3>(&h,"velocity").map(|g|dump(&g,&coords)).unwrap_or(Value::Null));
 }
 if d.join("again.vdb").exists(){let t=std::fs::read(d.join("again.vdb"))?;out.insert("again_density".into(),dump(&read_sparse_grid::<1>(&t,"density").ok_or("again density")?,&coords));out.insert("again_velocity".into(),dump(&read_sparse_grid::<3>(&t,"velocity").ok_or("again vector")?,&coords));}
 std::fs::write(d.join("rust.json"),serde_json::to_vec_pretty(&out)?)?;Ok(())
}