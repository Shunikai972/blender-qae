//! Blender 5.2 mesh primitive kernels. Surface coordinates and polygon ordering
//! are defined by the grid and cuboid topology, not a rescaled generic mesh.
//! UV is an evaluated corner field (Vec3 socket via float2->float3), not a
//! per-vertex texture: its six cuboid islands remain separate at seams.
#[path="curves.rs"] pub(crate) mod curves;
#[path="ico.rs"] mod ico;
#[path="radial.rs"] mod radial;
use crate::{CatalogValue as V,ListElementKind as K};
use crate::w2_mesh_ops::{normals,v32};
use aether_geometry::{Mesh,Face};
use std::collections::BTreeMap;
type P=BTreeMap<String,V>;
type R<T>=Result<T,String>;
type F3=[f32;3];
type U2=[f32;2];
const MAX_VERTS:u64=500_000;
const MAX_CORNERS:u64=1_000_000;
const MAX_EDGES:u64=1_000_000;
#[derive(Debug)]
struct Primitive{mesh:Mesh,uv:Option<Vec<U2>>}
fn int(p:&P,k:&str,d:i32)->R<i32>{
    match p.get(k){
        None=>Ok(d),
        Some(V::Int(v))=>i32::try_from(*v).map_err(|_|format!("{k}: int32 out of range")),
        Some(V::Float(v))if v.is_finite()&&v.trunc()>=i32::MIN as f64&&v.trunc()<=i32::MAX as f64=>Ok(v.trunc()as i32),
        _=>Err(format!("{k}: integer input required"))
    }
}
fn f32_checked(v:f64,k:&str)->R<f32>{let v=v as f32;if v.is_finite(){Ok(v)}else{Err(format!("{k}: nonfinite parameter"))}}
fn scalar(p:&P,k:&str,d:f32)->R<f32>{
    match p.get(k){None=>Ok(d),Some(V::Float(v))=>f32_checked(*v,k),Some(V::Int(v))=>f32_checked(*v as f64,k),_=>Err(format!("{k}: numeric input required"))}
}
fn vector(p:&P,k:&str,d:F3)->R<F3>{
    match p.get(k){None=>Ok(d),Some(V::Vec3(v))=>v32(*v),_=>Err(format!("{k}: vector input required"))}
}
fn text<'a>(p:&'a P,k:&str,d:&'a str)->R<&'a str>{
    match p.get(k){None=>Ok(d),Some(V::Text(s))=>Ok(s),_=>Err(format!("{k}: text input required"))}
}
fn check(v:u64,e:u64,c:u64)->R<()>{
    if v>MAX_VERTS||e>MAX_EDGES||c>MAX_CORNERS{return Err("mesh primitive allocation budget exceeded".into())}
    Ok(())
}
fn mesh(name:&str,positions:Vec<F3>,edges:Option<Vec<[u32;2]>>,faces:Vec<Face>,uv:Option<Vec<U2>>)->R<Primitive>{
    if positions.iter().flatten().any(|v|!v.is_finite())||uv.as_ref().is_some_and(|v|v.iter().flatten().any(|v|!v.is_finite())){return Err("nonfinite generated primitive".into());}
    let mut m=Mesh::new(name,positions.into_iter().map(|p|p.map(f64::from)).collect(),faces);
    if let Some(es)=edges{m.edges=es;}
    m.source_precision=aether_core::NumericPrecision::F32;
    normals(&mut m)?;
    Ok(Primitive{mesh:m,uv})
}
fn face<const N:usize>(vs:[u32;N])->Face{Face{vertices:vs.to_vec(),material_index:0,smooth:false}}
fn empty(name:&str)->R<Primitive>{mesh(name,vec![],Some(vec![]),vec![],None)}
fn line(name:&str,start:F3,delta:F3,count:i32)->R<Primitive>{
    if count<1{return empty(name);}
    check(count as u64,(count-1)as u64,0)?;
    let positions=(0..count).map(|i|std::array::from_fn(|j|start[j]+delta[j]*i as f32)).collect();
    let edges=(0..count-1).map(|i|[i as u32,(i+1)as u32]).collect();
    mesh(name,positions,Some(edges),vec![],None)
}
fn mesh_line(p:&P)->R<Primitive>{
    let mode=text(p,"Mode","OFFSET")?;
    let count_mode=text(p,"Count Mode","TOTAL")?;
    if !matches!(count_mode,"TOTAL"|"RESOLUTION"){return Err("unsupported Mesh Line count mode".into());}
    let start=vector(p,"Start Location",[0.;3])?;
    if mode=="OFFSET"{
        return line("Line",start,vector(p,"Offset",[0.,0.,1.])?,int(p,"Count",10)?);
    }
    if mode!="END_POINTS"{return Err("unsupported Mesh Line mode".into());}
    if p.contains_key("End Location")&&p.contains_key("Offset"){return Err("conflicting Mesh Line endpoint aliases".into());}
    let end=vector(p,if p.contains_key("End Location"){"End Location"}else{"Offset"},[0.,0.,1.])?;
    let total:F3=std::array::from_fn(|j|end[j]-start[j]);
    if count_mode=="TOTAL"{
        let n=int(p,"Count",10)?;
        if n<1{return empty("Line");}
        return line("Line",start,if n==1{[0.;3]}else{total.map(|v|v/((n-1)as f32))},n);
    }
    let r=scalar(p,"Resolution",1.)?.max(0.0001);
    let len=(total[0]*total[0]+total[1]*total[1]+total[2]*total[2]).sqrt();
    let n=len/r+1.;
    if !n.is_finite()||n>MAX_VERTS as f32{return Err("Mesh Line resolution exceeds allocation budget".into());}
    let delta=if len>1e-17{total.map(|v|(v/len)*r)}else{[0.;3]};
    line("Line",start,delta,n as i32)
}
fn grid(name:&str,nx:i32,ny:i32,sx:f32,sy:f32,with_uv:bool)->R<Primitive>{
    if nx<1||ny<1{return empty(name);}
    let (nx,ny)=(nx as u64,ny as u64);
    let (ex,ey)=(nx-1,ny-1);
    let verts=nx.checked_mul(ny).ok_or("grid size overflow")?;
    let edges=ex.checked_mul(ny).and_then(|a|nx.checked_mul(ey).and_then(|b|a.checked_add(b))).ok_or("grid edge count overflow")?;
    let corners=ex.checked_mul(ey).and_then(|a|a.checked_mul(4)).ok_or("grid corner count overflow")?;
    check(verts,edges,corners)?;
    let (nx,ny,ex,ey)=(nx as u32,ny as u32,ex as u32,ey as u32);
    let dx=if ex==0{0.}else{sx/ex as f32};
    let dy=if ey==0{0.}else{sy/ey as f32};
    let (cx,cy)=(ex as f32*0.5,ey as f32*0.5);
    let mut p=Vec::with_capacity(verts as usize);
    let mut e=Vec::with_capacity(edges as usize);
    let mut f=Vec::with_capacity((corners/4)as usize);
    for x in 0..nx{
        for y in 0..ny{p.push([(x as f32-cx)*dx,(y as f32-cy)*dy,0.]);}
        for y in 0..ey{let a=x*ny+y;e.push([a,a+1]);}
    }
    for y in 0..ny{for x in 0..ex{let a=x*ny+y;e.push([a,a+ny]);}}
    for x in 0..ex{for y in 0..ey{let a=x*ny+y;f.push(face([a,a+ny,a+ny+1,a+1]));}}
    let uv=with_uv.then(||{
        let u=if sx==0.{0.}else{1./sx};let v=if sy==0.{0.}else{1./sy};
        f.iter().flat_map(|f|f.vertices.iter().map(|&i|{let co=p[i as usize];[(co[0]+sx*0.5)*u,(co[1]+sy*0.5)*v]})).collect()
    });
    mesh(name,p,Some(e),f,uv)
}
fn mesh_circle(p:&P)->R<Primitive>{
    let n=int(p,"Vertices",32)?;
    let radius=scalar(p,"Radius",1.)?;
    let fill=text(p,"Fill Type","NONE")?;
    if !matches!(fill,"NONE"|"NGON"|"TRIANGLE_FAN"){return Err("unsupported circle fill type".into());}
    if n<3{return empty("Circle");}
    let n=n as u64;let fan=fill=="TRIANGLE_FAN";
    check(n+(fan as u64),if fan{2*n}else{n},if fan{3*n}else if fill=="NGON"{n}else{0})?;
    let n=n as u32;
    let a=(std::f64::consts::TAU/f64::from(n))as f32;
    let mut positions=(0..n).map(|i|{let a=i as f32*a;[a.cos()*radius,a.sin()*radius,0.]}).collect::<Vec<_>>();
    let mut edges=(0..n).map(|i|[i,(i+1)%n]).collect::<Vec<_>>();
    let faces=match fill{
        "NONE"=>vec![],
        "NGON"=>vec![Face{vertices:(0..n).collect(),material_index:0,smooth:false}],
        _=>{
            positions.push([0.;3]);edges.extend((0..n).map(|i|[n,i]));
            (0..n).map(|i|face([i,(i+1)%n,n])).collect()
        }
    };
    mesh("Circle",positions,Some(edges),faces,None)
}
// Coordinates -> surface-only index. Interior XY sections contain a perimeter
// in row-major order; bottom and top are complete XY grids.
struct Surface{nx:u32,ny:u32,nz:u32}
impl Surface{
    fn section(&self)->u32{2*self.nx+2*(self.ny-2)}
    fn id(&self,[x,y,z]:[u32;3])->u32{
        if z==0{return y*self.nx+x;}
        if z==self.nz-1{return self.nx*self.ny+(self.nz-2)*self.section()+y*self.nx+x;}
        let start=self.nx*self.ny+(z-1)*self.section();
        if y==0{return start+x;}
        if y==self.ny-1{return start+self.nx+2*(self.ny-2)+x;}
        debug_assert!(x==0||x==self.nx-1);
        start+self.nx+2*(y-1)+((x>0)as u32)
    }
}
fn cuboid(size:F3,n:[i32;3],with_uv:bool)->R<Primitive>{
    let [nx,ny,nz]=n.map(|v|v as u64);
    let (ex,ey,ez)=(nx-1,ny-1,nz-1);
    // Area-based check; do not allocate or compute the possibly enormous full volume.
    let faces=ex.checked_mul(ey).and_then(|a|ey.checked_mul(ez).and_then(|b|a.checked_add(b))).and_then(|v|ez.checked_mul(ex).and_then(|x|v.checked_add(x))).and_then(|v|v.checked_mul(2)).ok_or("cuboid face count overflow")?;
    let corners=faces.checked_mul(4).ok_or("cuboid corner count overflow")?;
    let vertices=2*nx*ny+(nz-2)*(2*nx+2*(ny-2));
    check(vertices,2*faces,corners)?;
    let (nx,ny,nz,ex,ey,ez)=(nx as u32,ny as u32,nz as u32,ex as u32,ey as u32,ez as u32);
    let s=Surface{nx,ny,nz};
    let delta=[size[0]/ex as f32,size[1]/ey as f32,size[2]/ez as f32];
    let mut p=Vec::with_capacity(vertices as usize);
    let mut f=Vec::with_capacity(faces as usize);
    let mut uv=with_uv.then(||Vec::with_capacity(corners as usize));
    let coord=|x:u32,y:u32,z:u32|{let q=[x,y,z];std::array::from_fn(|i|-size[i]*0.5+delta[i]*q[i]as f32)};
    for z in 0..nz {for y in 0..ny{
        if z==0||z==ez||y==0||y==ey{for x in 0..nx{p.push(coord(x,y,z));}}
        else{p.push(coord(0,y,z));p.push(coord(ex,y,z));}
    }}
    let (du,dv,dw)=(0.25/ex as f32,0.25/ey as f32,0.25/ez as f32);
    let mut add=|side:usize,q:[[u32;3];4]|{
        f.push(face(q.map(|c|s.id(c))));
        if let Some(uv)=uv.as_mut(){uv.extend(q.map(|[x,y,z]|{let (x,y,z)=(x as f32*du,y as f32*dv,z as f32*dw);
            match side{0=>[0.25+x,0.375-y],1=>[0.25+x,0.375+z],2=>[0.25+x,0.625+y],3=>[1.-x,0.375+z],4=>[0.25-y,0.375+z],_=>[0.5+y,0.375+z]}
        }));}
    };
    for y in 0..ey{for x in 0..ex{add(0,[[x,y,0],[x,y+1,0],[x+1,y+1,0],[x+1,y,0]]);}}
    for z in 0..ez{for x in 0..ex{add(1,[[x,0,z],[x+1,0,z],[x+1,0,z+1],[x,0,z+1]]);}}
    for y in 0..ey{for x in 0..ex{add(2,[[x,y,ez],[x+1,y,ez],[x+1,y+1,ez],[x,y+1,ez]]);}}
    for z in 0..ez{for x in 0..ex{add(3,[[x,ey,z],[x,ey,z+1],[x+1,ey,z+1],[x+1,ey,z]]);}}
    for z in 0..ez{for y in 0..ey{add(4,[[0,y,z],[0,y,z+1],[0,y+1,z+1],[0,y+1,z]]);}}
    for z in 0..ez{for y in 0..ey{add(5,[[ex,y,z],[ex,y+1,z],[ex,y+1,z+1],[ex,y,z+1]]);}}
    debug_assert_eq!(p.len(),vertices as usize);debug_assert_eq!(f.len(),faces as usize);
    mesh("Cube",p,None,f,uv)
}
fn mesh_cube(p:&P,with_uv:bool)->R<Primitive>{
    let aliases=["SizeX","SizeY","SizeZ"];
    if p.contains_key("Size")&&aliases.iter().any(|k|p.contains_key(*k)){return Err("conflicting Cube size aliases".into());}
    let size=if p.contains_key("Size"){vector(p,"Size",[1.;3])?}else{[scalar(p,"SizeX",1.)?,scalar(p,"SizeY",1.)?,scalar(p,"SizeZ",1.)?]};
    let n=[int(p,"Vertices X",2)?,int(p,"Vertices Y",2)?,int(p,"Vertices Z",2)?];
    if n.iter().any(|&v|v<1){return empty("Cube");}
    let axes=(0..3).filter(|&i|n[i]>1).collect::<Vec<_>>();
    if axes.len()<2{
        let mut start=[0.;3];let mut delta=[0.;3];let count=if let Some(&i)=axes.first(){start[i]=-size[i]*0.5;delta[i]=size[i]/((n[i]-1)as f32);n[i]}else{1};
        let mut r=line("Cube",start,delta,count)?;
        r.uv=with_uv.then(Vec::new);
        return Ok(r);
    }
    if axes.len()==2{
        if n[2]==1{return grid("Cube",n[0],n[1],size[0],size[1],with_uv);}
        let mut r=if n[1]==1{
            let mut r=grid("Cube",n[0],n[2],size[0],size[2],with_uv)?;
            for v in &mut r.mesh.vertices{*v=[v[0],0.,v[1]];}r
        }else{
            let mut r=grid("Cube",n[2],n[1],size[2],size[1],with_uv)?;
            for v in &mut r.mesh.vertices{*v=[0.,v[1],-v[0]];}r
        };
        normals(&mut r.mesh)?;return Ok(r);
    }
    let mut r=cuboid(size,n,with_uv)?;
    if size.iter().all(|v|*v>0.){
        r.mesh.analytical_source=Some(aether_geometry::AnalyticalPrimitive::Box{size:size.map(f64::from)});
    }
    Ok(r)
}
fn generate(node:&str,p:&P,uv:bool)->R<Primitive>{
    match node{
        "GeometryNodeMeshLine"=>mesh_line(p),
        "GeometryNodeMeshCircle"=>mesh_circle(p),
        "GeometryNodeMeshGrid"=>grid("Grid",int(p,"Vertices X",3)?,int(p,"Vertices Y",3)?,scalar(p,"Size X",1.)?,scalar(p,"Size Y",1.)?,uv),
        "GeometryNodeMeshCube"=>mesh_cube(p,uv),
        "GeometryNodeMeshIcoSphere"=>ico::generate(p,uv),
        "GeometryNodeMeshUVSphere"=>radial::sphere(p,uv),
        _=>Err("unknown primitive".into())
    }
}
fn run(node:&str,p:&P)->R<V>{
    let out=text(p,"Output","Mesh")?;
    let need_uv=matches!(out,"UV Map"|"UV Map Domain");
    if need_uv&&!matches!(node,"GeometryNodeMeshCube"|"GeometryNodeMeshGrid"|"GeometryNodeMeshIcoSphere"){return Err("primitive has no UV output".into());}
    let Primitive{mesh,uv}=generate(node,p,need_uv)?;
    match out{
        "Mesh"|"Geometry"=>Ok(V::Geometry(mesh)),
        "UV Map Domain"=>Ok(V::Text(if uv.is_some(){"CORNER"}else{"NONE"}.into())),
        "UV Map"=>{
            let uv=uv.unwrap_or_default();
            if uv.len()>100_000{return Err("UV field list item budget".into());}
            let values=uv.into_iter().map(|u|V::Vec3([f64::from(u[0]),f64::from(u[1]),0.])).collect::<Vec<_>>();
            crate::w2_lists::validate(K::Vec3,&values).map_err(str::to_owned)?;
            Ok(V::List{element:K::Vec3,values})
        }
        _=>Err("unknown primitive output".into())
    }
}
pub(crate) fn route(node:&str,p:&P)->Option<V>{
    if curves::handles(node){return Some(curves::generate(node,p).unwrap_or_else(V::InvalidInput));}
    if let Some(v)=radial::route(node,p){return Some(v);}
    if !matches!(node,"GeometryNodeMeshLine"|"GeometryNodeMeshGrid"|"GeometryNodeMeshCircle"|"GeometryNodeMeshCube"|"GeometryNodeMeshIcoSphere"){return None;}
    Some(run(node,p).unwrap_or_else(V::InvalidInput))
}
pub(crate) fn legacy_mesh(node:&str,p:&P,label:&str)->R<Mesh>{
    let mut m=generate(node,p,false)?.mesh;
    m.name=label.into();
    Ok(m)
}

