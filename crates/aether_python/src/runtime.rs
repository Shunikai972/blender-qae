//! Opt-in native execution of the strictly parsed bpy operator-call subset.
//! No CPython, eval, import, networking, subprocess or filesystem execution.
use crate::{parse_safe_bpy_script,BpyCommand};
use aether_core::AetherError;
use serde_json::{Map,Value};
use std::collections::{BTreeMap,BTreeSet};
fn bad(v:impl Into<String>)->AetherError{AetherError::InvalidInput(v.into())}

#[derive(Debug,Clone,Default)]
pub struct ExecutionPolicy{
    enabled:bool,
    max_ops:usize,
    allowed:BTreeSet<String>,
}
impl ExecutionPolicy{
    /// This must be an explicit host policy, not derived from untrusted script text.
    pub fn native_only(allowed:impl IntoIterator<Item=String>,max_ops:usize)->Result<Self,AetherError>{
        if max_ops==0||max_ops>4096{return Err(bad("Invalid execution operation budget"))}
        Ok(Self{enabled:true,allowed:allowed.into_iter().collect(),max_ops})
    }
}
type Native<T>=Box<dyn Fn(&mut T,&Map<String,Value>)->Result<Value,AetherError>+Send+Sync>;
pub struct BpyRuntime<T>{ops:BTreeMap<String,Native<T>>}
impl<T> Default for BpyRuntime<T>{fn default()->Self{Self{ops:BTreeMap::new()}}}
impl<T:Clone> BpyRuntime<T>{
    /// Register trusted compiled Rust callbacks, no dynamic code registration.
    /// Callbacks must only mutate the given state; external side effects are not permitted.
    pub fn register(&mut self,operator:&str,f:impl Fn(&mut T,&Map<String,Value>)->Result<Value,AetherError>+Send+Sync+'static)->Result<(),AetherError>{
        let parsed=parse_safe_bpy_script(&format!("bpy.ops.{operator}()"))?;
        if parsed.len()!=1||parsed[0].operator_id!=operator||!parsed[0].kwargs.is_empty()||self.ops.contains_key(operator){
            return Err(bad("Invalid or duplicate registered operation"))
        }
        self.ops.insert(operator.into(),Box::new(f));
        Ok(())
    }
    /// Default policy denies execution. Entire script is parsed and authorized before
    /// any callback. On any failure, the editable state is unchanged.
    pub fn execute(&self,state:&mut T,script:&str,policy:&ExecutionPolicy)->Result<Vec<Value>,AetherError>{
        if !policy.enabled {return Err(bad("Native script runtime disabled"))}
        let cmds=parse_safe_bpy_script(script)?;
        self.execute_plan(state,&cmds,policy)
    }
    /// Raw typed plans MUST pass the same identifier and capability gate. Does not
    /// grant execution to operators merely because they exist in an MCP registry.
    pub fn execute_plan(&self,state:&mut T,cmds:&[BpyCommand],policy:&ExecutionPolicy)->Result<Vec<Value>,AetherError>{
        if !policy.enabled||cmds.len()>policy.max_ops{return Err(bad("Native script runtime disabled or operation budget exceeded"))}
        let mut budget=1_048_576;
        for cmd in cmds {
            if !policy.allowed.contains(&cmd.operator_id)||!self.ops.contains_key(&cmd.operator_id) {
                return Err(bad(format!("Operation not authorized: {}",cmd.operator_id)))
            }
            if cmd.operator_id.len()>budget {return Err(bad("Typed plan exceeds data budget"))}
            budget-=cmd.operator_id.len();
            if cmd.kwargs.len()>256 || !cmd.kwargs.iter().all(|(k,v)|{
                if !crate::identifier(k)||k.len()>budget{return false}budget-=k.len();bounded(v,0,&mut budget)
            }) {
                return Err(bad("Typed plan exceeds data budget"))
            }
        }
        let mut stage=state.clone();
        let mut result=Vec::new();
        for cmd in cmds{
            let value=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||(self.ops[&cmd.operator_id])(&mut stage,&cmd.kwargs)))
                .map_err(|_|bad("Native script callback panicked"))??;
            result.push(value);
        }
        *state=stage;
        Ok(result)
    }
}
fn bounded(v:&Value,depth:usize,budget:&mut usize)->bool{
    if depth>32||*budget==0{return false}
    *budget-=1;
    match v{
        Value::Array(values)=>values.iter().all(|v|bounded(v,depth+1,budget)),
        Value::String(s)=>{if s.len()>*budget{return false}*budget-=s.len();true},
        Value::Object(entries)=>{
            if entries.len()>256{return false}
            entries.iter().all(|(k,v)|{
                if k.len()>*budget{return false}
                *budget-=k.len();
                bounded(v,depth+1,budget)
            })
        },
        _=>true,
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn native_callback_panic_rolls_back(){
        let mut rt=BpyRuntime::<i64>::default();
        rt.register("mesh.native_test",|s,_|{*s=99;panic!("test rollback")}).unwrap();
        let policy=ExecutionPolicy::native_only(["mesh.native_test".into()],1).unwrap();
        let mut s=1;
        assert!(rt.execute(&mut s,"bpy.ops.mesh.native_test()",&policy).is_err());
        assert_eq!(s,1);
    }
    #[test]fn opt_in_atomic_and_fail_closed(){
        let mut rt=BpyRuntime::<i64>::default();
        rt.register("mesh.native_test",|s,args|{*s+=args.get("n").and_then(Value::as_i64).ok_or_else(||bad("Expected integer"))?;Ok(Value::from(*s))}).unwrap();
        let mut s=0;let script="bpy.ops.mesh.native_test(n=3)";
        assert!(rt.execute(&mut s,script,&ExecutionPolicy::default()).is_err());
        let policy=ExecutionPolicy::native_only(["mesh.native_test".into()],2).unwrap();
        assert!(rt.execute(&mut s,&format!("{script}\nbpy.ops.wm.open_mainfile(filepath='file')"),&policy).is_err());
        assert_eq!(s,0);
        assert!(rt.execute(&mut s,&format!("{script}\nbpy.ops.mesh.native_test(n='bad')"),&policy).is_err());
        assert_eq!(s,0);
        assert_eq!(rt.execute(&mut s,&format!("{script}\n{script}"),&policy).unwrap(),vec![Value::from(3),Value::from(6)]);
        assert_eq!(s,6);
        assert!(rt.execute(&mut s,&format!("{script}\n{script}\n{script}"),&policy).is_err());
    }
    #[test]fn nested_objects_commit_and_roll_back(){
        let mut rt=BpyRuntime::<i64>::default();
        rt.register("mesh.native_nested",|s,args|{
            let n=args.get("nested").and_then(Value::as_object)
                .and_then(|o|o.get("n")).and_then(Value::as_i64)
                .ok_or_else(||bad("Expected nested integer"))?;
            *s+=n;
            Ok(Value::from(*s))
        }).unwrap();
        let command=||BpyCommand{
            operator_id:"mesh.native_nested".into(),
            kwargs:Map::from_iter([("nested".into(),serde_json::json!({"n":3}))]),
        };
        let mut s=0;
        assert!(rt.execute_plan(&mut s,&[command()],&ExecutionPolicy::default()).is_err());
        assert_eq!(s,0);
        let policy=ExecutionPolicy::native_only(["mesh.native_nested".into()],2).unwrap();
        assert_eq!(rt.execute_plan(&mut s,&[command()],&policy).unwrap(),vec![Value::from(3)]);
        assert_eq!(s,3);
        let mut invalid=command();
        invalid.kwargs=Map::from_iter([("nested".into(),serde_json::json!({"n":"bad"}))]);
        assert!(rt.execute_plan(&mut s,&[command(),invalid],&policy).is_err());
        assert_eq!(s,3);
        assert_eq!(rt.execute(&mut s,r#"bpy.ops.mesh.native_nested(nested={"n":3})"#,&policy).unwrap(),vec![Value::from(6)]);
        assert_eq!(s,6);
    }
    #[test]fn typed_plan_rejects_unbounded_nested_values(){
        let mut rt=BpyRuntime::<i64>::default();
        rt.register("mesh.native_nested",|s,_|{*s+=1;Ok(Value::from(*s))}).unwrap();
        let policy=ExecutionPolicy::native_only(["mesh.native_nested".into()],1).unwrap();
        let command=|kwargs:Map<String,Value>|BpyCommand{operator_id:"mesh.native_nested".into(),kwargs};
        let reject=|cmd:BpyCommand|{
            let mut s=7;
            assert!(rt.execute_plan(&mut s,&[cmd],&policy).is_err());
            assert_eq!(s,7);
        };
        let mut deep=Value::from(1);
        for _ in 0..33{
            deep=Value::Object(Map::from_iter([("n".into(),deep)]));
        }
        reject(command(Map::from_iter([("nested".into(),deep)])));
        let many=(0..257).map(|i|(i.to_string(),Value::from(0))).collect();
        reject(command(Map::from_iter([("nested".into(),Value::Object(many))])));
        reject(command(Map::from_iter([("bad-key".into(),Value::from(1))])));
        let large="x".repeat(1_048_576);
        reject(command(Map::from_iter([("nested".into(),Value::Object(Map::from_iter([(large.clone(),Value::from(0))])))])));
        reject(command(Map::from_iter([("nested".into(),Value::Object(Map::from_iter([("s".into(),Value::String(large))])))])));
    }
}
