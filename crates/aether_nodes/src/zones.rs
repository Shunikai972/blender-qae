//! Replayable geometry DAGs. A seek backwards restarts from the immutable initial state.
use crate::{AetherError, Face, Mesh, NodeKind, NodeTree};

fn invalid() -> AetherError {
    AetherError::InvalidInput("Invalid, unsupported or oversized zone body".into())
}

fn validate(tree: &NodeTree, m: &Mesh) -> Result<usize, AetherError> {
    use NodeKind::*;
    if tree.nodes.len() > 128
        || tree.links.len() > 256
        || tree
            .nodes
            .iter()
            .filter(|n| matches!(n.kind, GroupOutput))
            .count()
            != 1
        || !tree.nodes.iter().any(|n| matches!(n.kind, GroupInput))
    {
        return Err(invalid());
    }
    // Deletion only shrinks. Fan triangulation increases loop count at most threefold, once.
    for node in &tree.nodes {
        match node.kind {
            GroupInput
            | GroupOutput
            | Reroute
            | ValueFloat { .. }
            | CombineXyz { .. }
            | SeparateXyz
            | MathAdd
            | MathSubtract
            | MathMultiply
            | MathDivide
            | MathSine
            | MathCosine
            | MathClamp { .. }
            | VectorMathAdd
            | VectorMathScale { .. }
            | VectorMathNormalize
            | SetPosition { .. }
            | TransformGeometry { .. }
            | ScaleElements { .. }
            | SetMaterialIndex { .. }
            | SetShadeSmooth { .. }
            | Triangulate
            | DeleteGeometry { .. }
            | FlipFaces
            | CenterGeometry
            | ScaleUniform { .. }
            | TransformRotateZ { .. }
            | TransformTranslate { .. } => (),
            _ => return Err(invalid()),
        }
    }
    tree.topological_order()?;
    if m.faces
        .iter()
        .flat_map(|f| &f.vertices)
        .any(|&i| i as usize >= m.vertices.len())
    {
        return Err(invalid());
    }
    let factor = if tree.nodes.iter().any(|n| matches!(n.kind, Triangulate)) {
        3
    } else {
        1
    };
    let fields = 1
        + m.custom_attributes.len()
        + m.uv_layers.len()
        + m.vertex_colors.len()
        + m.vertex_groups.len()
        + m.shape_keys.len()
        + m.regions.len();
    let units = (m.vertices.len()
        + m.edges.len()
        + m.faces.len()
        + m.faces.iter().map(|f| f.vertices.len()).sum::<usize>())
    .saturating_mul(fields)
    .saturating_mul(factor);
    Ok(units.max(1).saturating_mul(tree.nodes.len() + tree.links.len()))
}

fn step(tree: &NodeTree, mesh: &Mesh, index: usize, dt: f64) -> Result<Mesh, AetherError> {
    let mut next = tree
        .evaluate_with_input(Some(mesh), index, dt)?
        .ok_or_else(invalid)?;
    if next.vertices.len() > mesh.vertices.len() || next.vertices.iter().flatten().any(|x| !x.is_finite()) {
        return Err(invalid());
    }
    next.analytical_source = None;
    Ok(next)
}

pub struct Timeline {
    tree: NodeTree,
    initial: Mesh,
    current: Mesh,
    frame: usize,
    dt: f64,
    cost: usize,
    cache: std::collections::BTreeMap<usize, Mesh>,
}

impl Timeline {
    pub fn new(tree: NodeTree, initial: Mesh, dt: f64) -> Result<Self, AetherError> {
        let cost = validate(&tree, &initial)?;
        if !dt.is_finite() || dt < 0. || cost > 10_000_000 {
            return Err(invalid());
        }
        let mut cache = std::collections::BTreeMap::new();
        cache.insert(0, initial.clone());
        Ok(Self {
            tree,
            current: initial.clone(),
            initial,
            frame: 0,
            dt,
            cost,
            cache,
        })
    }

