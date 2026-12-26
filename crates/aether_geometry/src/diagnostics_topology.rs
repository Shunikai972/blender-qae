use crate::Mesh;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize)]
pub struct Report { pub offset: usize, pub limit: usize, pub total: usize, pub returned: usize, pub counts: BTreeMap<String, usize>, pub issues: Vec<Issue>, pub warning_count: usize, pub warnings: Vec<String> }
#[derive(Serialize)]
pub struct Issue { pub kind: String, pub edge: Option<[u32; 2]>, pub faces: Vec<usize>, pub vertices: Vec<u32>, pub message: String }

fn bump(c: &mut BTreeMap<String, usize>, k: &str) { *c.entry(k.into()).or_default() += 1; }
fn take16<T: Copy>(v: &[T]) -> Vec<T> { v.iter().take(16).copied().collect() }
fn face_ids(v: &[(usize, u32, u32)]) -> Vec<usize> { v.iter().take(16).map(|x| x.0).collect() }
fn issue(kind: &str, edge: Option<[u32; 2]>, faces: Vec<usize>, vertices: Vec<u32>, message: &str) -> Issue {
    Issue { kind: kind.into(), edge, faces, vertices, message: message.into() }
}

pub fn topology_issues(mesh: &Mesh, offset: usize, limit: usize, expect_closed: bool) -> Result<Report, String> {
    if mesh.vertices.len()>1_000_000 || mesh.faces.len()>500_000 { return Err("topology budget exceeded".into()); }
    let corners=mesh.faces.iter().try_fold(0usize,|n,f|n.checked_add(f.vertices.len())).ok_or("corner count overflow")?;
    if corners>4_000_000 {return Err("corner budget exceeded".into());}
    let limit=limit.min(256);
    let mut total=0usize;
    let (mut issues, mut counts, mut warnings) = (Vec::new(), BTreeMap::new(), Vec::new());
    let mut emit=|issue:Issue| {
        let i=total;total+=1;
        if i>=offset && i-offset<limit {issues.push(issue);}
    };
    let mut warning_count = 0;
    let mut used = vec![false; mesh.vertices.len()];
    let mut edges: BTreeMap<(u32, u32), Vec<(usize, u32, u32)>> = BTreeMap::new();
    let mut sets: BTreeMap<Vec<u32>, Vec<usize>> = BTreeMap::new();
    for (fi, face) in mesh.faces.iter().enumerate() {
        if face.vertices.len() < 3 {
            bump(&mut counts, "invalid_face");
            emit(issue("invalid_face", None, vec![fi], vec![], "face has fewer than three vertices"));
            continue;
        }
        let mut valid = true;
        for &v in &face.vertices {
            let i = v as usize;
            if i >= used.len() { valid = false; } else { used[i] = true; }
        }
        if !valid {
            bump(&mut counts, "invalid_face");
            emit(issue("invalid_face", None, vec![fi], vec![], "face vertex index is out of bounds"));
            continue;
        }
        let mut key = face.vertices.clone();
        key.sort_unstable();
        sets.entry(key).or_default().push(fi);
        for i in 0..face.vertices.len() {
            let (a, b) = (face.vertices[i], face.vertices[(i + 1) % face.vertices.len()]);
            edges.entry(if a <= b { (a, b) } else { (b, a) }).or_default().push((fi, a, b));
        }
    }
    for e in &mesh.edges {
        for &v in e {
            let i = v as usize;
            if i < used.len() { used[i] = true; }
        }
    }
    for (set, faces) in sets {
        if faces.len() > 1 {
            bump(&mut counts, "duplicate_face");
            emit(issue("duplicate_face", None, take16(&faces), take16(&set), "duplicate sorted vertex set; not proof of overlapping polygons"));
        }
    }
    for ((a, b), inc) in edges {
        if inc.len() > 2 {
            bump(&mut counts, "non_manifold_edge");
            emit(issue("non_manifold_edge", Some([a, b]), face_ids(&inc), vec![], "edge has more than two incident faces"));
        }
        let forward = inc.iter().filter(|x| x.1==a && x.2==b).count();
        let same = forward>1 || inc.len()-forward>1;
        if same {
            bump(&mut counts, "same_direction_edge");
            emit(issue("same_direction_edge", Some([a, b]), face_ids(&inc), vec![], "shared edge has the same direction in multiple faces"));
        }
        if expect_closed && inc.len() == 1 {
            bump(&mut counts, "boundary_edge");
            emit(issue("boundary_edge", Some([a, b]), face_ids(&inc), vec![], "edge has one incident face"));
        }
    }
    for (v, is_used) in used.iter().enumerate() {
        if !is_used {
            warning_count += 1;
            if warnings.len() < 16 { warnings.push(format!("loose vertex {}; warning only", v)); }
        }
    }
    drop(emit);
    let returned=issues.len();
    Ok(Report { offset, limit, total, returned, counts, issues, warning_count, warnings })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Face;
    fn f(v: &[u32]) -> Face { Face { vertices: v.to_vec(), material_index: 0, smooth: false } }
    #[test]
    fn closed_cube_and_open_triangle() {
        let vertices = vec![[0.,0.,0.],[1.,0.,0.],[1.,1.,0.],[0.,1.,0.],[0.,0.,1.],[1.,0.,1.],[1.,1.,1.],[0.,1.,1.]];
        let cube = Mesh::new("Input", vertices, vec![f(&[0,3,2,1]),f(&[4,5,6,7]),f(&[0,1,5,4]),f(&[1,2,6,5]),f(&[2,3,7,6]),f(&[3,0,4,7])]);
        assert!(topology_issues(&cube,0,256,true).unwrap().issues.is_empty());
        let triangle = Mesh::new("Input", vec![[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]], vec![f(&[0,1,2])]);
        assert_eq!(topology_issues(&triangle,0,256,true).unwrap().counts.get("boundary_edge"), Some(&3));
        let page=topology_issues(&triangle,1,1,true).unwrap();
        assert_eq!((page.total,page.returned), (3,1));
        assert!(!topology_issues(&triangle,0,256,false).unwrap().counts.contains_key("boundary_edge"));
    }
    #[test]
    fn flipped_adjacent_faces() {
        let mesh = Mesh::new("Input", vec![[0.,0.,0.],[1.,0.,0.],[0.,1.,0.],[0.,-1.,0.]], vec![f(&[0,1,2]),f(&[0,1,3])]);
        assert_eq!(topology_issues(&mesh,0,256,false).unwrap().counts.get("same_direction_edge"), Some(&1));
    }
}
