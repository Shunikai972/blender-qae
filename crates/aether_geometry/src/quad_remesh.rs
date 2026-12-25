//! Conforming quad patches with Jacobi relaxation on the original piecewise-linear surface.
//! This is an independent solver, not the QuadriFlow field optimizer.
mod cut;
mod reduce;
mod rect_chart_w2;
mod orientation_w2;
mod matching;
mod transition;
mod field;
mod transfer;
pub use field::{cross_field,CrossField};
use crate::{canon_edge, Bvh, Face, Mesh};
use aether_core::AetherError;
use aether_math::Vec3;
use std::collections::{BTreeMap, BTreeSet};

type Result<T> = std::result::Result<T, AetherError>;
const MAX_FACES: usize = 250_000;
const MAX_VERTS: usize = 1_000_000;
fn invalid(s: &str) -> AetherError {
    AetherError::InvalidInput(format!("Quad remesh: {s}"))
}

#[derive(Clone, Copy)]
pub struct QuadOptions {
    pub target_faces: usize,
    pub iterations: usize,
    pub preserve_sharp: bool,
    pub preserve_boundary: bool,
}
impl Default for QuadOptions {
    fn default() -> Self {
        Self {
            target_faces: 1000,
            iterations: 5,
            preserve_sharp: true,
            preserve_boundary: true,
        }
    }
}
struct Patch {
    points: Vec<Vec3>,
    quads: Vec<([u32; 4], u32, bool)>,
}
impl Patch {
    fn push(&mut self, p: Vec3) -> Result<u32> {
        if self.points.len() >= MAX_VERTS {
            return Err(invalid("vertex budget exceeded"));
        }
        let i = self.points.len() as u32;
        self.points.push(p);
        Ok(i)
    }
    // Edge samples are keyed in canonical orientation, including the integer parameter.
    fn edge(
        &mut self,
        cache: &mut BTreeMap<([u32; 2], usize), u32>,
        a: u32,
        b: u32,
        i: usize,
        n: usize,
    ) -> Result<u32> {
        if i == 0 {
            return Ok(a);
        }
        if i == n {
            return Ok(b);
        }
        let key = (canon_edge(a, b), if a < b { i } else { n - i });
        if let Some(&j) = cache.get(&key) {
            return Ok(j);
        }
        let t = i as f64 / n as f64;
        let j = self.push(self.points[a as usize] * (1. - t) + self.points[b as usize] * t)?;
        cache.insert(key, j);
        Ok(j)
    }
    // Opposite edges must receive the same number of segments. Group them into
    // strips, then minimize log-aspect error at a small set of candidate scales.
    fn frequencies(&self, target: usize, uniform: usize) -> Vec<[usize; 2]> {
        let mut index = BTreeMap::new();
        let mut parent = Vec::new();
        fn root(p: &mut [usize], mut i: usize) -> usize {
            while p[i] != i {
                p[i] = p[p[i]];
                i = p[i]
            }
            i
        }
        let mut strips = vec![];
        for &(q, _, _) in &self.quads {
            let ids: [usize; 4] = std::array::from_fn(|j| {
                let e = canon_edge(q[j], q[(j + 1) % 4]);
                *index.entry(e).or_insert_with(|| {
                    let i = parent.len();
                    parent.push(i);
                    i
                })
            });
            for j in 0..2 {
                let a = root(&mut parent, ids[j]);
                let b = root(&mut parent, ids[j + 2]);
                parent[a] = b;
            }
            strips.push([ids[0], ids[1]]);
        }
        // Measure edge dihedral on the base surface: a strip traversing more curved
        // area gets more samples at the same target; crease constraints remain separate.
        let mut hinge=BTreeMap::<[u32;2],(Vec3,f64)>::new();
        for &(q,_,_) in &self.quads{let[a,b,c,d]=q.map(|j|self.points[j as usize]);
            let normal=(c-a).cross(d-b).normalize();
            for i in 0..4{hinge.entry(canon_edge(q[i],q[(i+1)%4])).and_modify(|h|h.1=1.-normal.dot(h.0).clamp(-1.,1.)).or_insert((normal,0.));}
        }
        let mut adaptive=vec![0.;parent.len()];
        let mut lengths = vec![(0., 0usize); parent.len()];
        for ([a, b], i) in index {
            let j = root(&mut parent, i);
            lengths[j].0 += self.points[a as usize].distance(self.points[b as usize]);
            lengths[j].1 += 1;
            adaptive[j]+=hinge[&[a,b]].1;
        }
        let means: Vec<_> = lengths.iter().map(|&(s, n)| s / n.max(1) as f64).collect();
        for pair in &mut strips {
            *pair = pair.map(|i| root(&mut parent, i))
        }
        let total: f64 = strips.iter().map(|&[a, b]| means[a] * means[b]).sum();
        let mut best = vec![[uniform; 2]; strips.len()];
        let mut score = f64::INFINITY;
        let mut counts = vec![uniform; means.len()];
        // Include a second family of candidates to overcome rounding plateaus
        // when thin strips are only one segment wide.
        let reference = (total / strips.len() as f64).sqrt();
        for step in 0..=48 {
            if step > 0 {
                let scale =
                    (target as f64 / total).sqrt() * (0.6 + (1 + (step - 1) % 24) as f64 / 30.);
                for (i,(n, &length)) in counts.iter_mut().zip(&means).enumerate() {
                    let stretch = if step <= 24 {
                        1.
                    } else {
                        (length / reference).sqrt()
                    };
                    *n = (scale * length * stretch * (1.+0.5*adaptive[i]/lengths[i].1.max(1)as f64)).round().clamp(1., 1024.) as usize;
                }
            }
            let mut size = 0;
            let mut error = 0.;
            for &[a, b] in &strips {
                size += counts[a] * counts[b];
                if size > MAX_FACES {
                    break;
                }
                error += (means[a] * counts[b] as f64 / (means[b] * counts[a] as f64))
                    .ln()
                    .powi(2);
            }
            let cost =
                error / strips.len() as f64 + 5. * (size as f64 / target as f64).ln().powi(2);
            if size <= MAX_FACES && cost < score {
                score = cost;
                for (v, &[a, b]) in best.iter_mut().zip(&strips) {
                    *v = [counts[a], counts[b]]
                }
            }
        }
        // Exact integer face increments per strip, including self-opposite pairs.
        // Prefer a nearer budget; on equal deltas choose lower aspect penalty.
        let mut cnt=vec![0usize;means.len()];let mut nbrs=vec![Vec::<(usize,usize)>::new();means.len()];
        for (i,&[a,b])in strips.iter().enumerate(){cnt[a]=best[i][0];cnt[b]=best[i][1];nbrs[a].push((i,b));if a!=b{nbrs[b].push((i,a));}}
        let mut size:usize=strips.iter().map(|&[a,b]|cnt[a]*cnt[b]).sum();
        for _ in 0..32{
            let error=size.abs_diff(target);if error==0{break}
            let mut choice=None;let mut best_err=error;let mut cost=f64::INFINITY;
            for (i,inc) in nbrs.iter().enumerate(){if inc.is_empty(){continue}
                let old=cnt[i];let val=if size<target{old+1}else{old.saturating_sub(1)};if !(1..=1024).contains(&val){continue}
                let mut next_size=size;let mut change=0.;
                for &(_,j) in inc{let other=cnt[j];let old_area=old*other;let other2=if i==j{val}else{other};next_size=next_size-old_area+val*other2;
                    let len=means[i]/means[j];change+=(len*other2 as f64/val as f64).ln().powi(2)-(len*other as f64/old as f64).ln().powi(2);}
                let err=next_size.abs_diff(target);
                if next_size<=MAX_FACES && err<error && (err<best_err || (err==best_err&&change<cost)){best_err=err;cost=change;choice=Some((i,val,next_size));}
            }
            if let Some((i,v,s))=choice{cnt[i]=v;size=s}else{break}
        }
        strips.iter().map(|&[a,b]|[cnt[a],cnt[b]]).collect()
    }
    fn refine(&mut self, frequencies: Vec<[usize; 2]>) -> Result<()> {
        let mut cache = BTreeMap::new();
        for (([a, b, c, d], mat, smooth), [n, m]) in
            std::mem::take(&mut self.quads).into_iter().zip(frequencies)
        {
            let mut row = vec![0; n + 1];
            for y in 0..=m {
                let v = y as f64 / m as f64;
                let mut left = 0;
                for x in 0..=n {
                    let u = x as f64 / n as f64;
                    let id = if y == 0 {
                        self.edge(&mut cache, a, b, x, n)?
                    } else if y == m {
                        self.edge(&mut cache, d, c, x, n)?
                    } else if x == 0 {
                        self.edge(&mut cache, a, d, y, m)?
                    } else if x == n {
                        self.edge(&mut cache, b, c, y, m)?
                    } else {
                        let [pa, pb, pc, pd] = [a, b, c, d].map(|i| self.points[i as usize]);
                        self.push(
                            (pa * (1. - u) + pb * u) * (1. - v) + (pd * (1. - u) + pc * u) * v,
                        )?
                    };
                    if y > 0 && x > 0 {
                        self.quads
                            .push(([left, row[x], id, row[x - 1]], mat, smooth));
                    }
                    left = row[x];
                    row[x] = id;
                }
            }
        }
        Ok(())
    }
}
fn oriented(p: &[Vec3], q: [u32; 4], normal: Vec3) -> bool {
    let v = q.map(|i| p[i as usize]);
    (0..4).all(|i| {
        (v[(i + 1) % 4] - v[i])
            .cross(v[(i + 3) % 4] - v[i])
            .dot(normal)
            > 0.
    })
}

