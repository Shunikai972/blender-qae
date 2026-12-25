//! Bounded parser and evaluator for GNU gettext C-style Plural-Forms.
use crate::AetherError;
fn bad()->AetherError {AetherError::ParseError("Invalid or excessive Gettext plural expression".into())}

#[derive(Debug,Clone)]
enum Expr { N, Number(i64), Unary(&'static str,Box<Expr>), Binary(&'static str,Box<Expr>,Box<Expr>), If(Box<Expr>,Box<Expr>,Box<Expr>)}
impl Expr {
    fn eval(&self,n:i64,depth:usize)->Result<i64,AetherError>{
        if depth>256{return Err(bad())}
        let at=|e:&Expr|e.eval(n,depth+1);
        Ok(match self {
            Self::N=>n,Self::Number(v)=>*v,
            Self::Unary(op,x)=>{let x=at(x)?;match *op{"!"=>(x==0) as i64,"-"=>x.checked_neg().ok_or_else(bad)?,"+"=>x,_=>return Err(bad())}}
            Self::If(c,a,b)=>if at(c)?!=0{at(a)?}else{at(b)?},
            Self::Binary(op,a,b)=>{
                let a=at(a)?;
                if *op=="&&" {return Ok((a!=0 && at(b)?!=0) as i64)}
                if *op=="||" {return Ok((a!=0 || at(b)?!=0) as i64)}
                let b=at(b)?;
                match *op{
                    "+"=>a.checked_add(b).ok_or_else(bad)?,"-"=>a.checked_sub(b).ok_or_else(bad)?,
                    "*"=>a.checked_mul(b).ok_or_else(bad)?,"/"=>a.checked_div(b).ok_or_else(bad)?,"%"=>a.checked_rem(b).ok_or_else(bad)?,
                    "=="=>(a==b) as i64,"!="=>(a!=b) as i64,"<"=>(a<b) as i64,">"=>(a>b) as i64,
                    "<="=>(a<=b) as i64,">="=>(a>=b) as i64,_=>return Err(bad()),
                }
            }
        })
    }
}

struct Parser<'a>{s:&'a str,nodes:usize}
impl<'a> Parser<'a>{
    fn take(&mut self,word:&str)->bool{
        self.s=self.s.trim_start();
        if let Some(rest)=self.s.strip_prefix(word){self.s=rest;true}else{false}
    }
    fn node(&mut self,e:Expr)->Result<Expr,AetherError>{
        self.nodes+=1;if self.nodes>1024{Err(bad())}else{Ok(e)}
    }
    fn primary(&mut self,depth:usize)->Result<Expr,AetherError>{
        if depth>64{return Err(bad())}
        if self.take("("){
            let e=self.conditional(depth+1)?;
            if !self.take(")"){return Err(bad())}
            return Ok(e)
        }
        for op in ["!","+","-"] {
            if self.take(op) {
                let x=self.primary(depth+1)?;
                return self.node(Expr::Unary(op,Box::new(x)))
            }
        }
        if self.take("n"){return self.node(Expr::N)}
        let count=self.s.bytes().take_while(|c|c.is_ascii_digit()).count();
        if count==0{return Err(bad())}
        let n=self.s[..count].parse().map_err(|_|bad())?;
        self.s=&self.s[count..];
        self.node(Expr::Number(n))
    }
    fn binary(&mut self,level:usize,depth:usize)->Result<Expr,AetherError>{
        const OPS:&[&[&str]]=&[&["||"],&["&&"],&["==","!="],&["<=",">=","<",">"],&["+","-"],&["*","/","%"]];
        if level==OPS.len(){return self.primary(depth)}
        let mut a=self.binary(level+1,depth)?;
        while let Some(op)=OPS[level].iter().copied().find(|op|self.take(op)){
            let b=self.binary(level+1,depth)?;
            a=self.node(Expr::Binary(op,Box::new(a),Box::new(b)))?;
        }
        Ok(a)
    }
    fn conditional(&mut self,depth:usize)->Result<Expr,AetherError>{
        if depth>64{return Err(bad())}
        let c=self.binary(0,depth)?;
        if self.take("?"){
            let a=self.conditional(depth+1)?;
            if !self.take(":"){return Err(bad())}
            let b=self.conditional(depth+1)?;
            self.node(Expr::If(Box::new(c),Box::new(a),Box::new(b)))
        }else{Ok(c)}
    }
}

#[derive(Debug,Clone)]
pub struct PluralRule{count:usize,expr:Expr}
impl PluralRule{
    pub fn parse(count:usize,expression:&str)->Result<Self,AetherError>{
        if !(1..=64).contains(&count)||expression.len()>8192{return Err(bad())}
        let mut p=Parser{s:expression,nodes:0};
        let expr=p.conditional(0)?;
        if !p.s.trim().is_empty(){return Err(bad())}
        Ok(Self{count,expr})
    }
    pub fn from_header(header:&str)->Result<Self,AetherError>{
        let Some(line)=header.lines().find_map(|line|{
            let (k,v)=line.split_once(':')?;
            k.trim().eq_ignore_ascii_case("plural-forms").then_some(v)
        })else{return Self::parse(2,"n != 1")};
        let mut n=None;let mut expr=None;
        for token in line.split(';'){
            let token=token.trim();if token.is_empty(){continue}
            let (k,v)=token.split_once('=').ok_or_else(bad)?;
            match k.trim(){
                "nplurals" if n.is_none()=>n=Some(v.trim().parse::<usize>().map_err(|_|bad())?),
                "plural" if expr.is_none()=>expr=Some(v.trim()),
                _=>return Err(bad()),
            }
        }
        Self::parse(n.ok_or_else(bad)?,expr.ok_or_else(bad)?)
    }
    pub fn index(&self,n:u64)->Result<usize,AetherError>{
        let i=self.expr.eval(i64::try_from(n).map_err(|_|bad())?,0)?;
        if i<0||i as usize>=self.count{Err(bad())}else{Ok(i as usize)}
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn complex_forms_and_short_circuit(){
        let r=PluralRule::parse(3,"n%10==1 && n%100!=11 ? 0 : n%10>=2 && n%10<=4 && (n%100<10 || n%100>=20) ? 1 : 2").unwrap();
        assert_eq!([1,2,5,11,21,24,112].map(|n|r.index(n).unwrap()),[0,1,2,2,0,1,2]);
        assert_eq!(PluralRule::parse(2,"n==0 || 4/n>1").unwrap().index(0).unwrap(),1);
        assert!(PluralRule::parse(2,"n/0").unwrap().index(1).is_err());
        assert!(PluralRule::parse(2,"n?0").is_err());
        assert!(PluralRule::parse(2,&format!("{}0{}","(".repeat(500),")".repeat(500))).is_err());
    }
}
