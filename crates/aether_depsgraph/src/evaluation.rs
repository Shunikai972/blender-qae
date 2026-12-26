//! A transactional, incremental evaluated-data graph. All evaluated values are immutable
//! Arc snapshots. Dependencies must be declared; evaluation of a level can run in parallel.
use aether_core::AetherError;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

type Topology<K> = BTreeMap<K, BTreeSet<K>>;
fn invalid(message: impl Into<String>) -> AetherError { AetherError::InvalidInput(message.into()) }

pub struct EvaluationGraph<K, V> {
    dependencies: Topology<K>,
    reverse: Topology<K>,
    levels: Vec<Vec<K>>,
    dirty: BTreeSet<K>,
    values: BTreeMap<K, Arc<V>>,
    versions: BTreeMap<K, u64>,
}
impl<K, V> Default for EvaluationGraph<K, V> {
    fn default() -> Self {
        Self { dependencies:BTreeMap::new(), reverse:BTreeMap::new(), levels:Vec::new(),
            dirty:BTreeSet::new(), values:BTreeMap::new(), versions:BTreeMap::new() }
    }
}
impl<K: Ord+Clone, V> Clone for EvaluationGraph<K,V> {
    fn clone(&self)->Self {
        Self { dependencies:self.dependencies.clone(), reverse:self.reverse.clone(),
            levels:self.levels.clone(), dirty:self.dirty.clone(), values:self.values.clone(), versions:self.versions.clone() }
    }
}
impl<K: Ord+Clone+Send+Sync, V: Send+Sync> EvaluationGraph<K,V> {
    /// Replace the DAG atomically. Dirty changed roots and all descendants. A cycle or
    /// missing dependency leaves all old topology, values and versions unchanged.
    pub fn replace_topology(&mut self, dependencies: Topology<K>) -> Result<(),AetherError> {
        if self.dependencies == dependencies { return Ok(()); }
        let mut reverse:Topology<K> = dependencies.keys().cloned().map(|k|(k,BTreeSet::new())).collect();
        let mut degree:BTreeMap<K,usize> = BTreeMap::new();
        for (k, ds) in &dependencies {
            degree.insert(k.clone(), ds.len());
            for d in ds {
                reverse.get_mut(d).ok_or_else(||invalid("Missing evaluation dependency"))?.insert(k.clone());
            }
        }
        let mut ready:Vec<K> = degree.iter().filter(|(_,n)|**n==0).map(|(k,_)|k.clone()).collect();
        let mut levels=Vec::new();
        let mut visited=0;
        while !ready.is_empty() {
            let mut next=BTreeSet::new();
            for k in &ready {
                visited+=1;
                for child in &reverse[k] {
                    let n=degree.get_mut(child).expect("known edge");
                    *n-=1;
                    if *n==0 { next.insert(child.clone()); }
                }
            }
            levels.push(ready);
            ready=next.into_iter().collect();
        }
        if visited!=dependencies.len() { return Err(invalid("Evaluation graph cycle")); }
        let changed:Vec<K> = dependencies.iter().filter(|(k,ds)|self.dependencies.get(*k)!=Some(*ds)).map(|(k,_)|k.clone()).collect();
        self.dependencies=dependencies;
        self.reverse=reverse;
        self.levels=levels;
        self.values.retain(|k,_|self.dependencies.contains_key(k));
        self.versions.retain(|k,_|self.dependencies.contains_key(k));
        self.dirty.retain(|k|self.dependencies.contains_key(k));
        self.invalidate_many(changed);
        Ok(())
    }
    pub fn invalidate(&mut self, root:&K)->usize {
        self.invalidate_many(vec![root.clone()])
    }
    fn invalidate_many(&mut self, roots:Vec<K>)->usize {
        let mut queue=VecDeque::from(roots);
        let mut seen=BTreeSet::new();
        let mut n=0;
        while let Some(k)=queue.pop_front() {
            if !self.dependencies.contains_key(&k) || !seen.insert(k.clone()) {continue}
            if self.dirty.insert(k.clone()) { n+=1; }
            queue.extend(self.reverse[&k].iter().cloned());
        }
        n
    }
    pub fn levels(&self) -> &[Vec<K>] { &self.levels }
    pub fn dirty(&self)->&BTreeSet<K> { &self.dirty }
    /// Latest successfully evaluated value (even while dirty); caller may retain it after
    /// reevaluation or deletion. A failed evaluation never invalidates existing snapshots.
    pub fn get(&self,key:&K)->Option<&Arc<V>> { self.values.get(key) }
    pub fn version(&self,key:&K)->Option<u64> { self.versions.get(key).copied() }
    /// A callback receives only its declared dependency values. The scheduler evaluates at
    /// most workers callbacks concurrently, and publishes ALL staged results only on success.
    pub fn evaluate<F>(&mut self, workers:usize, f:F)->Result<Vec<K>,AetherError>
    where F: Fn(&K,&BTreeMap<K,Arc<V>>)->Result<V,AetherError> + Sync {
        self.evaluate_subset(workers,None,f)
    }
    /// Evaluate only dirty ancestors of the requested outputs, including the outputs.
    /// Other branches keep both their last snapshot and their pending invalidations.
    pub fn evaluate_targets<F>(&mut self, targets:&[K], workers:usize, f:F)->Result<Vec<K>,AetherError>
    where F: Fn(&K,&BTreeMap<K,Arc<V>>)->Result<V,AetherError> + Sync {
        let mut pending=targets.to_vec();
        let mut needed=BTreeSet::new();
        while let Some(k)=pending.pop() {
            let deps=self.dependencies.get(&k).ok_or_else(||invalid("Unknown output"))?;
            if self.dirty.contains(&k) && needed.insert(k) {
                pending.extend(deps.iter().cloned());
            }
        }
        self.evaluate_subset(workers,Some(needed),f)
    }
    fn evaluate_subset<F>(&mut self,workers:usize,subset:Option<BTreeSet<K>>,f:F)->Result<Vec<K>,AetherError>
    where F: Fn(&K,&BTreeMap<K,Arc<V>>)->Result<V,AetherError> + Sync {
        if workers==0 || workers>256 {return Err(invalid("Evaluation worker count must be 1..=256"))}
        let requested=subset.as_ref().unwrap_or(&self.dirty);
        if requested.is_empty() {return Ok(Vec::new())}
        let mut staged=BTreeMap::new();
        let mut done=Vec::new();
        for level in &self.levels {
            let active:Vec<&K> = level.iter().filter(|k|requested.contains(*k)).collect();
            for group in active.chunks(workers) {
                let jobs=group.iter().map(|&k|{
                    let deps=self.dependencies[k].iter().map(|d|
                        staged.get(d).or_else(||self.values.get(d)).cloned().map(|v|(d.clone(),v)).ok_or_else(||invalid("Missing evaluated dependency"))
                    ).collect::<Result<BTreeMap<_,_>,_>>()?;
                    Ok((k,deps))
                }).collect::<Result<Vec<_>,AetherError>>()?;
                let run=|k:&K, ds:&BTreeMap<K,Arc<V>>| {
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(||f(k,ds)))
                        .map_err(|_|invalid("Evaluation callback panicked"))?
                };
                let result = if jobs.len()==1 {
                    jobs.into_iter().map(|(k,ds)| Ok((k,Arc::new(run(k,&ds)?)))).collect::<Result<Vec<_>,AetherError>>()?
                } else {
                    std::thread::scope(|s| {
                        let handles:Vec<_>=jobs.into_iter().map(|(k,ds)|{
                            (k,s.spawn(move||run(k,&ds)))
                        }).collect();
                        // Join every worker, including when one failed.
                        let results:Vec<_>=handles.into_iter().map(|(k,h)|h.join().map_err(|_|invalid("Worker panic")).and_then(|r|r).map(|v|(k,Arc::new(v)))).collect();
                        results.into_iter().collect::<Result<Vec<_>,AetherError>>()
                    })?
                };
                for (k,v) in result { staged.insert(k.clone(),v); done.push(k.clone());}
            }
        }
        for k in &done {
            if self.versions.get(k)==Some(&u64::MAX) {return Err(invalid("Evaluation version exhausted"))}
        }
        self.values.extend(staged);
        for k in &done {
            self.dirty.remove(k);
            *self.versions.entry(k.clone()).or_default()+=1;
        }
        Ok(done)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn atomic_cow_and_incremental_topology() {
        let mut g=EvaluationGraph::<u8,i32>::default();
        let topology=BTreeMap::from([(1,BTreeSet::new()),(2,BTreeSet::from([1])),(3,BTreeSet::new()),(4,BTreeSet::from([2,3]))]);
        g.replace_topology(topology.clone()).unwrap();
        let f=|k:&u8,d:&BTreeMap<u8,Arc<i32>>|Ok(i32::from(*k)+d.values().map(|v|**v).sum::<i32>());
        assert_eq!(g.evaluate(2,f).unwrap(),vec![1,3,2,4]);
        let old=g.get(&4).unwrap().clone();
        let untouched=g.get(&3).unwrap().clone();
        g.invalidate(&1);
        assert!(g.evaluate(2,|k,d|if *k==4 {Err(invalid("test"))} else {f(k,d)}).is_err());
        assert!(Arc::ptr_eq(g.get(&4).unwrap(),&old));
        assert_eq!(g.version(&1),Some(1));
        assert_eq!(g.dirty().len(),3);
        assert_eq!(g.evaluate(2,|k,d|Ok(f(k,d)?+1)).unwrap(),vec![1,2,4]);
        assert_eq!(**g.get(&4).unwrap(),13);
        assert_eq!(*old,10);
        assert!(Arc::ptr_eq(g.get(&3).unwrap(),&untouched));
        let mut invalid_topology=topology;
        invalid_topology.get_mut(&1).unwrap().insert(4);
        assert!(g.replace_topology(invalid_topology).is_err());
        assert!(g.dirty().is_empty());
        g.replace_topology(BTreeMap::from([(1,BTreeSet::new()),(3,BTreeSet::new()),(4,BTreeSet::from([1,3]))])).unwrap();
        assert_eq!(g.evaluate(2,f).unwrap(),vec![4]);
        assert!(g.get(&2).is_none());
    }
    #[test] fn actual_parallel_workers() {
        use std::sync::Barrier;
        let mut g=EvaluationGraph::<u8,u8>::default();
        g.replace_topology(BTreeMap::from([(1,BTreeSet::new()),(2,BTreeSet::new())])).unwrap();
        let barrier=Barrier::new(2);
        // Both workers have to arrive before either may return.
        g.evaluate(2,|k,_|{barrier.wait(); Ok(*k)}).unwrap();
    }
    #[test] fn rejects_self_loop_missing_edge_and_deep_cycle() {
        let mut g=EvaluationGraph::<u8,i32>::default();
        let base=BTreeMap::from([(1,BTreeSet::new()),(2,BTreeSet::from([1])),(3,BTreeSet::from([2]))]);
        g.replace_topology(base.clone()).unwrap();
        g.evaluate(2,|k,_|Ok(i32::from(*k))).unwrap();
        // Self-loop rejected, committed state untouched.
        let mut self_loop=base.clone();
        self_loop.get_mut(&1).unwrap().insert(1);
        assert!(g.replace_topology(self_loop).is_err());
        // Missing dependency rejected.
        let mut missing=base.clone();
        missing.get_mut(&3).unwrap().insert(99);
        assert!(g.replace_topology(missing).is_err());
        // Deep 3-cycle rejected.
        let mut cyc=base;
        cyc.get_mut(&1).unwrap().insert(3);
        assert!(g.replace_topology(cyc).is_err());
        assert_eq!(g.levels().len(),3);
        assert_eq!(**g.get(&3).unwrap(),3);
    }
}

