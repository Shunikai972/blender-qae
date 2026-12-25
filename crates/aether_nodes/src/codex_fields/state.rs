//! Multi-socket zones. A body reads a single immutable input snapshot then commits all outputs together.
use crate::{AetherError, Mesh, SocketValue};
use aether_geometry::AttributeValues;
use std::collections::BTreeMap;
pub type State = Vec<SocketValue>;
pub type Result<T> = std::result::Result<T, AetherError>;
fn bad(msg: &str) -> AetherError {
    AetherError::InvalidInput(format!("Zone state: {msg}"))
}
const WORK: usize = 16_000_000;
const CACHE: usize = 2_000_000;
pub fn cost(state: &[SocketValue]) -> Result<usize> {
    if state.is_empty() || state.len() > 64 {
        return Err(bad("expected 1..64 state items"));
    }
    let mut total = 1usize;
    for s in state {
        let units = match s {
            SocketValue::Geometry(m) => mesh_cost(m)?,
            SocketValue::Float(f) if !f.is_finite() => return Err(bad("non-finite float")),
            SocketValue::Vector(v) if v.iter().any(|f| !f.is_finite()) => {
                return Err(bad("non-finite vector"))
            }
            _ => 1,
        };
        total = total.saturating_add(units);
        if total > CACHE {
            return Err(bad("snapshot exceeds budget"));
        }
    }
    Ok(total)
}
pub(crate) fn mesh_cost(m: &Mesh) -> Result<usize> {
    let mut n = m
        .vertices
        .len()
        .saturating_mul(6)
        .saturating_add(m.edges.len().saturating_mul(2))
        .saturating_add(m.faces.len().saturating_mul(6));
    let mut add = |c: usize| {
        n = n.saturating_add(c);
        if n > CACHE {
            Err(bad("mesh exceeds budget"))
        } else {
            Ok(())
        }
    };
    for f in &m.faces {
        add(f.vertices.len())?;
        if f.vertices.len() < 3 || f.vertices.iter().any(|&v| v as usize >= m.vertices.len()) {
            return Err(bad("invalid polygon"));
        }
    }
    if m.edges
        .iter()
        .any(|e| e[0] as usize >= m.vertices.len() || e[1] as usize >= m.vertices.len())
        || m.vertices.iter().flatten().any(|x| !x.is_finite())
    {
        return Err(bad("invalid geometry"));
    }
    for a in &m.custom_attributes {
        add(a.name.len().saturating_add(match &a.values {
            AttributeValues::Float(v) => v.len(),
            AttributeValues::Int(v) => v.len(),
            AttributeValues::Bool(v) => v.len(),
            AttributeValues::Vec3(v) => v.len().saturating_mul(3),
        }))?
    }
    for u in &m.uv_layers {
        for row in &u.face_corner_uvs {
            add(row.len().saturating_mul(2))?
        }
    }
    for v in m.vertex_colors.values() {
        add(v.len().saturating_mul(4))?
    }
    for s in &m.shape_keys {
        add(s.offsets.len().saturating_mul(3))?
    }
    for r in &m.regions {
        add(r.face_indices.len())?
    }
    for g in &m.vertex_groups {
        add(g.weights.len().saturating_mul(2))?
    }
    add(1)?;
    Ok(n)
}
fn validate_output(old: &[SocketValue], new: &[SocketValue]) -> Result<usize> {
    if old.len() != new.len()
        || !old
            .iter()
            .zip(new)
            .all(|(a, b)| std::mem::discriminant(a) == std::mem::discriminant(b))
    {
        return Err(bad("output sockets do not match input schema"));
    }
    cost(new)
}
#[derive(Clone, Copy, Debug)]
pub struct Step {
    pub iteration: usize,
    pub delta_time: f64,
}
/// Count is clamped at zero as in a Repeat Input. Nested bodies can call repeat within the same budget.
pub struct Budget {
    remaining: usize,
    level: usize,
}
impl Default for Budget {
    fn default() -> Self {
        Self {
            remaining: WORK,
            level: 0,
        }
    }
}
impl Budget {
    pub(crate) fn spend(&mut self, n: usize) -> Result<()> {
        self.charge(n)
    }
    fn charge(&mut self, n: usize) -> Result<()> {
        self.remaining = self
            .remaining
            .checked_sub(n)
            .ok_or_else(|| bad("evaluation budget exceeded"))?;
        Ok(())
    }
    pub fn repeat<F>(&mut self, initial: State, count: i32, mut body: F) -> Result<State>
    where
        F: FnMut(&[SocketValue], Step, &mut Budget) -> Result<State>,
    {
        if self.level >= 32 || count > 100_000 {
            return Err(bad("zone too deep or repeat count too large"));
        }
        self.charge(cost(&initial)?)?;
        self.level += 1;
        let result = (|| {
            let mut current = initial;
            for i in 0..count.max(0) as usize {
                let next = body(
                    &current,
                    Step {
                        iteration: i,
                        delta_time: 0.,
                    },
                    self,
                )?;
                self.charge(validate_output(&current, &next)?)?;
                current = next;
            }
            Ok(current)
        })();
        self.level -= 1;
        result
    }
}
/// Frame zero is the *evaluated* simulation-start frame, not an unevaluated zone input.
/// Cache entries and body belong to the same revision. Editing any inputs requires replace().
pub struct StateTimeline<F> {
    body: F,
    initial: State,
    cache: BTreeMap<usize, State>,
    units: usize,
    dt: f64,
}
impl<F> StateTimeline<F>
where
    F: FnMut(&[SocketValue], Step, &mut Budget) -> Result<State>,
{
    pub fn new(initial: State, dt: f64, body: F) -> Result<Self> {
        let c = cost(&initial)?;
        if !dt.is_finite() || dt < 0. {
            return Err(bad("invalid delta time"));
        }
        Ok(Self {
            body,
            cache: BTreeMap::new(),
            units: c,
            initial,
            dt,
        })
    }
    pub fn replace(&mut self, initial: State, dt: f64, body: F) -> Result<()> {
        let next = Self::new(initial, dt, body)?;
        *self = next;
        Ok(())
    }
    pub fn invalidate(&mut self) {
        self.cache.clear();
        self.units = cost(&self.initial).expect("checked initial snapshot")
    }
    pub fn cached_count(&self) -> usize {
        self.cache.len()
    }
    pub fn seek(&mut self, frame: usize) -> Result<State> {
        if frame > 100_000 {
            return Err(bad("simulation frame limit"));
        }
        let mut budget = Budget::default();
        let (start, mut s) = self
            .cache
            .range(..=frame)
            .next_back()
            .map(|(f, s)| (*f, s.clone()))
            .unwrap_or_else(|| (0, self.initial.clone()));
        for i in start..frame {
            let next = (self.body)(
                &s,
                Step {
                    iteration: i,
                    delta_time: self.dt,
                },
                &mut budget,
            )?;
            let c = validate_output(&s, &next)?;
            budget.charge(c)?;
            s = next;
            if self.cache.len() < 256 && self.units.saturating_add(c) <= CACHE {
                self.cache.insert(i + 1, s.clone());
                self.units += c;
            }
        }
        Ok(s)
    }
}
