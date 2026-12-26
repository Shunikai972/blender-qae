#![forbid(unsafe_code)]
use aether_rna::runtime::{Binding,CollectionBinding,RnaRuntime,RnaPointer,RnaValue as V};
use aether_scene::asset_catalog::AssetCatalogService;
use serde_json::{json,Value};
use std::collections::BTreeSet;

#[derive(Clone,Default)]
struct Host {parent:Option<RnaPointer>,flags:BTreeSet<String>,objects:Vec<RnaPointer>}
fn object(id:u64,name:&str)->RnaPointer{
    RnaPointer{id:Some(id),struct_id:"Object".into(),name:name.into()}
}
fn main()->Result<(),String>{
    let mut rt=RnaRuntime::<Host>::default();
    let mut h=Host::default();
    let mut rows=Vec::<Value>::new();
    rt.register("Object","parent",Binding{
        array_len:None, update:None,
        get:Box::new(|h|Ok(h.parent.clone().map_or(V::Null,V::Pointer))),
        set:Some(Box::new(|h,v|{
            h.parent=match v {V::Pointer(p) if p.struct_id=="Object"=>Some(p), V::Null=>None,_=>return Err("Object expected".into())};Ok(())
        }))
    })?;
    rt.register("ToolSettings","snap_elements",Binding{
        array_len:None, update:None,
        get:Box::new(|h|Ok(V::EnumFlags(h.flags.clone()))),
        set:Some(Box::new(|h,v|if let V::EnumFlags(f)=v{h.flags=f;Ok(())}else{Err("flags expected".into())}))
    })?;
    rt.register_collection("Collection","objects",CollectionBinding{
        update:None,list:Box::new(|h|Ok(h.objects.clone())),
        add:Some(Box::new(|h,p|{if p.struct_id!="Object" || h.objects.iter().any(|o|o.id==p.id){return Err("invalid or duplicate".into())}h.objects.push(p);Ok(())})),
        remove:Some(Box::new(|h,i|{if i>=h.objects.len(){return Err("index".into())}h.objects.remove(i);Ok(())})),
    })?;
    let a=object(1,"Alpha");let b=object(2,"Beta");
    for v in [V::Pointer(a.clone()),V::Pointer(b.clone()),V::Null]{
        rt.write_batch(&mut h,&[("Object","parent",v)])?;
        rows.push(json!(rt.read_pointer(&h,"Object","parent")?.map(|p|p.name)));
    }
    for flags in [vec!["EDGE","VERTEX"],vec!["FACE"],vec!["VOLUME","VERTEX"],vec!["__BAD__"]] {
        let v=V::EnumFlags(flags.into_iter().map(String::from).collect());
        let ok=rt.write_batch(&mut h,&[("ToolSettings","snap_elements",v)]).is_ok();
        rows.push(json!([ok,rt.read(&h,"ToolSettings","snap_elements")?]));
    }
    for item in [Some(a.clone()),Some(b),Some(a),None,None] {
        let ok=match item{Some(p)=>rt.collection_add(&mut h,"Collection","objects",p),None=>rt.collection_remove(&mut h,"Collection","objects",0)}.is_ok();
        rows.push(json!([ok,rt.collection_items(&h,"Collection","objects")?.into_iter().map(|p|p.name).collect::<Vec<_>>()]));
    }
    let root=std::path::Path::new("upstream/blender/tests/files/asset_library");
    let (mut svc,_)=AssetCatalogService::parse(&std::fs::read_to_string(root.join("blender_assets.cats.txt")).unwrap()).unwrap();
    svc.delete_catalog_by_id_soft("79a4f887-ab60-4bd4-94da-d572e27d6aed").unwrap();
    svc.update_catalog_path("3376b94b-a28d-4d05-86c1-bf30b937130d","character/Ellie/test-value").unwrap();
    let report=svc.reload_from_text(&std::fs::read_to_string(root.join("catalog_reload_test.cats.txt")).unwrap()).unwrap();
    println!("{}",json!({"rna":rows,"catalog":svc.catalog.entries,"reload":report}));
    Ok(())
}
