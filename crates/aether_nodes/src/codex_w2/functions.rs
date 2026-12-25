//! Typed scalar function-node kernels matching the observable Blender 5.2.2
//! socket types and operation semantics. All arithmetic has defined Rust
//! overflow handling; cases where Blender reports invalid input are explicit errors.
use crate::CatalogValue as V;
use std::collections::BTreeMap;
type P=BTreeMap<String,V>;
type R<T>=Result<T,&'static str>;
fn get<'a>(p:&'a P,keys:&[&str])->Option<&'a V>{keys.iter().find_map(|k|p.get(*k))}
fn text<'a>(p:&'a P,keys:&[&str],d:&'a str)->R<&'a str>{
    match get(p,keys){None=>Ok(d),Some(V::Text(v))if !v.contains('\0')&&v.len()<=1_000_000=>Ok(v),_=>Err("invalid or oversized string input")}
}
fn i(p:&P,keys:&[&str],d:i32)->R<i32>{match get(p,keys){None=>Ok(d),Some(V::Int(v))=>i32::try_from(*v).map_err(|_|"integer outside Blender int32"),_=>Err("integer input required")}}
fn f(p:&P,keys:&[&str],d:f32)->R<f32>{
    let x=match get(p,keys){None=>d,Some(V::Float(v))=>*v as f32,Some(V::Int(v))=>*v as f32,_=>return Err("float input required")};
    x.is_finite().then_some(x).ok_or("non-finite float")
}
fn b(p:&P,keys:&[&str],d:bool)->R<bool>{match get(p,keys){None=>Ok(d),Some(V::Bool(v))=>Ok(*v),_=>Err("boolean input required")}}
fn v(p:&P,keys:&[&str],d:[f32;3])->R<[f32;3]>{
    let x=match get(p,keys){None=>d,Some(V::Vec3(v))=>v.map(|v|v as f32),_=>return Err("vector input required")};
    x.iter().all(|v|v.is_finite()).then_some(x).ok_or("non-finite vector")
}
fn result_int(v:i32)->V{V::Int(v as i64)}
fn quotient(a:i32,b:i32)->R<i32>{
    if b==0{return Ok(0)}
    a.checked_div(b).ok_or("integer division overflow")
}
fn rem(a:i32,b:i32)->R<i32>{if b==0{Ok(0)}else{a.checked_rem(b).ok_or("integer remainder overflow")}}
fn floorq(a:i32,b:i32)->R<i32>{
    let q=quotient(a,b)?;let r=rem(a,b)?;
    Ok(q-if r!=0&&(r<0)!=(b<0){1}else{0})
}
fn ceilq(a:i32,b:i32)->R<i32>{
    let q=quotient(a,b)?;let r=rem(a,b)?;
    Ok(q+if r!=0&&(r<0)==(b<0){1}else{0})
}
fn gcd(mut a:u32,mut b:u32)->u32{while b!=0{let r=a%b;a=b;b=r;}a}
fn integer(p:&P)->R<V>{
    let a=i(p,&["Value","A"],0)?;let bb=i(p,&["Value_001","B"],0)?;let c=i(p,&["Value_002","C"],0)?;
    let op=text(p,&["Operation"],"ADD")?;
    let x=match op{
        "ADD"=>a.wrapping_add(bb),"SUBTRACT"=>a.wrapping_sub(bb),"MULTIPLY"=>a.wrapping_mul(bb),"MULTIPLY_ADD"=>a.wrapping_mul(bb).wrapping_add(c),
        "DIVIDE"=>quotient(a,bb)?,"DIVIDE_FLOOR"=>floorq(a,bb)?,"DIVIDE_CEIL"=>ceilq(a,bb)?,
        "DIVIDE_ROUND"=>{if bb==0{0}else{let d=(bb as i64).abs();let n=(a as i64).abs();i32::try_from(((2*n+d)/(2*d))*(a.signum() as i64)*(bb.signum() as i64)).map_err(|_|"integer round overflow")?}},
        "POWER"=>if bb>=0{a.wrapping_pow(bb as u32)}else if a==1{1}else if a == -1 {if bb&1==0{1}else{-1}}else{0},
        "FLOORED_MODULO"=>{let r=rem(a,bb)?;if r!=0&&(r<0)!=(bb<0){r.wrapping_add(bb)}else{r}},
        "MODULO"=>rem(a,bb)?,"ABSOLUTE"=>a.wrapping_abs(),"NEGATE"=>a.wrapping_neg(),"SIGN"=>a.signum(),"MINIMUM"=>a.min(bb),"MAXIMUM"=>a.max(bb),
        "GCD"=>i32::try_from(gcd(a.unsigned_abs(),bb.unsigned_abs())).map_err(|_|"GCD overflow")?,
        "LCM"=>{let g=gcd(a.unsigned_abs(),bb.unsigned_abs());if g==0{0}else{i32::try_from(u64::from(a.unsigned_abs()/g)*u64::from(bb.unsigned_abs())).map_err(|_|"LCM overflow")?}},
        _=>return Err("unknown integer math operation"),
    };
    Ok(result_int(x))
}
fn boolean(p:&P)->R<V>{
    let a=b(p,&["Boolean","A"],false)?;let bb=b(p,&["Boolean_001","B"],false)?;
    Ok(V::Bool(match text(p,&["Operation"],"AND")?{
        "AND"=>a&&bb,"OR"=>a||bb,"NOT"=>!a,"NAND"=>!(a&&bb),"NOR"=>!(a||bb),"XNOR"=>a==bb,"XOR"=>a!=bb,"IMPLY"=>!a||bb,"NIMPLY"=>a&&!bb,
        _=>return Err("unknown boolean operation"),
    }))
}
fn bit(p:&P)->R<V>{
    let a=i(p,&["A"],0)?;let bb=i(p,&["B"],0)?;let shift=i(p,&["Shift"],0)?;
    let v=match text(p,&["Operation"],"AND")?{
        "AND"=>a&bb,"OR"=>a|bb,"XOR"=>a^bb,"NOT"=>!a,
        "SHIFT"=>if shift>=32||shift<=-32{0}else if shift<0{((a as u32)>>shift.unsigned_abs())as i32}else{((a as u32)<<(shift as u32))as i32},
        "ROTATE"=>(a as u32).rotate_left(shift.rem_euclid(32) as u32)as i32,
        _=>return Err("unknown bit operation"),
    };Ok(result_int(v))
}
fn float_int(p:&P)->R<V>{
    let x=f(p,&["Float"],0.)?;
    let rounded=match text(p,&["Rounding Mode"],"ROUND")?{"ROUND"=>x.round(),"FLOOR"=>x.floor(),"CEILING"|"CEIL"=>x.ceil(),"TRUNCATE"=>x.trunc(),_=>return Err("unknown rounding mode")};
    if rounded>=2147483648.||rounded< -2147483648.{return Err("float-to-int overflow")}
    Ok(result_int(rounded as i32))
}
fn cmp_ord<T:PartialOrd+PartialEq>(a:T,b:T,op:&str)->R<bool>{
    Ok(match op{"LESS_THAN"=>a<b,"LESS_EQUAL"=>a<=b,"GREATER_THAN"=>a>b,"GREATER_EQUAL"=>a>=b,"EQUAL"=>a==b,"NOT_EQUAL"=>a!=b,_=>return Err("unknown ordered comparison")})
}
fn cmp_float(a:f32,bb:f32,eps:f32,op:&str)->R<bool>{match op{"EQUAL"=>Ok((a-bb).abs()<=eps),"NOT_EQUAL"=>Ok((a-bb).abs()>eps),_=>cmp_ord(a,bb,op)}}
fn compare(p:&P)->R<V>{
    let op=text(p,&["Operation"],"GREATER_THAN")?;
    let default=match p.get("A"){Some(V::Int(_))=>"INT",Some(V::Bool(_))=>"BOOLEAN",Some(V::Vec3(_))=>"VECTOR",Some(V::Text(_))=>"STRING",Some(V::Color(_))=>"RGBA",_=>"FLOAT"};
    let ty=text(p,&["Data Type"],default)?;
    let ep=f(p,&["Epsilon"],0.001)?;
    let answer=match ty{
        "INT"=>cmp_ord(i(p,&["A"],0)?,i(p,&["B"],0)?,op)?,
        "FLOAT"=>cmp_float(f(p,&["A"],0.)?,f(p,&["B"],0.)?,ep,op)?,
        "BOOLEAN"=>cmp_ord(b(p,&["A"],false)?,b(p,&["B"],false)?,op)?,
        "STRING"=>{if !matches!(op,"EQUAL"|"NOT_EQUAL"){return Err("unsupported string compare mode")}cmp_ord(text(p,&["A"],"")?,text(p,&["B"],"")?,op)?}
        "VECTOR"|"FLOAT_VECTOR"=>{
            let a=v(p,&["A"],[0.;3])?;let bb=v(p,&["B"],[0.;3])?;
            let dot=|a:[f32;3],b:[f32;3]|a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
            let length=|v:[f32;3]|dot(v,v).sqrt();
            match text(p,&["Mode"],"ELEMENT")?{
                "ELEMENT"=>{let out=[cmp_float(a[0],bb[0],ep,op)?,cmp_float(a[1],bb[1],ep,op)?,cmp_float(a[2],bb[2],ep,op)?];if op=="NOT_EQUAL"{out.into_iter().any(|b|b)}else{out.into_iter().all(|b|b)}},
                "AVERAGE"=>cmp_float(a.into_iter().sum::<f32>()/3.,bb.into_iter().sum::<f32>()/3.,ep,op)?,
                "LENGTH"=>cmp_float(length(a),length(bb),ep,op)?,
                "DOT_PRODUCT"=>{let x=dot(a,bb);let y=f(p,&["C"],0.9)?;if op=="NOT_EQUAL"{(x-y).abs()>=ep}else{cmp_float(x,y,ep,op)?}},
                "DIRECTION"=>{let denom=length(a)*length(bb);let angle=if denom>0.{(dot(a,bb)/denom).clamp(-1.,1.).acos()}else{0.};cmp_float(angle,f(p,&["Angle"],0.0872665)?,ep,op)?}
                _=>return Err("unsupported vector compare mode"),
            }
        },
        _=>return Err("unsupported comparison data type")
    };
    Ok(V::Bool(answer))
}
// Jenkins integer hash shared by the Blender noise functions. Preserve input
// bit patterns (including negative int IDs and f32 values).
fn hash(words:&[u32])->u32{
    let base=0xdead_beefu32.wrapping_add(words.len()as u32*4+13);
    let [mut a,mut b,mut c]=std::array::from_fn(|i|base.wrapping_add(*words.get(i).unwrap_or(&0)));
    if words.len()==4{
        macro_rules! mix{($x:ident,$y:ident,$z:ident,$k:literal)=>{{$x=$x.wrapping_sub($z)^$z.rotate_left($k);$z=$z.wrapping_add($y);}}}
        mix!(a,b,c,4);mix!(b,c,a,6);mix!(c,a,b,8);mix!(a,b,c,16);mix!(b,c,a,19);mix!(c,a,b,4);a=a.wrapping_add(words[3]);
    }
    macro_rules! step{($x:ident,$y:ident,$k:literal)=>{$x=($x^$y).wrapping_sub($y.rotate_left($k));}}
    step!(c,b,14);step!(a,c,11);step!(b,a,25);step!(c,b,16);step!(a,c,4);step!(b,a,14);step!(c,b,24);c
}
fn unit(words:&[u32])->f32{hash(words)as f32/(u32::MAX as f32)}
fn random(p:&P)->R<V>{
    let id=i(p,&["ID"],0)?as u32;let seed=i(p,&["Seed"],0)?as u32;
    Ok(match text(p,&["Data Type"],"FLOAT")?{
        "FLOAT"=>{let(lo,hi)=(f(p,&["Min"],0.)?,f(p,&["Max"],1.)?);let x=unit(&[seed,id])*(hi-lo)+lo;if !x.is_finite(){return Err("random range overflow")}V::Float(x as f64)},
        "INT"=>{let(mut lo,mut hi)=(i(p,&["Min"],0)?,i(p,&["Max"],100)?);if lo>hi{std::mem::swap(&mut lo,&mut hi)}let span=(hi as u32).wrapping_sub(lo as u32).wrapping_add(1);let x=hash(&[id,seed]);result_int((lo as u32).wrapping_add(if span==0{x}else{x%span})as i32)},
        "BOOLEAN"|"BOOL"=>V::Bool(unit(&[id,seed])<=f(p,&["Probability"],0.5)?),
        "FLOAT_VECTOR"|"VECTOR"=>{let(lo,hi)=(v(p,&["Min"],[0.;3])?,v(p,&["Max"],[1.;3])?);let x:[f32;3]=std::array::from_fn(|i|unit(&[seed,id,i as u32])*(hi[i]-lo[i])+lo[i]);if x.iter().any(|x|!x.is_finite()){return Err("random vector range overflow")}V::Vec3(x.map(f64::from))},
        _=>return Err("unsupported random value type")
    })
}
fn hash_value(p:&P)->R<V>{
    let seed=i(p,&["Seed"],0)?as u32;
    let default=match p.get("Value"){Some(V::Text(_))=>"STRING",Some(V::Float(_))=>"FLOAT",Some(V::Vec3(_))=>"VECTOR",Some(V::Color(_))=>"RGBA",Some(V::Quat(_))=>"ROTATION",Some(V::Matrix4(_))=>"MATRIX",_=>"INT"};
    let h=match text(p,&["Data Type"],default)?{
        "INT"=>hash(&[i(p,&["Value"],0)?as u32]),
        "FLOAT"=>hash(&[f(p,&["Value"],0.)?.to_bits()]),
        "VECTOR"|"FLOAT_VECTOR"=>hash(&v(p,&["Value"],[0.;3])?.map(f32::to_bits)),
        "STRING"=>text(p,&["Value"],"")?.bytes().fold(0u32,|h,c|h.wrapping_mul(37).wrapping_add(c as u32)),
        "RGBA"=>{let Some(V::Color(v))=p.get("Value")else{return Err("color required")};if v.iter().any(|f|!f.is_finite()){return Err("non-finite color")}hash(&v.map(f32::to_bits))},
        "ROTATION"=>{let Some(V::Quat(v))=p.get("Value")else{return Err("rotation required")};if v.iter().any(|f|!f.is_finite()){return Err("non-finite rotation")}hash(&v.map(|x|(x as f32).to_bits()))},
        "MATRIX"=>{let Some(V::Matrix4(v))=p.get("Value")else{return Err("matrix required")};if v.iter().any(|f|!f.is_finite()){return Err("non-finite matrix")}
            let h:[u32;4]=std::array::from_fn(|j|hash(&[0,1,2,3].map(|i|(v[i*4+j]as f32).to_bits())));hash(&h)},
        _=>return Err("unsupported hash input type"),
    };Ok(result_int(hash(&[h,seed])as i32))
}
fn parse_int(s:&str,base:i32)->(i32,usize){
    if !(2..=36).contains(&base){return (0,0)}
    let mut at=0;let negative=s.as_bytes().first()==Some(&b'-');if negative{at=1;}
    let start=at;let mut value=0i64;
    for c in s[at..].chars(){let Some(d)=c.to_digit(base as u32)else{break};let Some(n)=value.checked_mul(base as i64).and_then(|n|n.checked_add(d as i64))else{return (0,0)};value=n;at+=c.len_utf8();}
    if at==start{return(0,0)}if negative{value=-value;}
    i32::try_from(value).ok().map_or((0,0),|v|(v,at))
}
fn parse_float(s:&str)->(f32,usize){
    let u=s.as_bytes();let mut j=usize::from(u.first()==Some(&b'-'));let initial=j;
    while u.get(j).is_some_and(|x|x.is_ascii_digit()){j+=1}
    let mut n=j-initial;
    if u.get(j)==Some(&b'.'){j+=1;let start=j;while u.get(j).is_some_and(|x|x.is_ascii_digit()){j+=1}n+=j-start;}
    if n==0{return(0.,0)}
    if matches!(u.get(j),Some(b'e'|b'E')){
        let prior=j;j+=1;if matches!(u.get(j),Some(b'+'|b'-')){j+=1}
        let start=j;while u.get(j).is_some_and(|x|x.is_ascii_digit()){j+=1}
        if j==start{j=prior;}
    }
    s[..j].parse::<f32>().ok().filter(|v|v.is_finite()).map_or((0.,0),|v|(v,j))
}
fn strings(id:&str,p:&P)->R<V>{
    let s=text(p,&["String"],"")?;
    Ok(match id{
        "FunctionNodeStringLength"=>V::Int(s.chars().count()as i64),
        "FunctionNodeReverseString"=>V::Text(s.chars().rev().collect()),
        "FunctionNodeTrimString"=>{
            let mut chars=text(p,&["Characters"],"")?.as_bytes().to_vec();
            if b(p,&["Whitespace"],true)?{chars.extend_from_slice(b" \t\n\r")}
            let u=s.as_bytes();let start=if b(p,&["Start"],true)?{u.iter().position(|v|!chars.contains(v)).unwrap_or(0)}else{0};
            let end=if b(p,&["End"],true)?{u.iter().rposition(|v|!chars.contains(v)).map(|i|i+1).unwrap_or(u.len())}else{u.len()};
            V::Text(std::str::from_utf8(&u[start..end]).map_err(|_|"trim produces invalid UTF-8")?.into())
        }
        "FunctionNodeSetStringCase"=>{
            let upper=match text(p,&["Case"],"Uppercase")?{"Uppercase"|"UPPERCASE"=>true,"Lowercase"|"LOWERCASE"=>false,_=>return Err("unknown case operation")};
            V::Text(s.chars().map(|c|if upper{let mut x=c.to_uppercase();let a=x.next().unwrap();if x.next().is_some(){c}else{a}}else{let mut x=c.to_lowercase();let a=x.next().unwrap();if x.next().is_some(){c}else{a}}).collect())
        }
        "FunctionNodeSliceString"=>{let start=i(p,&["Position"],0)?;let length=i(p,&["Length"],10)?;let a=start.max(0)as usize;let end=(start as i64+length as i64).max(0)as usize;V::Text(s.chars().skip(a).take(end.saturating_sub(a)).collect())}
        "FunctionNodeFindInString"=>{
            let q=text(p,&["Search"],"")?;
            if text(p,&["Output"],"First Found")?=="Count"{V::Int(if q.is_empty(){0}else{s.matches(q).count()as i64})}
            else{let pos=if q.is_empty(){Some(0)}else{match text(p,&["Mode"],"From Start")?{"From Start"|"FROM_START"=>s.find(q),"From End"|"FROM_END"=>s.rfind(q),_=>return Err("unknown find mode")}};V::Int(pos.map_or(0,|i|s[..i].chars().count())as i64)}
        }
        "FunctionNodeMatchString"=>{let q=text(p,&["Key","Search"],"")?;V::Bool(match text(p,&["Operation"],"Contains")?{"Starts With"|"STARTS_WITH"=>s.starts_with(q),"Ends With"|"ENDS_WITH"=>s.ends_with(q),"Contains"|"CONTAINS"=>s.contains(q),_=>return Err("unknown match mode")})}
        "FunctionNodeReplaceString"=>{let a=text(p,&["Find"],"")?;let z=text(p,&["Replace"],"")?;if a.is_empty(){V::Text(s.into())}else{let count=s.matches(a).count();if s.len().saturating_add(count.saturating_mul(z.len()))>2_000_000{return Err("replacement output budget")}V::Text(s.replace(a,z))}}
        "FunctionNodeStringToValue"=>{
            let length=text(p,&["Output"],"Value")?=="Length";
            match text(p,&["Data Type"],"FLOAT")?{
                "FLOAT"=>{let(x,n)=parse_float(s);if length{V::Int(n as i64)}else{V::Float(x as f64)}},
                "INT"=>{let(x,n)=parse_int(s,i(p,&["Base"],10)?);if length{V::Int(n as i64)}else{result_int(x)}},
                _=>return Err("invalid string-to-value type")
            }
        }
        "FunctionNodeValueToString"=>{
            match text(p,&["Data Type"],"FLOAT")?{
                "FLOAT"=>{let decimals=i(p,&["Decimals"],0)?.max(0)as usize;if decimals>1024{return Err("decimal budget")}V::Text(format!("{:.decimals$}",f(p,&["Value"],0.)?))},
                "INT"=>{let val=i(p,&["Value"],0)?;let base=i(p,&["Base"],10)?;if !(2..=36).contains(&base){return Ok(V::Text(String::new()))}
                    let pad=i(p,&["Padding"],0)?.max(0)as usize;if pad>1_000_000{return Err("padding budget")}
                    let mut n=val.unsigned_abs();let mut digits=vec![];loop{let d=n%base as u32;digits.push(char::from_digit(d,base as u32).unwrap());n/=base as u32;if n==0{break}}
                    let neg=val<0;let mut result=String::new();if neg{result.push('-')}
                    result.extend(std::iter::repeat_n('0',pad.saturating_sub(digits.len()+usize::from(neg))));result.extend(digits.into_iter().rev());V::Text(result)
                }
                _=>return Err("invalid value-to-string type")
            }
        }
        _=>return Err("unsupported string operation")
    })
}
pub(crate) fn route(id:&str,p:&P)->Option<V>{
    let out=match id{
        "FunctionNodeIntegerMath"=>integer(p),"FunctionNodeBooleanMath"=>boolean(p),"FunctionNodeBitMath"=>bit(p),"FunctionNodeFloatToInt"=>float_int(p),"FunctionNodeCompare"=>compare(p),
        "FunctionNodeRandomValue"=>random(p),"FunctionNodeHashValue"=>hash_value(p),
        "FunctionNodeStringLength"|"FunctionNodeReverseString"|"FunctionNodeTrimString"|"FunctionNodeSetStringCase"|"FunctionNodeSliceString"|"FunctionNodeFindInString"|"FunctionNodeMatchString"|"FunctionNodeReplaceString"|"FunctionNodeStringToValue"|"FunctionNodeValueToString"=>strings(id,p),
        _=>return None,
    };
    Some(out.unwrap_or_else(|e|V::InvalidInput(e.into())))
}
