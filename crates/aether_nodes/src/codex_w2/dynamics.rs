//! Explicit dynamic item identity and typed function values.
//! No default fake menu selection, string concatenation or float coercion of
//! integer-vector output sockets.
use crate::{CatalogValue as V,ListElementKind as K,MenuItem};
use std::collections::{BTreeMap,BTreeSet};
type P=BTreeMap<String,V>;
type R<T>=Result<T,String>;
const MAX_ITEMS:usize=64;
const MAX_STRING:usize=1_000_000;
pub(crate) fn validate_menu(selected:i32,items:&[MenuItem])->R<usize>{
    if items.is_empty()||items.len()>MAX_ITEMS{return Err("menu item count".into());}
    let mut ids=BTreeSet::new();let mut names=BTreeSet::new();let mut cost=1usize;
    for it in items{
        if it.id<0||it.name.is_empty()||it.name.len()>256||it.name.contains('\0')||!ids.insert(it.id)||!names.insert(&it.name){return Err("invalid/duplicate menu item".into());}
        cost=cost.checked_add(it.name.len()+1).ok_or("menu budget overflow")?;
    }
    if !ids.contains(&selected){return Err("selected menu identity absent".into());}
    Ok(cost)
}
fn txt<'a>(p:&'a P,k:&str,d:&'a str)->R<&'a str>{
    match p.get(k){None=>Ok(d),Some(V::Text(s))if s.len()<=MAX_STRING&&!s.contains('\0')=>Ok(s),_=>Err(format!("invalid text socket {k}"))}
}
fn float_array<const N:usize>(x:[f64;N])->R<[f64;N]>{
    let mut out=x;for y in &mut out{let z=*y as f32;if !z.is_finite(){return Err("nonfinite float vector".into());}*y=z as f64;}Ok(out)
}
fn dimensions(p:&P,default:i64,max:i64)->R<i64>{
    let d=match p.get("Dimensions"){None=>default,Some(V::Int(i))=>*i,Some(V::Float(f))if f.is_finite()&&f.fract()==0.&&*f>=2.&&*f<=max as f64=>*f as i64,_=>return Err("dimensions must be an integer".into())};
    if (2..=max).contains(&d){Ok(d)}else{Err("unsupported vector dimensions".into())}
}
fn float_vector(p:&P)->R<V>{
    let default=match p.get("Value"){Some(V::Vec2(_))=>2,Some(V::Vec4(_))=>4,_=>3};
    match(dimensions(p,default,4)?,p.get("Value")){
        (2,None)=>Ok(V::Vec2([0.;2])),(3,None)=>Ok(V::Vec3([0.;3])),(4,None)=>Ok(V::Vec4([0.;4])),
        (2,Some(V::Vec2(v)))=>Ok(V::Vec2(float_array(*v)?)),(3,Some(V::Vec3(v)))=>Ok(V::Vec3(float_array(*v)?)),
        (4,Some(V::Vec4(v)))=>Ok(V::Vec4(float_array(*v)?)),_=>Err("float vector dimension/type mismatch".into())
    }
}
fn int_vector(p:&P)->R<V>{
    let default=if matches!(p.get("Value"),Some(V::IntVec2(_))){2}else{3};
    match(dimensions(p,default,3)?,p.get("Value")){
        (2,None)=>Ok(V::IntVec2([0;2])),(3,None)=>Ok(V::IntVec3([0;3])),
        (2,Some(V::IntVec2(v)))=>Ok(V::IntVec2(*v)),(3,Some(V::IntVec3(v)))=>Ok(V::IntVec3(*v)),
        // Legacy Vec3 literal may only be explicitly converted if every
        // scalar is an exactly representable signed integer; output remains typed.
        (3,Some(V::Vec3(v)))if v.iter().all(|x|x.is_finite()&&x.fract()==0.&&*x>=i32::MIN as f64&&*x<=i32::MAX as f64)=>Ok(V::IntVec3(v.map(|x|x as i32))),
        _=>Err("integer vector dimension/type mismatch".into())
    }
}
fn items(p:&P,ids_key:&str,names_key:&str)->R<Vec<(i32,String)>>{
    match(p.get(ids_key),p.get(names_key)){
        (None,None)=>Ok(vec![]),
        (Some(V::List{element:K::Int,values:a}),Some(V::List{element:K::Text,values:b}))=>{
            if a.len()!=b.len()||a.len()>MAX_ITEMS{return Err("dynamic item schema size".into());}
            let mut ids=BTreeSet::new();let mut names=BTreeSet::new();let mut out=vec![];
            for(x,y)in a.iter().zip(b){
                let(V::Int(i),V::Text(n))=(x,y)else{return Err("invalid item schema value".into())};
                let id=i32::try_from(*i).map_err(|_|"item id overflow")?;
                if id<0||n.is_empty()||n.len()>256||n.contains('\0')||!ids.insert(id)||!names.insert(n){return Err("invalid/duplicate dynamic item".into());}
                out.push((id,n.clone()));
            }
            Ok(out)
        },
        _=>Err("ordered item ids/names required".into())
    }
}
fn menu_switch(p:&P)->R<V>{
    let Some(V::Menu{selected,items:actual})=p.get("Menu")else{return Err("typed menu input/schema required".into());};
    validate_menu(*selected,actual)?;
    let expected=items(p,"Item IDs","Item Names")?;
    if expected.len()!=actual.len()||!expected.iter().zip(actual).all(|((i,n),a)|*i==a.id&&*n==a.name){return Err("menu enum schema conflict".into());}
    let o=txt(p,"Output","Output")?;
    let mut selected_value=None;let mut ty=None;let mut branch_output=None;let mut branch_menu_schema:Option<&[MenuItem]>=None;
    for item in actual{
        let id=format!("Item_{}",item.id);
        let v=p.get(&id).ok_or_else(||format!("missing menu branch {id}"))?;
        let k=K::of(v).ok_or("unsupported menu branch type")?;
        if let Some(t)=ty{if t!=k{return Err("menu branch type mismatch".into());}}else{ty=Some(k);}
        crate::w2_lists::validate(k,std::slice::from_ref(v)).map_err(|e|e.to_owned())?;
        if let V::Menu{items,..}=v{
            if branch_menu_schema.is_some_and(|s|s!=items.as_slice()){return Err("menu branch output schema conflict".into());}
            branch_menu_schema=Some(items);
        }
        if o==id{branch_output=Some(V::Bool(*selected==item.id));}
        if *selected==item.id{selected_value=Some(v.clone());}
    }
    if let Some(value)=branch_output{return Ok(value);}
    if o!="Output"&&o!=""{return Err("unknown menu switch output".into());}
    selected_value.ok_or_else(||"selected menu branch absent".into())
}
#[derive(Clone,Copy)]
struct Arg<'a>{name:&'a str,value:&'a V}
struct Lookup<'a>{args:Vec<Arg<'a>>,auto:usize,explicit:bool}
impl<'a> Lookup<'a>{
    fn get(&mut self,identifier:&str)->R<&'a V>{
        if identifier.is_empty(){
            if self.explicit{return Err("auto format index after explicit identifier".into());}
            let i=self.auto;self.auto=self.auto.checked_add(1).ok_or("format index overflow")?;
            return self.args.get(i).map(|a|a.value).ok_or_else(||"format input absent".into());
        }
        self.explicit=true;
        if identifier.as_bytes()[0].is_ascii_digit(){
            if !identifier.bytes().all(|x|x.is_ascii_digit()){return Err("invalid numeric format identifier".into());}
            let i=identifier.parse::<usize>().map_err(|_|"invalid index")?;
            self.args.get(i).map(|a|a.value).ok_or_else(||"format index absent".into())
        }else{self.args.iter().find(|a|a.name==identifier).map(|a|a.value).ok_or_else(||"format name absent".into())}
    }
}
fn dynamic_spec(spec:&str,lookup:&mut Lookup<'_>)->R<String>{
    let count=spec.bytes().filter(|&b|b==b'{').count();
    // In the verified 5.2.2 format node, the combined dynamic width and
    // precision case reports an error and clears the output.
    if count>1{return Err("combined dynamic width and precision unsupported by Blender 5.2.2".into());}
    if let Some(start)=spec.find('{'){
        let end=spec[start..].find('}').map(|i|i+start).ok_or("unclosed dynamic specifier")?;
        let key=&spec[start+1..end];
        let V::Int(n)=lookup.get(key)?else{return Err("dynamic format size must be int".into());};
        if *n>1024{return Err("dynamic format width/precision budget".into());}
        Ok(format!("{}{}{}",&spec[..start],(*n).max(0),&spec[end+1..]))
    }else if spec.contains('}'){Err("unmatched format brace".into())}else{Ok(spec.to_owned())}
}
#[derive(Default)]
struct Spec{fill:char,align:Option<char>,sign:Option<char>,zero:bool,width:usize,precision:Option<usize>,ty:Option<char>}
fn parse_spec(s:&str,numeric:bool)->R<Spec>{
    let c:Vec<char>=s.chars().collect();let mut i=0;let mut out=Spec{fill:' ',..Spec::default()};
    let align=|c:char|matches!(c,'<'|'>'|'^');
    if c.len()>=2&&align(c[1]){out.fill=c[0];out.align=Some(c[1]);i=2;}
    else if c.first().is_some_and(|&x|align(x)){out.align=Some(c[0]);i=1;}
    if numeric&&c.get(i).is_some_and(|x|matches!(x,'+'|'-'|' ')){out.sign=Some(c[i]);i+=1;}
    if numeric&&c.get(i)==Some(&'0'){out.zero=true;i+=1;}
    let read_n=|i:&mut usize|->R<Option<usize>>{
        let start=*i;while c.get(*i).is_some_and(|x|x.is_ascii_digit()){*i+=1;}
        if *i==start{return Ok(None);}
        let n=c[start..*i].iter().collect::<String>().parse::<usize>().map_err(|_|"format numeric budget")?;
        if n>1024{return Err("format width/precision budget".into());}
        Ok(Some(n))
    };
    out.width=read_n(&mut i)?.unwrap_or(0);
    if c.get(i)==Some(&'.'){i+=1;out.precision=Some(read_n(&mut i)?.ok_or("missing precision")?);}
    if let Some(&ty)=c.get(i){out.ty=Some(ty);i+=1;}
    if i!=c.len(){return Err("unsupported format syntax".into());}
    if out.precision.is_some_and(|x|x>128){return Err("precision budget".into());}
    Ok(out)
}
fn pad(s:String,spec:&Spec,numeric:bool)->R<String>{
    if spec.width==0{return Ok(s);}
    // The full Unicode terminal-width algorithm is outside this bounded
    // formatter; simple ASCII and Latin-1 text widths are deterministic.
    if s.chars().any(|c|c as u32>0xff)||spec.fill as u32>0xff{return Err("unsupported display width for Unicode format".into());}
    let n=spec.width.saturating_sub(s.chars().count());
    let repeat=|c:char,n:usize|std::iter::repeat_n(c,n).collect::<String>();
    if numeric&&spec.zero&&spec.align.is_none(){
        let mut chars=s.chars();let first=chars.next().unwrap_or(' ');
        return Ok(if matches!(first,'+'|'-'|' '){format!("{first}{}{}",repeat('0',n),chars.as_str())}else{format!("{}{s}",repeat('0',n))});
    }
    let(l,r)=match spec.align.unwrap_or(if numeric{'>'}else{'<'}){'<'=>(0,n),'>'=>(n,0),'^'=>(n/2,n-n/2),_=>return Err("invalid format alignment".into())};
    Ok(format!("{}{s}{}",repeat(spec.fill,l),repeat(spec.fill,r)))
}
fn exponent(s:String,upper:bool)->R<String>{
    let Some((mnt,exp))=s.split_once('e')else{return Ok(s)};
    let n=exp.parse::<i32>().map_err(|_|"bad scientific exponent")?;
    Ok(format!("{mnt}{}{}{:02}",if upper{'E'}else{'e'},if n<0{'-'}else{'+'},n.unsigned_abs()))
}
fn strip_zeros(s:&str)->String{
    if s.contains('.') {s.trim_end_matches('0').trim_end_matches('.').to_owned()}else{s.to_owned()}
}
fn format_path(v:&V,spec:&str)->R<String>{
    let(a,b)=spec.split_once('.').map(|(a,b)|(a,Some(b))).unwrap_or((spec,None));
    if a.is_empty()||!a.bytes().all(|c|c==b'#')||b.is_some_and(|x|x.is_empty()||!x.bytes().all(|c|c==b'#'))||a.len()>128||b.is_some_and(|x|x.len()>128){return Err("unsupported path format".into());}
    let (neg,s)=match v{
        V::Int(i)if i32::try_from(*i).is_ok()&&b.is_none()=>(*i<0,format!("{}",i.unsigned_abs())),
        V::Float(x)if (*x as f32).is_finite()=>{let x=*x as f32;(x.is_sign_negative(),format!("{:.*}",b.map_or(0,str::len),x.abs()))},
        _=>return Err("unsupported path format value type".into())
    };
    let whole=s.split('.').next().unwrap_or("");
    let n=a.len().saturating_sub(whole.len());
    Ok(format!("{}{}{s}",if neg{"-"}else{""},"0".repeat(n)))
}
fn render_arg(v:&V,pattern:&str)->R<String>{
    if pattern.contains('#'){return format_path(v,pattern);}
    if pattern.is_empty(){
        return Ok(match v{V::Int(i)if i32::try_from(*i).is_ok()=>i.to_string(),
            V::Float(x)if (*x as f32).is_finite()=>{let mut s=(*x as f32).to_string();if s.bytes().all(|b|b.is_ascii_digit()||b==b'-'){s.push_str(".0");}s},
            V::Text(s)if !s.contains('\0')&&s.len()<=MAX_STRING=>s.clone(),_=>return Err("unsupported format socket type/value".into())});
    }
    let numeric=matches!(v,V::Int(_)|V::Float(_));
    let spec=parse_spec(pattern,numeric)?;
    let sign=|negative:bool|if negative{"-"}else if spec.sign==Some('+'){"+"}else if spec.sign==Some(' '){" "}else{""};
    let text=match v{
        V::Int(x)if i32::try_from(*x).is_ok()=>{
            if spec.precision.is_some(){return Err("integer precision unsupported".into());}
            let m=x.unsigned_abs();
            let digits=match spec.ty{None|Some('d')=>m.to_string(),Some('x')=>format!("{m:x}"),Some('X')=>format!("{m:X}"),Some('b'|'B')=>format!("{m:b}"),Some('o')=>format!("{m:o}"),Some('c')if(0..=127).contains(x)=>return pad(char::from(*x as u8).to_string(),&spec,false),_=>return Err("unsupported integer format type".into())};
            format!("{}{digits}",sign(*x<0))
        }
        V::Float(x)if (*x as f32).is_finite()=>{
            let v=(*x as f32).abs();let p=spec.precision.unwrap_or(6);
            let d=match spec.ty{
                Some('f'|'F')=>format!("{v:.p$}"),
                Some('e'|'E')=>exponent(format!("{v:.p$e}"),spec.ty==Some('E'))?,
                Some('g'|'G')=>{
                    let p=p.max(1);
                    let e=if v==0.{0}else{(v as f64).log10().floor()as i32};
                    if e< -4||e>=p as i32{
                        let raw=format!("{:.*e}",p-1,v);let(m,n)=raw.split_once('e').ok_or("exponent missing")?;
                        exponent(format!("{}e{n}",strip_zeros(m)),spec.ty==Some('G'))?
                    }else{strip_zeros(&format!("{:.*}",(p as i32-1-e).max(0)as usize,v))}
                }
                None=>if let Some(p)=spec.precision{format!("{v:.p$}")}else{v.to_string()},
                _=>return Err("unsupported float format type".into())
            };
            format!("{}{d}",sign((*x as f32).is_sign_negative()))
        }
        V::Text(s)if s.len()<=MAX_STRING&&!s.contains('\0')=>{
            if !matches!(spec.ty,None|Some('s')){return Err("unsupported string format type".into());}
            if let Some(p)=spec.precision{s.chars().take(p).collect()}else{s.clone()}
        }
        _=>return Err("unsupported format socket type/value".into())
    };
    pad(text,&spec,numeric)
}
fn format_string(p:&P)->R<V>{
    let format=txt(p,"Format","")?;
    let order=items(p,"Item IDs","Item Names")?;
    let mut args=vec![];
    if order.is_empty()&&p.contains_key("Value")&&!p.contains_key("Item IDs"){
        args.push(Arg{name:"Value",value:p.get("Value").unwrap()});
    }
    for(id,name)in &order{
        let key=format!("Item_{id}");let v=p.get(&key).ok_or_else(||format!("missing format input {key}"))?;
        if !matches!(v,V::Int(_)|V::Float(_)|V::Text(_)){return Err("unsupported format item socket type".into());}
        args.push(Arg{name,value:v});
    }
    let mut lookup=Lookup{args,auto:0,explicit:false};
    let b=format.as_bytes();let(mut i,mut out)=(0,String::new());
    while i<b.len(){
        if b[i]==b'{'||b[i]==b'}'{
            let c=b[i];
            if b.get(i+1)==Some(&c){out.push(c as char);i+=2;}
            else if c==b'}'{return Err("unmatched closing format brace".into());}
            else{
                let start=i+1;let(mut depth,mut j)=(1usize,start);
                while j<b.len(){
                    match b[j]{b'{'=>{depth+=1;if depth>2{return Err("format nesting budget".into());}},b'}'=>{depth-=1;if depth==0{break;}},_=>{}}
                    j+=1;
                }
                if depth!=0{return Err("unclosed format field".into());}
                let field=&format[start..j];let(identifier,spec)=field.split_once(':').unwrap_or((field,""));
                let v=lookup.get(identifier)?;let spec=dynamic_spec(spec,&mut lookup)?;
                out.push_str(&render_arg(v,&spec)?);i=j+1;
            }
        }else{
            let start=i;while i<b.len()&&!matches!(b[i],b'{'|b'}'){i+=1;}
            out.push_str(&format[start..i]);
        }
        if out.len()>MAX_STRING{return Err("format output budget".into());}
    }
    Ok(V::Text(out))
}
pub(crate) fn route(node:&str,p:&P)->Option<V>{
    let r=match node{
        "FunctionNodeInputVector"=>float_vector(p),
        "FunctionNodeInputIntVector"=>int_vector(p),
        "FunctionNodeInputMenu"=>match p.get("Value"){
            Some(V::Menu{selected,items})=>validate_menu(*selected,items).map(|_|V::Menu{selected:*selected,items:items.clone()}),
            _=>Err("menu constant needs explicit enum schema".into())
        },
        "GeometryNodeMenuSwitch"=>menu_switch(p),
        "FunctionNodeFormatString"=>format_string(p),
        _=>return None
    };
    Some(r.unwrap_or_else(V::InvalidInput))
}

