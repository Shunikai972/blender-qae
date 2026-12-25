#![forbid(unsafe_code)]
//! Incremental dirty-flag dependency graph modeled on Blender `source/blender/depsgraph/`.
//! Tracks `Transform`, `Geometry`, `Modifiers`, `Rig`, `Animation`, `Material` components
//! and propagates invalidation strictly along dependent edges in topological order.

pub mod evaluation;

use aether_core::AetherError;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum DegComponent {
    Transform,
    Animation,
    Rig,
    Geometry,
    Modifiers,
    Material,
    Bvh,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct DegNodeKey {
    pub object_name: String,
    pub component: DegComponent,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Depsgraph {
    pub nodes: BTreeSet<DegNodeKey>,
    pub edges: BTreeMap<DegNodeKey, BTreeSet<DegNodeKey>>,
    pub dirty: BTreeSet<DegNodeKey>,
    pub eval_versions: BTreeMap<DegNodeKey, u64>,
}

impl Depsgraph {
    pub fn add_node(&mut self, key: DegNodeKey) {
        self.nodes.insert(key.clone());
        self.eval_versions.entry(key.clone()).or_insert(0);
        self.tag_dirty(&key);
    }

    /// Record that `dependent` depends on `dependency` (`dependency -> dependent`).
    pub fn add_relation(&mut self, dependency: DegNodeKey, dependent: DegNodeKey) {
        self.add_node(dependency.clone());
        self.add_node(dependent.clone());
        self.edges.entry(dependency).or_default().insert(dependent);
    }

    /// Mark `root` dirty and propagate dirty flags forward to all transitive dependents.
    pub fn tag_dirty(&mut self, root: &DegNodeKey) -> usize {
        if !self.nodes.contains(root) {
            return 0;
        }
        let mut q=VecDeque::from([root.clone()]);
        let mut seen=BTreeSet::new();
        let mut count=0;
        while let Some(cur)=q.pop_front(){
            if !seen.insert(cur.clone()){continue}
            if self.dirty.insert(cur.clone()){count+=1;}
            if let Some(deps)=self.edges.get(&cur){
                q.extend(deps.iter().cloned());
            }
        }
        count
    }

    /// Return topological evaluation order covering only currently dirty nodes.
    pub fn dirty_eval_order(&self) -> Result<Vec<DegNodeKey>, AetherError> {
        let mut indeg: BTreeMap<DegNodeKey, usize> = self.dirty.iter().map(|k| (k.clone(), 0)).collect();
        for u in &self.dirty {
            if let Some(nbrs) = self.edges.get(u) {
                for v in nbrs {
                    if let Some(d) = indeg.get_mut(v) {
                        *d += 1;
                    }
                }
            }
        }
        let mut q: VecDeque<DegNodeKey> = indeg.iter().filter_map(|(k, &d)| (d == 0).then_some(k.clone())).collect();
        let mut order = Vec::with_capacity(self.dirty.len());
        while let Some(u) = q.pop_front() {
            order.push(u.clone());
            if let Some(nbrs) = self.edges.get(&u) {
                for v in nbrs {
                    if let Some(d) = indeg.get_mut(v) {
                        *d -= 1;
                        if *d == 0 {
                            q.push_back(v.clone());
                        }
                    }
                }
            }
        }
        if order.len() != self.dirty.len() {
            return Err(AetherError::InvalidInput("Depsgraph cycle detected".into()));
        }
        Ok(order)
    }

    pub fn mark_evaluated(&mut self) -> Result<Vec<DegNodeKey>, AetherError> {
        let order = self.dirty_eval_order()?;
        if order.iter().any(|k|self.eval_versions.get(k)==Some(&u64::MAX)){
            return Err(AetherError::InvalidInput("Depsgraph evaluation version exhausted".into()))
        }
        for k in &order {
            *self.eval_versions.entry(k.clone()).or_insert(0) += 1;
            self.dirty.remove(k);
        }
        Ok(order)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dirty_traversal_through_preexisting_dirty_node() {
        let k=|name:&str|DegNodeKey{object_name:name.into(),component:DegComponent::Geometry};
        let (a,b,c)=(k("a"),k("b"),k("c"));
        let mut g=Depsgraph::default();g.add_relation(a.clone(),b.clone());g.add_relation(b.clone(),c.clone());
        g.mark_evaluated().unwrap();
        // Direct tagging in a serialized or imported graph may already mark b.
        g.dirty.insert(b.clone());
        assert_eq!(g.tag_dirty(&a),2);
        assert!(g.dirty.contains(&c));
        g.mark_evaluated().unwrap();
        g.add_node(b.clone());assert_eq!(g.dirty_eval_order().unwrap(),vec![b,c]);
    }

    #[test]
    fn dirty_propagation_respects_order_and_skips_clean_branches() {
        let mut dg = Depsgraph::default();
        let anim = DegNodeKey { object_name: "Hero".into(), component: DegComponent::Animation };
        let rig = DegNodeKey { object_name: "Hero".into(), component: DegComponent::Rig };
        let geom = DegNodeKey { object_name: "Hero".into(), component: DegComponent::Geometry };
        let bvh = DegNodeKey { object_name: "Hero".into(), component: DegComponent::Bvh };
        let other = DegNodeKey { object_name: "Prop".into(), component: DegComponent::Geometry };

        dg.add_relation(anim.clone(), rig.clone());
        dg.add_relation(rig.clone(), geom.clone());
        dg.add_relation(geom.clone(), bvh.clone());
        dg.add_node(other.clone());
        dg.mark_evaluated().unwrap();
        assert!(dg.dirty.is_empty());

        dg.tag_dirty(&rig);
        let order = dg.mark_evaluated().unwrap();
        assert_eq!(order, vec![rig, geom, bvh]);
        assert_eq!(dg.eval_versions[&other], 1);
    }
}