#[test]
fn codex_lazy_atomic_branches() {
    let mut g=EvaluationGraph::<u8,u8>::default();
    g.replace_topology([(0,[].into()),(1,[0].into()),(2,[0].into())].into()).unwrap();
    assert_eq!(g.evaluate_targets(&[1],1,|k,_|Ok(*k)).unwrap(),[0,1]);
    assert!(g.dirty().contains(&2));
    assert_eq!(g.evaluate_targets(&[2],1,|_,d|Ok(*d[&0])).unwrap(),[2]);
    let old=g.get(&0).unwrap().clone();
    assert_eq!(g.invalidate(&0),3);
    assert!(g.evaluate_targets(&[1],1,|k,_|if *k==1 {Err(invalid("fail"))} else {Ok(9)}).is_err());
    assert!(Arc::ptr_eq(&old,g.get(&0).unwrap()));
    assert_eq!(g.dirty().len(),3);
    assert!(g.evaluate_targets(&[9],1,|_,_|Ok(1)).is_err());
    assert_eq!(g.evaluate_targets(&[2],1,|_,_|Ok(9)).unwrap(),[0,2]);
    assert_eq!(g.dirty(),&[1].into());
    assert!(g.evaluate_targets(&[2],1,|_,_|panic!()).unwrap().is_empty());
}