    pub fn invalidate_cache(&mut self) {
        self.cache.clear();
        self.cache.insert(0, self.initial.clone());
    }

    pub fn cached_frames(&self) -> usize {
        self.cache.len()
    }

    pub fn seek(&mut self, frame: usize) -> Result<&Mesh, AetherError> {
        if frame > 10_000 || self.cost.saturating_mul(frame) > 10_000_000 {
            return Err(invalid());
        }
        if frame == self.frame {
            return Ok(&self.current);
        }
        if let Some(hit) = self.cache.get(&frame) {
            self.frame = frame;
            self.current = hit.clone();
            return Ok(&self.current);
        }
        // Start from nearest cached snapshot <= frame (O(1) resume after seek/rollback).
        let (start, mut next) = self
            .cache
            .range(..=frame)
            .next_back()
            .map(|(&f, m)| (f, m.clone()))
            .unwrap_or_else(|| (0, self.initial.clone()));
        for i in start..frame {
            next = step(&self.tree, &next, i, self.dt)?;
            if self.cache.len() < 256 {
                self.cache.insert(i + 1, next.clone());
            }
        }
        self.frame = frame;
        self.current = next;
        Ok(&self.current)
    }
}

pub(crate) fn face(m: &Mesh, i: usize) -> Option<Mesh> {
    let mut part = bare_face(m, i)?;
    let ids: Vec<_> = m.faces[i].vertices.iter().map(|&j| j as usize).collect();
    crate::attributes::transfer(m, &mut part, &ids, &[i], &(0..ids.len()).collect::<Vec<_>>()).ok()?;
    Some(part)
}

fn bare_face(m: &Mesh, i: usize) -> Option<Mesh> {
    let f = m.faces.get(i)?;
    let vertices = f
        .vertices
        .iter()
        .map(|&ix| m.vertices.get(ix as usize).copied())
        .collect::<Option<Vec<_>>>()?;
    let mut poly = f.clone();
    poly.vertices = (0..vertices.len() as u32).collect();
    Some(Mesh::new(&m.name, vertices, vec![poly]))
}

/// Face results have independent corners. Point results keep the original connectivity.
pub fn foreach(tree: &NodeTree, m: &Mesh, faces: bool) -> Result<Mesh, AetherError> {
    // A deleted point cannot be stitched back onto its previous connectivity.
    if validate(tree, m)? > 10_000_000
        || tree
            .nodes
            .iter()
            .any(|n| matches!(n.kind, NodeKind::DeleteGeometry { .. }))
    {
        return Err(invalid());
    }
    let count = if faces { m.faces.len() } else { m.vertices.len() };
    if count > 100_000 {
        return Err(invalid());
    }
    let mut source_points = Vec::new();
    let mut source_faces = Vec::new();
    let mut loops = Vec::new();
    let mut points = Vec::new();
    let mut polygons = Vec::<Face>::new();
    for i in 0..count {
        let part = if faces {
            source_points.extend(m.faces[i].vertices.iter().map(|&v| v as usize));
            bare_face(m, i).ok_or_else(invalid)?
        } else {
            Mesh::new("Point", vec![m.vertices[i]], vec![])
        };
        let result = step(tree, &part, i, 0.)?;
        let base = points.len() as u32;
        points.extend(result.vertices);
        for mut f in result.faces {
            source_faces.push(i);
            for j in &mut f.vertices {
                loops.push(*j as usize);
                *j += base;
            }
            polygons.push(f);
        }
    }
    if faces {
        let mut out = Mesh::new(&m.name, points, polygons);
        crate::attributes::transfer(m, &mut out, &source_points, &source_faces, &loops)?;
        Ok(out)
    } else {
        let mut out = m.clone();
        out.vertices = points;
        out.analytical_source = None;
        out.recompute_normals();
        Ok(out)
    }
}

// Typed multi-item zone evaluator.
#[path = "codex_fields/state.rs"]
pub mod state;
