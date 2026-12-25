use aether_geometry::{Face, Mesh, ShapeKey, UvLayer, VertexGroup};
use aether_mcp::AetherEngine;
use serde_json::{json,Value};

fn fixture()->AetherEngine{
    let mut e=AetherEngine::new(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    let mut m=Mesh::new("Patch",vec![[0.,0.,0.],[1.,0.,0.],[0.,1.,0.],[2.,2.,0.]],
        vec![Face{vertices:vec![0,1,2],smooth:false,material_index:0}]);
    m.uv_layers.push(UvLayer{name:"UV".into(),face_corner_uvs:vec![vec![[0.,0.],[1.,0.],[0.,1.]]]});
    m.vertex_groups=vec![VertexGroup{name:"A".into(),weights:vec![(0,1.),(1,0.25)]},
        VertexGroup{name:"B".into(),weights:vec![(0,0.5),(1,0.5),(2,0.)]}];
    m.shape_keys=vec![ShapeKey{name:"Smile".into(),value:0.75,offsets:vec![[0.,0.,0.25];4]}];
    e.scene.add_object("Patch",m,Default::default());e
}
fn op(e:&mut AetherEngine,id:&str,mut params:Value)->Result<Value,aether_core::AetherError>{
    params["object"]=json!("Patch");e.call_tool("operator.execute",&json!({"idname":id,"params":params}))
}
fn mesh(e:&AetherEngine)->&Mesh{&e.scene.find_by_name("Patch").unwrap().source_mesh}

#[test]
fn uv_clockwise_then_counterclockwise_preserves_other_attributes(){
    let mut e=fixture();let before=serde_json::to_value(mesh(&e)).unwrap();
    op(&mut e,"mesh.uvs_rotate",json!({"faces":[0]})).unwrap();
    assert_eq!(mesh(&e).uv_layers[0].face_corner_uvs[0][0],[0.,1.]);
    op(&mut e,"mesh.uvs_rotate",json!({"faces":[0],"use_ccw":true})).unwrap();
    assert_eq!(before,serde_json::to_value(mesh(&e)).unwrap());
}
#[test]
fn reverse_no_selection_and_absent_uv_are_true_noops(){
    let mut e=fixture();let rev=e.scene.revision;
    assert_eq!(op(&mut e,"mesh.uvs_reverse",json!({})).unwrap()["changed"],0);assert_eq!(e.scene.revision,rev);
    e.scene.find_by_name_mut("Patch").unwrap().source_mesh.uv_layers.clear();
    assert_eq!(op(&mut e,"mesh.uvs_rotate",json!({"faces":[0]})).unwrap()["changed"],0);
    assert!(mesh(&e).uv_layers.is_empty());
}
#[test]
fn invalid_index_context_or_parameters_are_atomic(){
    let mut e=fixture();let before=serde_json::to_value(mesh(&e)).unwrap();
    for (id,args) in [("mesh.uvs_rotate",json!({"faces":[42]})),("mesh.uvs_reverse",json!({"use_ccw":true})),
        ("object.vertex_group_invert",json!({})),("object.vertex_group_levels",json!({"active_group":"A","gain":"bad"})),
        ("object.vertex_group_quantize",json!({"active_group":"A","steps":0})),
        ("object.vertex_group_quantize",json!({"active_group":"A","group_select_mode":"BONE_SELECT"}))]{
        assert!(op(&mut e,id,args).is_err());
    }
    assert_eq!(before,serde_json::to_value(mesh(&e)).unwrap());
}
#[test]
fn sparse_inversion_creates_missing_memberships_and_drops_zero(){
    let mut e=fixture();let other=mesh(&e).vertex_groups[1].weights.clone();
    op(&mut e,"object.vertex_group_invert",json!({"active_group":"A"})).unwrap();
    assert_eq!(mesh(&e).vertex_groups[0].weights,vec![(1,0.75),(2,1.),(3,1.)]);
    assert_eq!(mesh(&e).vertex_groups[1].weights,other);
}
#[test]
fn group_levels_quantize_and_normalize_only_active_selection(){
    let mut e=fixture();e.w142.active_vgroup.insert("Patch".into(),0);
    op(&mut e,"object.vertex_group_levels",json!({"gain":1.5,"vertices":[1]})).unwrap();
    assert_eq!(mesh(&e).vertex_groups[0].weights[1].1,0.375);
    op(&mut e,"object.vertex_group_quantize",json!({"steps":4})).unwrap();
    assert_eq!(mesh(&e).vertex_groups[0].weights[1].1,0.5);
    op(&mut e,"object.vertex_group_normalize",json!({"vertices":[1]})).unwrap();
    assert_eq!(mesh(&e).vertex_groups[0].weights[1].1,1.);
    assert_eq!(mesh(&e).vertex_groups[1].weights[1].1,0.5);
}
#[test]
fn clean_distinguishes_unassigned_and_preserved_last_membership(){
    let mut e=fixture();
    op(&mut e,"object.vertex_group_clean",json!({"active_group":"B","limit":0.5,"keep_single":true})).unwrap();
    assert_eq!(mesh(&e).vertex_groups[1].weights,vec![(2,0.)]);
    op(&mut e,"object.vertex_group_clean",json!({"active_group":"B"})).unwrap();
    assert!(mesh(&e).vertex_groups[1].weights.is_empty());
}
#[test]
fn keep_single_refuses_an_ambiguous_historical_order_before_mutation(){
    let mut e=fixture();let before=serde_json::to_value(mesh(&e)).unwrap();
    let err=op(&mut e,"object.vertex_group_clean",json!({"group_select_mode":"ALL","limit":1.0,"keep_single":true})).unwrap_err();
    assert!(err.to_string().contains("membership order"));
    assert_eq!(before,serde_json::to_value(mesh(&e)).unwrap());
}
#[test]
fn corrupt_uv_storage_is_refused_without_touching_coordinates(){
    let mut e=fixture();
    e.scene.find_by_name_mut("Patch").unwrap().source_mesh.uv_layers[0].face_corner_uvs[0].pop();
    let before=serde_json::to_value(mesh(&e)).unwrap();
    assert!(op(&mut e,"mesh.uvs_rotate",json!({"faces":[0]})).is_err());
    assert_eq!(before,serde_json::to_value(mesh(&e)).unwrap());
}
#[test]
fn normalize_all_uses_per_vertex_sums_and_group_locks(){
    let mut e=fixture();e.w142.locked_vgroups.insert(("Patch".into(),0));
    op(&mut e,"object.vertex_group_normalize_all",json!({"lock_active":false})).unwrap();
    assert_eq!(mesh(&e).vertex_groups[1].weights,vec![(0,0.),(1,0.75),(2,1.)]);
}
#[test]
fn shape_clear_preserves_blocks_and_validates_all_bounds_before_edit(){
    let mut e=fixture();let rev=e.scene.revision;
    assert!(op(&mut e,"object.shape_key_clear",json!({"slider_bounds":{"Smile":[1,0]}})).is_err());
    assert_eq!(e.scene.revision,rev);
    op(&mut e,"object.shape_key_clear",json!({"slider_bounds":{"Smile":[0.125,1.]}})).unwrap();
    let k=&mesh(&e).shape_keys[0];assert_eq!(k.value,0.125);assert_eq!(k.offsets,vec![[0.,0.,0.25];4]);
}


// Regression guard for the observed Wave139 constant "reverted": true.
// No real external asset or user file is touched.
#[test]
fn brush_asset_revert_refuses_unrestorable_context_and_does_not_mutate() {
    let mut e=fixture();
    for has_volatile_brush in [false,true] {
        if has_volatile_brush {
            e.call_tool("operator.execute",&json!({
                "idname":"brush.asset_activate",
                "params":{"name":"VolatileFixture","size":31.0}
            })).unwrap();
        }
        let state=serde_json::to_value(&e.w139).unwrap();
        let scene=serde_json::to_value(&e.scene).unwrap();
        let desc=e.call_tool("operator.describe",&json!({"idname":"brush.asset_revert"})).unwrap();
        assert_eq!(desc["status"],"UNSUPPORTED");
        assert_eq!(desc["routed"],true);
        assert_eq!(desc["rust_native_available"],false);
        let rpc=e.handle_jsonrpc(&json!({"jsonrpc":"2.0","id":27,"method":"tools/call",
            "params":{"name":"operator.execute","arguments":{"idname":"brush.asset_revert","params":{}}}})).unwrap();
        assert_eq!(rpc["id"],27);
        let result=&rpc["result"];
        assert_eq!(result["isError"],true);
        assert!(result["content"][0]["text"].as_str().unwrap().contains("No headless implementation: brush.asset_revert"));
        assert!(result.get("structuredContent").is_none());
        let direct=aether_mcp::ops_wave139::execute(&mut e,"brush.asset_revert",&json!({})).unwrap_err();
        assert!(direct.to_string().contains("requires writable non-local brush asset and restore provenance"));
        assert_eq!(state,serde_json::to_value(&e.w139).unwrap());
        assert_eq!(scene,serde_json::to_value(&e.scene).unwrap());
    }
}
