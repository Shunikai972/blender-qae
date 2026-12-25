#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face,ShapeKey};
use aether_io::{export_fbx_binary,fbx_import::models,usda::advanced::*,fbx_binary::{export_fbx_rig_motion,BoneTrsTrack,MorphTrack}};
use aether_rigging::{Armature,Bone,SkinWeights};
use std::{fs,path::Path};
use serde_json::{json,Value};
fn qz(deg:f64)->[f64;4]{let(s,c)=(deg.to_radians()/2.).sin_cos();[c,0.,0.,s]}
fn oriented(i:usize,t:f64)->[f64;4]{
    // Alternating axes & noncommuting products; independent of imported Blender matrices.
    let axis=if i%3==0{[1.,2.,-0.7]}else if i%3==1{[-0.4,1.,2.]}else{[1.1,-0.8,0.3]};
    let l=(axis.iter().map(|x|x*x).sum::<f64>()).sqrt();
    let (a,b)=((4.7*(i+1) as f64+t*(8.1+i as f64)).to_radians()/2.).sin_cos();
    [b,axis[0]*a/l,axis[1]*a/l,axis[2]*a/l]
}
fn mk_mesh()->Mesh{
    let p=vec![[0.,0.,0.],[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]];
    Mesh::new("Marker",p,[[0,2,1],[0,1,3],[0,3,2],[1,2,3]].into_iter().map(|f|Face{vertices:f.into(),material_index:0,smooth:false}).collect())
}
fn make_rig(d:&Path,n:usize,usd:bool)->Value{
    let mut m=mk_mesh();m.material_slots=vec!["Clay".into(),"Gold".into()];
    for (i,f) in m.faces.iter_mut().enumerate(){f.material_index=(i%2) as u32;}
    for j in 0..2 {m.shape_keys.push(ShapeKey{name:format!("Flex{j}"),value:0.,offsets:(0..4).map(|k|if j==0{[0.1*k as f64,0.,-0.1]}else{[0.,0.07*(k+1) as f64,0.12]}).collect()});}
    {
        for j in 0..2{m.uv_layers.push(aether_geometry::UvLayer{name:format!("UV{j}"),face_corner_uvs:m.faces.iter().enumerate().map(|(i,f)|f.vertices.iter().map(|&v|[v as f32*0.25+i as f32*0.125+j as f32*0.0625,(v as f32-i as f32)*0.125]).collect()).collect()});}
        m.vertex_colors.insert("Tint".into(),vec![[1.,0.25,0.,1.],[0.125,0.5,0.75,1.],[0.5,1.,0.25,1.],[0.,0.,1.,1.]]);
        let normals=m.faces.iter().enumerate().flat_map(|(i,f)|{
            let z=m.face_normals[i]; f.vertices.iter().map(move |&v|{
                let p=[z[0]+0.12*v as f64,z[1]-0.13,z[2]+0.09];let l=p.iter().map(|x|x*x).sum::<f64>().sqrt();
                p.map(|x|(x/l) as f32)
            })}).collect();
        m.custom_attributes.push(aether_geometry::CustomAttribute{name:"fbx_corner_normals".into(),domain:"CORNER".into(),values:aether_geometry::AttributeValues::Vec3(normals)});
    }
    let mut arm=Armature::new("Rig");let mut rest=vec![];let mut pos=Vec::<[f64;3]>::new();
    for i in 0..n {let p=if i==0{None}else if n==5&&i>=3{Some(i-3)}else{Some(i-1)};
        let local=if i==0{[0.2,0.1,-0.1]}else{[if i%2==0{0.3}else{-0.22},0.87,0.1]};
        let head=std::array::from_fn(|k|local[k]+p.map_or(0.,|j|pos[j][k]));pos.push(head);
        arm.add_bone(Bone::new(&format!("J{i:02}"),p.map(|j|format!("J{j:02}")),head,[head[0],head[1]+0.55,head[2]]));
        rest.push(JointTrs{translation:local,rotation:if usd&&n==7{oriented(i,0.)}else{qz(if usd{(i as f64+1.)*3.1}else{0.})},scale:[1.;3]});
    }
    let skin=SkinWeights{vertex_influences:(0..4).map(|i|if n==2{vec![(0,0.25),(1,0.75)]}else{
        [0,1,n-2,n-1].into_iter().zip([0.125,0.1875,0.3125,0.375].into_iter().cycle().skip(i).take(4)).collect()}).collect()};
    let times=[1,4,9];let mut keys=vec![];let mut frames=vec![];
    for (f,&time) in times.iter().enumerate(){
        let t=f as f64;let mut joints=vec![];let mut trs=vec![];
        for (i,r) in rest.iter().enumerate(){let i=i as f64;
            let a=(if usd{(i+1.)*3.1}else{0.})+t*(7.+i);
            let translation=[r.translation[0]+t*0.13,r.translation[1]+t*0.02*(i+1.),r.translation[2]-t*0.031];
            // Powers of two and exact binary fractions are representable in half3 (USD scale).
            let scale=if i==0.{[1.+t*0.0625,1.-t*0.03125,1.+t*0.125]}else{[1.;3]};
            trs.push((translation,[0.,0.,a],scale));
            joints.push(JointTrs{translation,rotation:if usd&&n==7{oriented(i as usize,t)}else{qz(a)},scale});
        }
        keys.push(trs);frames.push(RigFrame{frame:time,joints,blend_weights:vec![0.3125*t as f32,0.8125-t as f32*0.25]});
    }
    let title=format!("{}{}",if usd{"usd"}else{"fbx"},n);
    let mut out=json!({});let inputs=RigSamples{rest,frames};
    if usd{
        let text=export_rig(&m,&arm,&skin,&inputs).unwrap();fs::write(d.join(format!("{title}.usda")),text).unwrap();
        for uv in &m.uv_layers{out[&uv.name]=json!(m.faces.iter().zip(&uv.face_corner_uvs).map(|(f,r)|{
            let mut rows=f.vertices.iter().zip(r).collect::<Vec<_>>();rows.sort_by_key(|r|*r.0);rows.into_iter().map(|r|r.1).collect::<Vec<_>>()}).collect::<Vec<_>>());}
        out["colors"]=json!(m.faces.iter().map(|f|{let mut v=f.vertices.clone();v.sort_unstable();v.iter().map(|&i|m.vertex_colors["Tint"][i as usize]).collect::<Vec<_>>()}).collect::<Vec<_>>());
        if let aether_geometry::AttributeValues::Vec3(ns)=&m.custom_attributes[0].values {let ns=blender_normals::flat_corner_normals(&m,ns).unwrap();let mut off=0;out["normals"]=json!(m.faces.iter().map(|f|{
            let mut r=f.vertices.iter().zip(&ns[off..off+f.vertices.len()]).collect::<Vec<_>>();off+=f.vertices.len();r.sort_by_key(|x|*x.0);r.into_iter().map(|x|x.1).collect::<Vec<_>>()}).collect::<Vec<_>>());}

    }else{
        let mut ts=vec![];let mut rs=vec![];let mut ss=vec![];
        for i in 0..n{ts.push((0..3).map(|k|(times[k] as f64,keys[k][i].0)).collect::<Vec<_>>());
            rs.push((0..3).map(|k|(times[k] as f64,keys[k][i].1)).collect::<Vec<_>>());
            ss.push((0..3).map(|k|(times[k] as f64,keys[k][i].2)).collect::<Vec<_>>());}
        let tracks=(0..n).map(|i|BoneTrsTrack{bone:&arm.bones[i].name,translations:&ts[i],rotations:&rs[i],scales:&ss[i]}).collect::<Vec<_>>();
        let shapes=(0..2).map(|j|inputs.frames.iter().map(|k|(f64::from(k.frame),f64::from(k.blend_weights[j]))).collect::<Vec<_>>()).collect::<Vec<_>>();
        let morphs=(0..2).map(|j|MorphTrack{shape:&m.shape_keys[j].name,keys:&shapes[j]}).collect::<Vec<_>>();
        let b=export_fbx_rig_motion("Body",&m,&arm,&skin,&tracks,&[],&morphs).unwrap();
        let scene=aether_io::fbx_import::import_fbx_scene(&b).unwrap();
        let exported=&scene.meshes[0];
        let aligned=|s:Vec<Value>|{let mut start=0;m.faces.iter().map(|f|{
            let mut rows=f.vertices.iter().copied().zip(s[start..start+f.vertices.len()].iter().cloned()).collect::<Vec<_>>();start+=f.vertices.len();rows.sort_by_key(|r|r.0);rows.into_iter().map(|r|r.1).collect::<Vec<_>>()}).collect::<Vec<_>>()};
        for uv in &exported.uv_layers{out[&uv.name]=json!(aligned(uv.face_corner_uvs.iter().flatten().map(|x|json!(x)).collect()));}
        let colors=&exported.vertex_colors["Tint"];out["colors"]=json!(aligned(m.faces.iter().flat_map(|f|f.vertices.iter().map(|&i|json!(colors[i as usize]))).collect()));
        if let aether_geometry::AttributeValues::Vec3(n)=&exported.custom_attributes.iter().find(|a|a.name=="fbx_corner_normals").unwrap().values {let n=blender_normals::flat_corner_normals(exported,n).unwrap();out["normals"]=json!(aligned(n.iter().map(|x|json!(x)).collect()));}
        let clips=aether_io::fbx_import::clips::read(&b).unwrap();let clip=clips.values().next().unwrap();
        let layer=clip.layers.values().next().unwrap();assert_eq!(layer.curves.len(),9*n+2);
        let mut mats=vec![]; let mut verts=vec![];let mut import_mats=vec![];let fbx_nodes=models::read(&b).unwrap();let decoded=aether_io::fbx_import::skin::read(&b).unwrap();let mut import_verts=vec![];
        for frame in [2,6] {
            let time=((frame-1) as f64/24.*aether_io::fbx_import::clips::TICKS_PER_SECOND as f64).round() as i64;
            let mut k=RigFrame{frame,joints:inputs.rest.clone(),blend_weights:vec![0.;2]};
            for c in &layer.curves {
                if c.property=="DeformPercent"{let j=m.shape_keys.iter().position(|k|k.name==c.target).unwrap();k.blend_weights[j]=(c.sample(time).unwrap()*0.01) as f32;continue;}
                let i=arm.bone_index(&c.target).unwrap();let axis=["d|X","d|Y","d|Z"].iter().position(|&s|s==c.component).unwrap();
                let v=c.sample(time).unwrap(); match c.property.as_str() {
                "Lcl Translation"=>k.joints[i].translation[axis]=v, "Lcl Scaling"=>k.joints[i].scale[axis]=v,
                "Lcl Rotation" if axis==2=>k.joints[i].rotation=qz(v),"Lcl Rotation"=>assert_eq!(v,0.), _=>panic!("curve {}",c.property)}}
            import_verts.push(decoded[0].evaluate(&fbx_nodes,layer,time).unwrap());
            let raw_world=arm.bones.iter().map(|b|{let id=fbx_nodes.nodes.iter().find(|(_,n)|n.name==b.name).unwrap().0;
                fbx_nodes.world_at(*id,false,layer,time).unwrap()}).collect::<Vec<_>>();import_mats.push(raw_world);
            let (wm,vs)=evaluate(&m,&arm,&skin,&inputs.rest,&k).unwrap();mats.push(wm);verts.push(vs);
        }
        out["import_clip_vertices"]=json!(import_verts);out["import_clip_matrices"]=json!(import_mats);out["clip_matrices"]=json!(mats);out["clip_vertices"]=json!(verts);
        fs::write(d.join(format!("{title}.fbx")),b).unwrap();
    }
    let rest_mat=inputs.rest.iter().map(|t|t.matrix().unwrap()).collect::<Vec<_>>();
    out["bind"]=json!(world_matrices(&arm,&rest_mat).unwrap());
    for (j,key) in ["matrices","vertices","morphs"].into_iter().enumerate(){
        out[key]=json!(inputs.frames.iter().map(|k|{let(w,v)=evaluate(&m,&arm,&skin,&inputs.rest,k).unwrap();match j{0=>json!(w),1=>json!(v),_=>json!(&k.blend_weights)}}).collect::<Vec<_>>());
    }
    out["materials"]=json!(m.faces.iter().map(|f|&m.material_slots[f.material_index as usize]).collect::<Vec<_>>());
    out["shapes"]=json!(m.shape_keys.iter().map(|k|&k.offsets).collect::<Vec<_>>());
    out["weights"]=json!(skin.vertex_influences.iter().map(|r|{let mut w=vec![0.;n];for &(i,v) in r{w[i]=v;}w}).collect::<Vec<_>>());out
}
fn main(){
    let args:Vec<_>=std::env::args().skip(1).collect();let d=Path::new(&args[1]);
    if args[0]=="make" {
        let m=mk_mesh();fs::write(d.join("base.fbx"),export_fbx_binary(&[("Marker",&m)])).unwrap();
        let mut all=json!({});for n in [2,5,7,10]{all[format!("usd{n}")]=make_rig(d,n,true);}all["fbx2"]=make_rig(d,2,false);println!("{all}");
    }else if args[0]=="bench"{
        let n=32usize;let count=8192usize;let repetitions=7usize;
        let mut arm=Armature::new("Bench");let mut rest=Vec::new();let mut pose=Vec::new();
        for i in 0..n{arm.add_bone(Bone::new(format!("j{i}"),i.checked_sub(1).map(|p|format!("j{p}")),[0.,i as f64,0.],[0.,i as f64+1.,0.]));
            let t=JointTrs{translation:[0.,0.33,0.],rotation:oriented(i,0.),scale:[1.;3]};rest.push(t);pose.push(JointTrs{rotation:oriented(i,2.),..t});}
        let mesh=Mesh::new("bench",(0..count).map(|i|[(i%97) as f64/31.,(i%71) as f64/9.,(i%29) as f64/17.]).collect(),vec![]);
        let skin=SkinWeights{vertex_influences:(0..count).map(|i|(0..4).map(|j|((i+j*7)%n,0.25)).collect()).collect()};
        let f=RigFrame{frame:5,joints:pose,blend_weights:vec![]};
        let mut times=vec![];let mut checksum=0.;
        for _ in 0..repetitions{let start=std::time::Instant::now();
           let (_,p)=evaluate(&mesh,&arm,&skin,&rest,&f).unwrap();times.push(start.elapsed().as_secs_f64()*1000.);
           checksum=std::hint::black_box(p.iter().map(|p|p[0]+p[1]+p[2]).sum::<f64>());}
        println!("{}",json!({"native_profile":"dev unoptimized","bones":n,"vertices":count,"influences_per_vertex":4,"runs_ms":times,"vertex_checksum":checksum}));
     }else if args[0]=="stacks"{
        let bytes=fs::read(d).unwrap();let nodes=models::read(&bytes).unwrap();
        let id=nodes.nodes.iter().find(|(_,m)|m.name=="Carrier").unwrap().0;
        let clips=aether_io::fbx_import::clips::read(&bytes).unwrap();let mut result=std::collections::BTreeMap::new();
        for clip in clips.values(){
            assert_eq!(clip.layers.len(),1);let layer=clip.layers.values().next().unwrap();
            let origin=layer.curves.iter().filter_map(|c|c.key_times.first()).copied().min().unwrap();
            let xyz=[1,2,4,6,9].map(|f|{let t=origin+((f-1) as f64/24.*aether_io::fbx_import::clips::TICKS_PER_SECOND as f64).round() as i64;
                let w=mul(nodes.source_to_blender,nodes.world_at(*id,false,layer,t).unwrap());[w[0][3],w[1][3],w[2][3]]});
            result.insert(clip.name.clone(),xyz);
        }println!("{}",json!(result));
    }else if args[0]=="models"{
        let bytes=fs::read(d).unwrap();let s=models::read(&bytes).unwrap();
        let id=s.nodes.iter().find(|(_,n)|n.name=="Marker").unwrap().0;
        let world=mul(s.source_to_blender,s.blender_object_world(*id,true).unwrap());
        println!("{}",json!(world));
    }else if args[0]=="usdc-animation"{
        let data=fs::read(d).unwrap();let clips=aether_io::usdc_anim::skel::read(&data).unwrap();assert_eq!(clips.len(),1);
        let c=&clips[0];
        let f=[1.,2.5,4.,7.,9.];
        println!("{}",json!({"joints":c.joints,"blend_names":c.blends,"translations":f.map(|t|c.translations.linear(t).unwrap()),
            "rotations":f.map(|t|c.rotations.spherical(t).unwrap()),"scales":f.map(|t|c.scales.linear(t).unwrap()),
            "blend_weights":f.map(|t|c.weights.linear(t).unwrap().iter().map(|x|x[0]).collect::<Vec<_>>())}));
    }else if args[0]=="bindings" {
        let c=aether_io::usdc_ext::import_usdc_shade_and_skel(&fs::read(d).unwrap()).unwrap();
        println!("{}",json!(c.mesh_bindings.iter().map(|b|json!([b.mesh_path,b.skeleton_path,b.joint_indices,b.joint_weights])).collect::<Vec<_>>()));
    }else if args[0]=="compose" {
        let c=aether_io::usdc_composition::resolve_usdc_composition(&fs::read(d).unwrap(),
          &|key| if key=="usd5.usdc"{fs::read(d.parent()?.join(key)).ok()}else{None},4).unwrap();
        println!("{}",json!(c.prim_types));
    }else if args[0]=="usdc"{
        let s=aether_io::usdc_ext::import_usdc_shade_and_skel(&fs::read(d).unwrap()).unwrap();
        println!("{}",json!(s.skeletons.iter().map(|x|json!({"path":x.path,"joints":x.joints,"bind":x.bind_transforms,"rest":x.rest_transforms,"indices":x.joint_indices,"weights":x.joint_weights})).collect::<Vec<_>>()));
    }else{panic!("make, models, usdc");}
}