/// Select the requested face budget. Blender truncates ratio and area-derived counts.
#[derive(Clone,Copy,Debug)]
pub enum QuadTarget { Faces(usize), Ratio(f64), EdgeLength(f64) }
impl QuadTarget {
    pub fn faces(self, mesh:&Mesh)->Result<usize>{
        let value=match self { Self::Faces(n)=>n as f64, Self::Ratio(r) if r.is_finite() && r>0.=>mesh.faces.len() as f64*r,
            Self::EdgeLength(l) if l.is_finite() && l>0.=>mesh.surface_area()/(l*l), _=>return Err(invalid("invalid target mode value")) };
        if !value.is_finite() || value<1. || value.floor()>MAX_FACES as f64 {return Err(invalid("target out of budget"))}
        Ok(value as usize)
    }
}
/// Use topology-checked quadric reduction when the patch base exceeds the requested budget.
/// Sharp and boundary edges are pinned; smooth vertices are projected with a source BVH.
pub fn quad_remesh(input: &Mesh, opt: QuadOptions) -> Result<Mesh> {
    quad_remesh_advanced(input,opt,QuadTarget::Faces(opt.target_faces),[false;3])
}
/// Bisect around object-local origin, solve the positive half (or octant), and weld
/// on exact plane vertex identity when reflecting. Attributes are sampled on the original.
pub fn quad_remesh_advanced(input:&Mesh,mut opt:QuadOptions,target:QuadTarget,symmetry:[bool;3])->Result<Mesh>{
    if input.vertices.len()>MAX_VERTS||input.faces.len()>MAX_FACES||input.faces.is_empty()||input.vertices.iter().flatten().any(|v|!v.is_finite()){return Err(invalid("invalid input or budget"))}
    let corners=input.faces.iter().try_fold(0usize,|s,f|s.checked_add(f.vertices.len())).ok_or_else(||invalid("input corner count overflow"))?;
    if corners>MAX_FACES*4{return Err(invalid("input corner budget exceeded"))}
    let normalized=cut::simple(input)?;
    let source=normalized.as_ref().unwrap_or(input);
    // Ratio measures the original polygon count, not the number of ears after tessellation.
    opt.target_faces=match target {QuadTarget::Ratio(_)=>target.faces(input)?,_=>target.faces(source)?};
    if !symmetry.contains(&true){return quad_solve(source,opt,symmetry)}
    let mut half=source.clone();
    for axis in 0..3{if symmetry[axis]{half=cut::clip(&half,axis)?;opt.target_faces=(opt.target_faces/2).max(1);}}
    opt.preserve_boundary=true;
    let mut m=quad_solve(&half,opt,symmetry)?;
    for axis in (0..3).rev(){if symmetry[axis]{m=cut::mirror(m,axis)?;}}
    m.material_slots=source.material_slots.clone();
    transfer::project(source,&mut m,&Bvh::from_mesh(source))?;
    Ok(m)
}
fn quad_solve(input:&Mesh,opt:QuadOptions,sym:[bool;3])->Result<Mesh>{
    // Automatic guarded trial was measured and rejected (volume tradeoff).
    // Keep previous production solve; explicit diagnostic API remains available.
    quad_solve_inner(input,opt,sym,false)
}
/// Diagnostic quality gate for a source-oriented trial. Not used by production.
pub fn quad_remesh_orientation_trial_acceptable(source:&Mesh,previous:&Mesh,trial:&Mesh,target:usize)->bool{
    orientation_w2::accept(source,previous,trial,target)
}
/// Diagnostic experiment using source-orientation guarded contraction, without
/// the quality-selection wrapper. Not an identity claim or a routed operator.
pub fn quad_remesh_orientation_candidate(input:&Mesh,opt:QuadOptions)->Result<Mesh>{
    if input.vertices.len()>MAX_VERTS||input.faces.len()>MAX_FACES||input.faces.is_empty()||input.vertices.iter().flatten().any(|v|!v.is_finite()){return Err(invalid("invalid candidate input"))}
    let normalized=cut::simple(input)?;
    let source=normalized.as_ref().unwrap_or(input);
    quad_solve_inner(source,opt,[false;3],true)
}
fn quad_solve_inner(input: &Mesh, opt: QuadOptions,sym:[bool;3],guard:bool) -> Result<Mesh> {
    if input.faces.is_empty()
        || input.vertices.len() > MAX_VERTS
        || input.faces.len() > MAX_FACES
        || opt.target_faces == 0
        || opt.target_faces > MAX_FACES
        || opt.iterations > 32
        || input.vertices.iter().flatten().any(|x| !x.is_finite())
    {
        return Err(invalid("invalid input or budget"));
    }
    for f in &input.faces {
        if !(3..=1024).contains(&f.vertices.len()) || f.vertices.iter().any(|&v|v as usize>=input.vertices.len())
            || f.vertices.iter().copied().collect::<BTreeSet<_>>().len()!=f.vertices.len(){return Err(invalid("invalid polygon or index"));}
    }
    let reduce_mesh=|mesh:&Mesh,o:QuadOptions,g:usize,s:[bool;3]|if guard{reduce::reduce_oriented(mesh,o,g,s)}else{reduce::reduce(mesh,o,g,s)};
    let base_count=if input.faces.iter().all(|f|f.vertices.len()==4){input.faces.len()}else{input.faces.iter().map(|f|f.vertices.len()).sum()};
    let reduced;
    let original=input;
    let rectangular=(!sym.contains(&true)&&base_count>opt.target_faces).then(||rect_chart_w2::chart(input)).flatten();
    let input=if let Some(chart)=rectangular.as_ref(){chart}else if base_count>opt.target_faces && input.faces.len()>1{
        let coarse=reduce_mesh(input,opt,((opt.target_faces+1)/3).max(1),sym)?;
        let base=3*coarse.faces.len();
        // For difficult budgets try conforming, local parity transitions; preserve
        // existing quadrangles when possible rather than splitting the whole mesh.
        reduced=if base.abs_diff(opt.target_faces)>opt.target_faces/12 && input.faces.len()<=16_000{
            let mut candidates=vec![];
            let finer=reduce_mesh(input,opt,opt.target_faces.saturating_mul(2),sym)?;
            let paired_fine=matching::matched_faces(&finer,opt.preserve_sharp);
            let paired_coarse=matching::matched_faces(&coarse,opt.preserve_sharp);
            let perfect=|m:&Mesh|m.faces.iter().all(|f|f.vertices.len()==4);
            let legacy=if sym.contains(&true){None}else{paired_fine.as_ref().filter(|m|perfect(m))
                .or_else(|| paired_coarse.as_ref().filter(|m|perfect(m)))
                .filter(|m|m.faces.len().abs_diff(opt.target_faces)<base.abs_diff(opt.target_faces))};
            if legacy.is_some_and(|q|q.faces.len().abs_diff(opt.target_faces)*10<=opt.target_faces){
                legacy.unwrap().clone()
            }else{
            if let Some(q)=legacy{candidates.push(q.clone())}
            if let Some(q)=transition::quads(input){candidates.push(q)}
            for m in [paired_coarse.as_ref(),paired_fine.as_ref()].into_iter().flatten(){if let Some(q)=transition::quads(m){candidates.push(q)}}
            let medium=reduce_mesh(input,opt,(opt.target_faces*4/3).max(1),sym)?;
            if let Some(m)=matching::matched_faces(&medium,opt.preserve_sharp){if let Some(q)=transition::quads(&m){candidates.push(q)}}
            candidates.retain(|q|q.faces.len().abs_diff(opt.target_faces)<base.abs_diff(opt.target_faces));
            let penalty=|q:&Mesh|{
                let mut ar=Vec::with_capacity(q.faces.len());
                for f in &q.faces{let p:Vec<_>=f.vertices.iter().map(|&i|Vec3::from_array(q.vertices[i as usize])).collect();
                    let lengths:Vec<_>=(0..4).map(|k|p[k].distance(p[(k+1)%4])).collect();
                    let ratio=lengths.iter().copied().fold(0.,f64::max)/lengths.iter().copied().fold(f64::INFINITY,f64::min);
                    ar.push(ratio.max(1.).ln());}
                ar.sort_by(f64::total_cmp);
                let area_loss=((q.surface_area()-input.surface_area())/input.surface_area().max(1e-15)).abs();
                let n=ar.len();4.*(n as f64/opt.target_faces as f64).ln().abs()+0.16*ar.iter().sum::<f64>()/n as f64+0.07*ar[(n-1)*95/100]+2.*area_loss
            };
            // Evaluate each candidate once; retain old topology if no candidate improves the count.
            candidates.into_iter().map(|q|(penalty(&q),q)).min_by(|a,b|a.0.total_cmp(&b.0)).map(|(_,q)|q).unwrap_or(coarse)
            }
        }else{coarse}; &reduced
    }else{input};
    let all_quads = input.faces.iter().all(|f| f.vertices.len() == 4);
    let mut patch = Patch {
        points: vec![],
        quads: vec![],
    };
    let mut remap = BTreeMap::new();
    let mut mid = BTreeMap::new();
    let mut corners = 0;
    for f in &input.faces {
        let n = f.vertices.len();
        if !(3..=1024).contains(&n)
            || f.vertices.iter().copied().collect::<BTreeSet<_>>().len() != n
        {
            return Err(invalid("degenerate polygon"));
        }
        corners += if all_quads { 1 } else { n };
        if corners > MAX_FACES {
            return Err(invalid("patch budget exceeded"));
        }
        let mut ids = Vec::with_capacity(n);
        let mut sum = Vec3::ZERO;
        for &v in &f.vertices {
            let p = Vec3::from_array(
                *input
                    .vertices
                    .get(v as usize)
                    .ok_or_else(|| invalid("invalid index"))?,
            );
            sum = sum + p;
            let i = if let Some(&i) = remap.get(&v) {
                i
            } else {
                let i = patch.push(p)?;
                remap.insert(v, i);
                i
            };
            ids.push(i)
        }
        if all_quads {
            patch
                .quads
                .push(([ids[0], ids[1], ids[2], ids[3]], f.material_index, f.smooth));
        } else {
            let center = patch.push(sum * (1. / n as f64))?;
            for i in 0..n {
                let a = ids[i];
                let b = patch.edge(&mut mid, a, ids[(i + 1) % n], 1, 2)?;
                let d = patch.edge(&mut mid, a, ids[(i + n - 1) % n], 1, 2)?;
                patch
                    .quads
                    .push(([a, b, center, d], f.material_index, f.smooth));
            }
        }
    }
    let n = ((opt.target_faces as f64 / corners as f64).sqrt().round() as usize)
        .max(1)
        .min(((MAX_FACES / corners) as f64).sqrt() as usize);
    let frequencies = if all_quads || opt.target_faces>corners {
        patch.frequencies(opt.target_faces, n)
    } else {
        vec![[n, n]; corners]
    };
    patch.refine(frequencies)?;
    let mut normals = vec![];
    let mut incidence = BTreeMap::<[u32; 2], (Vec3, u32, bool)>::new();
    let mut fixed = vec![false; patch.points.len()];
    for &(q, _, _) in &patch.quads {
        let [a, b, c, d] = q.map(|j| patch.points[j as usize]);
        let normal = (c - a)
            .cross(d - b)
            .try_normalize()
            .ok_or_else(|| invalid("zero area"))?;
        if !oriented(&patch.points, q, normal) {
            return Err(invalid("concave or inverted patch"));
        }
        normals.push(normal);
        for i in 0..4 {
            let x = q[i];
            let y = q[(i + 1) % 4];
            let edge = canon_edge(x, y);
            if let Some((other, start, paired)) = incidence.get_mut(&edge) {
                if *paired || *start == x {
                    return Err(invalid("non-manifold edge or inconsistent winding"));
                }
                if opt.preserve_sharp && normal.dot(*other) < 0.7071067811865476 {
                    fixed[x as usize] = true;
                    fixed[y as usize] = true;
                }
                *paired = true;
            } else {
                incidence.insert(edge, (normal, x, false));
            }
        }
    }
    let closed=incidence.values().all(|(_,_,paired)|*paired);
    let mut adj = vec![vec![]; patch.points.len()];
    for ([a, b], (_, _, paired)) in incidence {
        let (a, b) = (a as usize, b as usize);
        adj[a].push(b);
        adj[b].push(a);
        if opt.preserve_boundary && !paired {
            fixed[a] = true;
            fixed[b] = true
        }
    }
    let bvh = Bvh::from_mesh(original);
    let project = |p: Vec3| {
        bvh.nearest_point(p)
            .map(|h| Vec3::from_array(h.point))
            .ok_or_else(|| invalid("surface projection failed"))
    };
    let valid = |p: &[Vec3]| {
        patch
            .quads
            .iter()
            .zip(&normals)
            .all(|(&(q, _, _), &normal)| oriented(p, q, normal))
    };
    let patch_mesh=Mesh::new("field",patch.points.iter().map(|p|p.to_array()).collect(),patch.quads.iter().map(|(q,m,s)|Face{vertices:q.to_vec(),material_index:*m,smooth:*s}).collect());
    let field=cross_field(&patch_mesh,8)?;
    let singular:BTreeSet<_>=field.singular_vertices.iter().map(|(i,_)|*i as usize).collect();
    let mut axes=vec![Vec::<(usize,Vec3,Vec3)>::new();patch.points.len()];
    for (fi,(q,_,_)) in patch.quads.iter().enumerate(){let t=Vec3::from_array(field.directions[fi]);let u=normals[fi].cross(t);
        for k in 0..4{for h in [1,3]{axes[q[k]as usize].push((q[(k+h)%4]as usize,t,u));}}}
    let tangent_normals:Vec<_>=patch_mesh.vertex_normals.iter().copied().map(Vec3::from_array).collect();
    let initial=patch.points.clone();
    let mut points = patch.points;
    for (i, p) in points.iter_mut().enumerate() {
        if !fixed[i] {
            *p = project(*p)?;
        }
    }
    if !valid(&points) {
        // Safe starting topology even near lips, thin shells and high curvature. Accept only
        // locally valid moves instead of returning a folded projected mesh.
        let mut incident=vec![Vec::new();points.len()];
        for (i,(q,_,_)) in patch.quads.iter().enumerate(){for &v in q{incident[v as usize].push(i)}}
        let desired=points; points=initial;
        for (i,p) in desired.into_iter().enumerate(){let old=points[i];points[i]=p;
            if !incident[i].iter().all(|&j|oriented(&points,patch.quads[j].0,normals[j])){points[i]=old;}
        }
    }
    let source_area=original.surface_area();
    let source_volume=original.signed_volume().abs();
    let measures=|pts:&[Vec3]|{
        let mut area=0.;let mut volume=0.;
        let origin=pts[0];
        for &(q,_,_) in &patch.quads{let[a,b,c,d]=q.map(|v|pts[v as usize]-origin);
            for (u,v) in [(b,c),(c,d)]{area+=(u-a).cross(v-a).length()*0.5;volume+=a.dot(u.cross(v))/6.;}}
        (area,volume.abs())
    };
    let (a0,v0)=measures(&points);
    // Keep relaxation from increasing the initial source-relative area/volume error
    // by more than 0.25% of the reference. Never "correct" by leaving the surface.
    let max_area=(a0-source_area).abs()+source_area*0.0025;
    let max_volume=(v0-source_volume).abs()+source_volume*0.0025;
    let mut next = points.clone();
    for _ in 0..opt.iterations {
        for (i, ring) in adj.iter().enumerate() {
            if fixed[i] {
                continue;
            }
            let mean =
                ring.iter().fold(Vec3::ZERO, |s, &j| s + points[j]) * (1. / ring.len() as f64);
            let normal=tangent_normals[i];
            let lap=mean-points[i];let lap=lap-normal*lap.dot(normal);
            let mut field_step=Vec3::ZERO;
            for &(j,t,u) in &axes[i]{let d=points[j]-points[i];let dt=d.dot(t);let du=d.dot(u);
                field_step=field_step+if dt.abs()>du.abs(){u*du}else{t*dt};}
            // Do not force a regular four-valence flow through field defects.
            let field_weight=if singular.contains(&i){0.}else{0.12};
            let delta=lap*0.4+field_step*(field_weight/axes[i].len().max(1)as f64);
            next[i]=project(points[i]+delta-normal*delta.dot(normal))?;
        }
        let proposed=next.clone();let mut accepted=false;
        for trial in 0..5{
            if trial!=0{let t=0.5f64.powi(trial);
                for i in 0..next.len(){if !fixed[i]{next[i]=project(points[i]*(1.-t)+proposed[i]*t)?}}}
            if valid(&next){let(a,v)=measures(&next);
                if (a-source_area).abs()<=max_area&&(!closed||(v-source_volume).abs()<=max_volume){accepted=true;break}}
        }
        if !accepted{break}
        std::mem::swap(&mut points, &mut next);
    }
    let faces = patch
        .quads
        .into_iter()
        .map(|(q, material_index, smooth)| Face {
            vertices: q.to_vec(),
            material_index,
            smooth,
        })
        .collect();
    let mut result = Mesh::new(
        &input.name,
        points.into_iter().map(|v| v.to_array()).collect(),
        faces,
    );
    result.material_slots = original.material_slots.clone();
    transfer::project(original,&mut result,&bvh)?;
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn box_shares_edge_samples() {
        let m = Mesh::create_box("b", [2.; 3]);
        let r = quad_remesh(
            &m,
            QuadOptions {
                target_faces: 96,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            (r.vertices.len(), r.edges.len(), r.faces.len()),
            (98, 192, 96)
        );
        assert!((r.signed_volume() - 8.).abs() < 1e-10);
    }
    #[test]
    fn triangle_locks_boundary() {
        let m = Mesh::new(
            "t",
            vec![[0.; 3], [1., 0., 0.], [0., 1., 0.]],
            vec![Face {
                vertices: vec![0, 1, 2],
                smooth: false,
                material_index: 0,
            }],
        );
        let r = quad_remesh(
            &m,
            QuadOptions {
                target_faces: 27,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(r.faces.len(), 27);
        assert!((r.surface_area() - 0.5).abs() < 1e-10)
    }
    #[test]
    fn rejects_invalid_input() {
        let mut m = Mesh::create_box("b", [2.; 3]);
        assert!(quad_remesh(
            &m,
            QuadOptions {
                iterations: 33,
                ..Default::default()
            }
        )
        .is_err());
        m.faces.push(m.faces[0].clone());
        assert!(quad_remesh(&m, Default::default()).is_err());
    }
}
