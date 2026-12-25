#![forbid(unsafe_code)]
use aether_nodes::{eval_blender_node,CatalogValue as V,ListElementKind as K,MenuItem};
use aether_nodes::catalog_graph::{Binding,Graph,GraphNode,Kind,Op,OutputPort,Wire,SocketItemCollection};
use serde::Deserialize;
use serde_json::{json,Value};
use std::collections::BTreeMap;
type Values=BTreeMap<String,V>;
type R<T>=Result<T,Box<dyn std::error::Error>>;
#[derive(Deserialize)]
struct Case{
    name:String,kind:String,
    #[serde(default)]format:String,
    #[serde(default)]items:Vec<(String,String,Value)>,
    order:Option<Vec<usize>>,selected:Option<i32>,
    dimensions:Option<usize>,values:Option<Vec<Value>>,integer:Option<bool>,
    size_input:Option<Vec<i32>>,color_input:Option<Vec<Value>>,color_integer:Option<bool>,
}
fn text(s:impl Into<String>)->V{V::Text(s.into())}
fn ints(v:impl IntoIterator<Item=i32>)->V{V::List{element:K::Int,values:v.into_iter().map(|x|V::Int(x as i64)).collect()}}
fn names(v:impl IntoIterator<Item=String>)->V{V::List{element:K::Text,values:v.into_iter().map(V::Text).collect()}}
fn vector(dim:usize,integer:bool,values:&[Value])->R<V>{
    if values.len()!=dim{return Err("vector fixture dimension mismatch".into());}
    if integer{
        let ints=values.iter().map(|x|x.as_i64().ok_or("integer fixture").and_then(|i|i32::try_from(i).map_err(|_|"integer fixture overflow"))).collect::<Result<Vec<_>,_>>()?;
        Ok(match dim{2=>V::IntVec2(ints.try_into().map_err(|_|"int2")?),3=>V::IntVec3(ints.try_into().map_err(|_|"int3")?),_=>return Err("integer vector dimension unsupported".into())})
    }else{
        let f=values.iter().map(|x|x.as_f64().ok_or("float fixture")).collect::<Result<Vec<_>,_>>()?;
        Ok(match dim{2=>V::Vec2(f.try_into().map_err(|_|"float2")?),3=>V::Vec3(f.try_into().map_err(|_|"float3")?),4=>V::Vec4(f.try_into().map_err(|_|"float4")?),_=>return Err("float vector dimension unsupported".into())})
    }
}
fn run_vector(dim:usize,integer:bool,values:&[Value])->R<V>{
    let p=BTreeMap::from([("Dimensions".into(),V::Int(dim as i64)),("Value".into(),vector(dim,integer,values)?)]);
    Ok(eval_blender_node(if integer{"FunctionNodeInputIntVector"}else{"FunctionNodeInputVector"},&p).ok_or("constant route absent")?)
}
fn ordered(c:&mut SocketItemCollection,order:&[usize])->R<()>{
    let existing=c.items.iter().map(|x|x.id).collect::<Vec<_>>();
    for id in existing{if !order.contains(&(id as usize)){c.remove(id)?;}}
    for(i,&id)in order.iter().enumerate(){
        let j=c.items.iter().position(|x|x.id==id as i32).ok_or("unknown reorder identity")?;
        c.move_index(j,i)?;
    }
    c.validate()?;
    Ok(())
}
fn schema(c:&SocketItemCollection)->Values{
    BTreeMap::from([("Item IDs".into(),ints(c.items.iter().map(|i|i.id))),("Item Names".into(),names(c.items.iter().map(|i|i.name.clone())))])
}
fn literal_sockets(p:Values)->BTreeMap<String,Binding>{p.into_iter().map(|(k,v)|(k,Binding::Literal(v))).collect()}
fn wire(node:&str,port:&str)->Wire{Wire{node:Some(node.into()),port:port.into()}}
fn catalog(n:&str,bl:&str,sockets:BTreeMap<String,Binding>,ports:BTreeMap<String,OutputPort>)->GraphNode{
    GraphNode{id:n.into(),operation:Op::Catalog{bl_idname:bl.into(),outputs:ports},sockets}
}
fn output(kind:Kind,selector:Option<&str>)->OutputPort{OutputPort{kind,selector:selector.map(str::to_owned)}}
fn run_format(c:&Case)->R<Value>{
    let mut col=SocketItemCollection::default();let mut p=Values::new();
    for(ty,n,val)in &c.items{
        let(kind,v)=match ty.as_str(){
            "INT"=>(Kind::Int,V::Int(val.as_i64().ok_or("int fixture")?)),
            "FLOAT"=>(Kind::Float,V::Float(val.as_f64().ok_or("float fixture")?)),
            "STRING"=>(Kind::Text,text(val.as_str().ok_or("text fixture")?)),_=>return Err("format type fixture".into())
        };
        let id=col.add(n.clone(),kind)?;
        p.insert(SocketItemCollection::socket_identifier(id),v);
    }
    if let Some(order)=&c.order{ordered(&mut col,order)?;}
    p.extend(schema(&col));p.insert("Format".into(),text(&c.format));
    let g=Graph{inputs:BTreeMap::new(),nodes:vec![catalog("f","FunctionNodeFormatString",literal_sockets(p),BTreeMap::from([("String".into(),output(Kind::Text,None))]))],outputs:BTreeMap::from([("String".into(),wire("f","String"))])};
    let encoded=serde_json::to_value(&g)?;
    let restored=Graph::import(encoded.into_deserializer())?;
    let result=restored.evaluate(&Values::new());
    let val=match result{Ok(v)=>json!({"value":v.get("String"),"order":col.items.iter().map(|i|SocketItemCollection::socket_identifier(i.id)).collect::<Vec<_>>()}),Err(e)=>json!({"invalid":e.to_string(),"order":col.items.iter().map(|i|SocketItemCollection::socket_identifier(i.id)).collect::<Vec<_>>()})};
    Ok(val)
}
fn run_menu(c:&Case)->R<Value>{
    let mut col=SocketItemCollection::default();for n in ["Alpha","Beta","Gamma"]{col.add(n.into(),Kind::Int)?;}
    let order=c.order.as_ref().ok_or("menu order missing")?;ordered(&mut col,order)?;
    let selected=c.selected.ok_or("menu selection missing")?;
    let active=col.items.iter().position(|x|x.id==selected).ok_or("selected id absent")?;
    col.set_active_index(Some(active))?;
    let items=col.items.iter().map(|i|MenuItem{id:i.id,name:i.name.clone()}).collect::<Vec<_>>();
    let m=V::Menu{selected,items};
    let mut p=schema(&col);
    let mut ports=BTreeMap::from([("Output".into(),output(Kind::Int,Some("Output")))]);
    let mut graph_outputs=BTreeMap::from([("Output".into(),wire("switch","Output")),("Menu".into(),wire("menu","Menu"))]);
    for item in &col.items{
        let key=SocketItemCollection::socket_identifier(item.id);
        p.insert(key.clone(),V::Int([31,53,-12][item.id as usize]));
        ports.insert(key.clone(),output(Kind::Bool,Some(&key)));
        graph_outputs.insert(key.clone(),wire("switch",&key));
    }
    let mut sockets=literal_sockets(p);sockets.insert("Menu".into(),Binding::Link(wire("menu","Menu")));
    let g=Graph{
        inputs:BTreeMap::new(),nodes:vec![
            catalog("menu","FunctionNodeInputMenu",literal_sockets(BTreeMap::from([("Value".into(),m)])),BTreeMap::from([("Menu".into(),output(Kind::Menu,None))])),
            catalog("switch","GeometryNodeMenuSwitch",sockets,ports)],
        outputs:graph_outputs
    };
    let encoded=serde_json::to_value(&g)?;
    let restored=Graph::import(encoded.into_deserializer())?;
    let values=restored.evaluate(&Values::new())?;
    let mut branches=BTreeMap::new();
    for item in &col.items{
        let V::Bool(b)=&values[&SocketItemCollection::socket_identifier(item.id)]else{return Err("branch bool absent".into())};
        branches.insert(item.id.to_string(),*b);
    }
    let V::Int(v)=&values["Output"]else{return Err("menu integer absent".into());};
    Ok(json!({"value":v,"menu":values["Menu"],"branches":branches,
       "order":col.items.iter().map(|i|SocketItemCollection::socket_identifier(i.id)).collect::<Vec<_>>() }))
}
use serde::de::IntoDeserializer;
fn main()->R<()>{
    let cases:Vec<Case>=serde_json::from_reader(std::io::stdin().lock())?;
    let mut out=BTreeMap::<String,Value>::new();
    for c in cases{
        let val=match c.kind.as_str(){
            "format"=>run_format(&c)?,"menu"=>run_menu(&c)?,
            "vector"=>serde_json::to_value(run_vector(c.dimensions.ok_or("dimensions")?,c.integer.unwrap_or(false),c.values.as_ref().ok_or("values")?)?)?,
            "comp"=>{
                let size=c.size_input.as_ref().ok_or("size")?;
                let color=c.color_input.as_ref().ok_or("color")?;
                let sizeval=run_vector(2,true,&size.iter().map(|n|json!(n)).collect::<Vec<_>>())?;
                let colorval=run_vector(color.len(),c.color_integer.unwrap_or(false),color)?;
                json!({"size":sizeval,"color":colorval})
            }
            _=>return Err("unknown fixture kind".into())
        };
        out.insert(c.name,val);
    }
    println!("{}",serde_json::to_string(&out)?);Ok(())
}

