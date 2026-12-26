//! Rigging/Object constraints (`CopyLocation`, `CopyRotation`, `CopyScale`, `LimitLocation`,
//! `Floor`, `TrackTo`) and safe recursive-descent arithmetic Driver evaluator (zero `eval`).

use aether_core::AetherError;
use aether_math::Transform;

#[path="codex_w2_track_to.rs"]
pub mod track_to;
#[path="codex_w2_copy_limits.rs"]
pub mod copy_limits;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConstraintSpec {
    CopyLocation { target_loc: [f64; 3], use_axis: [bool; 3], influence: f64 },
    CopyScale { target_scale: [f64; 3], use_axis: [bool; 3], influence: f64 },
    LimitLocation { min: [Option<f64>; 3], max: [Option<f64>; 3], influence: f64 },
    Floor { height_z: f64, offset: f64, influence: f64 },
    TrackTo { target_pos: [f64; 3], influence: f64 },
}

pub fn apply_constraint(mut tr: Transform, cst: &ConstraintSpec) -> Transform {
    match *cst {
        ConstraintSpec::CopyLocation { target_loc, use_axis, influence } => {
            let w = influence.clamp(0.0, 1.0);
            for i in 0..3 {
                if use_axis[i] {
                    tr.location[i] = tr.location[i] * (1.0 - w) + target_loc[i] * w;
                }
            }
        }
        ConstraintSpec::CopyScale { target_scale, use_axis, influence } => {
            let w = influence.clamp(0.0, 1.0);
            for i in 0..3 {
                if use_axis[i] {
                    tr.scale[i] = tr.scale[i] * (1.0 - w) + target_scale[i] * w;
                }
            }
        }
        ConstraintSpec::LimitLocation { min, max, influence } => {
            let w = influence.clamp(0.0, 1.0);
            for i in 0..3 {
                let mut v = tr.location[i];
                if let Some(lo) = min[i] { v = v.max(lo); }
                if let Some(hi) = max[i] { v = v.min(hi); }
                tr.location[i] = tr.location[i] * (1.0 - w) + v * w;
            }
        }
        ConstraintSpec::Floor { height_z, offset, influence } => {
            let w = influence.clamp(0.0, 1.0);
            let floor_z = height_z + offset;
            if tr.location[2] < floor_z {
                tr.location[2] = tr.location[2] * (1.0 - w) + floor_z * w;
            }
        }
        ConstraintSpec::TrackTo { target_pos, influence } => {
            let target=Transform{location:target_pos,..Transform::default()};
            // Blender Track To default is negative Z tracking, positive Y up.
            // Legacy infallible API leaves invalid inputs unchanged; explicit caller
            // should use track_to_transform for checked errors and arbitrary signed axes.
            if let Ok(sol)=track_to::track_to_transform(tr,target,track_to::TrackAxis{axis:2,negative:true},1,false,influence.clamp(0.,1.)){
                tr=sol;
            }
        }
    }
    tr
}

/// Safe Python-like driver expression evaluator modeled on Blender 5.2.2 LTS
/// `upstream/blender/source/blender/blenlib/intern/expr_pylike_eval.cc` (zero `eval`, zero `unsafe`).
/// Parses to an AST before evaluating lazily so untaken branches of ternary `a if cond else b`,
/// `and`/`or`, and chained comparisons never trigger division-by-zero, math domain errors, or
/// missing-variable lookups.
pub fn eval_driver_expr(expr: &str, vars: &BTreeMap<String, f64>) -> Result<f64, AetherError> {
    if expr.len() > 8192 {
        return Err(AetherError::InvalidInput("Driver expression exceeds 8192 bytes".into()));
    }
    let mut p = Parser {
        s: expr.as_bytes(),
        pos: 0,
        depth: 0,
    };
    let ast = p.parse_ternary()?;
    p.skip_ws();
    if p.pos != p.s.len() {
        return Err(AetherError::ParseError(format!("Trailing driver chars at {}", p.pos)));
    }
    let val = eval_ast(&ast, vars)?;
    if !val.is_finite() {
        return Err(AetherError::InvalidInput("Driver evaluated to non-finite value".into()));
    }
    Ok(val)
}

const MAX_DRIVER_DEPTH: usize = 64;

#[derive(Clone, Copy)]
enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    FloorDiv,
    Mod,
    Pow,
}

#[derive(Clone, Copy)]
enum CmpOp {
    Le,
    Ge,
    Eq,
    Ne,
    Lt,
    Gt,
}

enum Expr {
    Num(f64),
    Var(String),
    Neg(Box<Expr>),
    Not(Box<Expr>),
    Bin(BinOp, Box<Expr>, Box<Expr>),
    CmpChain(Vec<Expr>, Vec<CmpOp>),
    Or(Box<Expr>, Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Ternary {
        cond: Box<Expr>,
        then_e: Box<Expr>,
        else_e: Box<Expr>,
    },
    Call(String, Vec<Expr>),
}

fn eval_ast(node: &Expr, vars: &BTreeMap<String, f64>) -> Result<f64, AetherError> {
    match node {
        Expr::Num(v) => Ok(*v),
        Expr::Var(id) => vars
            .get(id)
            .copied()
            .ok_or_else(|| AetherError::NotFound(format!("Driver var '{id}'"))),
        Expr::Neg(inner) => Ok(-eval_ast(inner, vars)?),
        Expr::Not(inner) => Ok(if eval_ast(inner, vars)? == 0.0 { 1.0 } else { 0.0 }),
        Expr::Or(lhs, rhs) => {
            let lv = eval_ast(lhs, vars)?;
            if lv != 0.0 { Ok(lv) } else { eval_ast(rhs, vars) }
        }
        Expr::And(lhs, rhs) => {
            let lv = eval_ast(lhs, vars)?;
            if lv == 0.0 { Ok(lv) } else { eval_ast(rhs, vars) }
        }
        Expr::Ternary { cond, then_e, else_e } => {
            if eval_ast(cond, vars)? != 0.0 {
                eval_ast(then_e, vars)
            } else {
                eval_ast(else_e, vars)
            }
        }
        Expr::CmpChain(operands, ops) => {
            let mut prev = eval_ast(&operands[0], vars)?;
            for (op, rhs_expr) in ops.iter().zip(&operands[1..]) {
                let rhs = eval_ast(rhs_expr, vars)?;
                let ok = match op {
                    CmpOp::Le => prev <= rhs,
                    CmpOp::Ge => prev >= rhs,
                    CmpOp::Eq => prev == rhs,
                    CmpOp::Ne => prev != rhs,
                    CmpOp::Lt => prev < rhs,
                    CmpOp::Gt => prev > rhs,
                };
                if !ok {
                    return Ok(0.0);
                }
                prev = rhs;
            }
            Ok(1.0)
        }
        Expr::Bin(op, lhs, rhs) => {
            let l = eval_ast(lhs, vars)?;
            let r = eval_ast(rhs, vars)?;
            match op {
                BinOp::Add => Ok(l + r),
                BinOp::Sub => Ok(l - r),
                BinOp::Mul => Ok(l * r),
                BinOp::Div => {
                    if r.abs() < 1e-15 {
                        return Err(AetherError::InvalidInput("Driver division by zero".into()));
                    }
                    Ok(l / r)
                }
                BinOp::FloorDiv => {
                    if r.abs() < 1e-15 {
                        return Err(AetherError::InvalidInput("Driver division by zero".into()));
                    }
                    Ok((l / r).floor())
                }
                BinOp::Mod => {
                    if r.abs() < 1e-15 {
                        return Err(AetherError::InvalidInput("Driver modulo by zero".into()));
                    }
                    // Python float modulo keeps the sign of the divisor `r`.
                    let mut rem = l % r;
                    if rem != 0.0 && (rem < 0.0) != (r < 0.0) {
                        rem += r;
                    }
                    if rem == 0.0 {
                        rem = 0.0;
                    }
                    Ok(rem)
                }
                BinOp::Pow => {
                    let v = l.powf(r);
                    if !v.is_finite() {
                        return Err(AetherError::InvalidInput("Driver power non-finite".into()));
                    }
                    Ok(v)
                }
            }
        }
        Expr::Call(id, arg_exprs) => {
            let mut args = Vec::with_capacity(arg_exprs.len());
            for a in arg_exprs {
                args.push(eval_ast(a, vars)?);
            }
            eval_driver_fn(id, &args)
        }
    }
}

struct Parser<'a> {
    s: &'a [u8],
    pos: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn enter(&mut self) -> Result<(), AetherError> {
        self.depth += 1;
        if self.depth > MAX_DRIVER_DEPTH {
            return Err(AetherError::InvalidInput("Driver recursion depth exceeded".into()));
        }
        Ok(())
    }
    fn leave(&mut self) {
        self.depth -= 1;
    }
    fn skip_ws(&mut self) {
        while self.pos < self.s.len() && self.s[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.s.get(self.pos).copied()
    }
    fn eat_kw(&mut self, kw: &[u8]) -> bool {
        self.skip_ws();
        if self.s[self.pos..].starts_with(kw) {
            let after = self.pos + kw.len();
            if after == self.s.len() || !(self.s[after].is_ascii_alphanumeric() || self.s[after] == b'_') {
                self.pos = after;
                return true;
            }
        }
        false
    }
    fn eat_str(&mut self, tok: &[u8]) -> bool {
        self.skip_ws();
        if self.s[self.pos..].starts_with(tok) {
            self.pos += tok.len();
            true
        } else {
            false
        }
    }
    fn parse_ternary(&mut self) -> Result<Expr, AetherError> {
        self.enter()?;
        let t_expr = self.parse_or()?;
        let out = if self.eat_kw(b"if") {
            let cond = self.parse_or()?;
            if !self.eat_kw(b"else") {
                self.leave();
                return Err(AetherError::ParseError("Missing 'else' in ternary driver".into()));
            }
            let f_expr = self.parse_ternary()?;
            Expr::Ternary {
                cond: Box::new(cond),
                then_e: Box::new(t_expr),
                else_e: Box::new(f_expr),
            }
        } else {
            t_expr
        };
        self.leave();
        Ok(out)
    }
    fn parse_or(&mut self) -> Result<Expr, AetherError> {
        let mut lhs = self.parse_and()?;
        while self.eat_kw(b"or") {
            let rhs = self.parse_and()?;
            lhs = Expr::Or(Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }
    fn parse_and(&mut self) -> Result<Expr, AetherError> {
        let mut lhs = self.parse_not()?;
        while self.eat_kw(b"and") {
            let rhs = self.parse_not()?;
            lhs = Expr::And(Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }
    fn parse_not(&mut self) -> Result<Expr, AetherError> {
        if self.eat_kw(b"not") {
            self.enter()?;
            let v = self.parse_not()?;
            self.leave();
            return Ok(Expr::Not(Box::new(v)));
        }
        self.parse_cmp()
    }
    fn parse_cmp(&mut self) -> Result<Expr, AetherError> {
        let first = self.parse_expr()?;
        let mut operands = Vec::new();
        let mut ops = Vec::new();
        loop {
            let op = if self.eat_str(b"<=") {
                Some(CmpOp::Le)
            } else if self.eat_str(b">=") {
                Some(CmpOp::Ge)
            } else if self.eat_str(b"==") {
                Some(CmpOp::Eq)
            } else if self.eat_str(b"!=") {
                Some(CmpOp::Ne)
            } else if self.eat_str(b"<") {
                Some(CmpOp::Lt)
            } else if self.eat_str(b">") {
                Some(CmpOp::Gt)
            } else {
                None
            };
            let Some(op) = op else {
                break;
            };
            operands.push(self.parse_expr()?);
            ops.push(op);
        }
        if ops.is_empty() {
            Ok(first)
        } else {
            let mut all = Vec::with_capacity(operands.len() + 1);
            all.push(first);
            all.extend(operands);
            Ok(Expr::CmpChain(all, ops))
        }
    }
    fn parse_expr(&mut self) -> Result<Expr, AetherError> {
        let mut lhs = self.parse_term()?;
        while let Some(c) = self.peek() {
            if c == b'+' {
                self.pos += 1;
                let r = self.parse_term()?;
                lhs = Expr::Bin(BinOp::Add, Box::new(lhs), Box::new(r));
            } else if c == b'-' {
                self.pos += 1;
                let r = self.parse_term()?;
                lhs = Expr::Bin(BinOp::Sub, Box::new(lhs), Box::new(r));
            } else {
                break;
            }
        }
        Ok(lhs)
    }
    fn parse_term(&mut self) -> Result<Expr, AetherError> {
        let mut lhs = self.parse_unary()?;
        loop {
            self.skip_ws();
            if self.s[self.pos..].starts_with(b"**") {
                break;
            } else if self.eat_str(b"//") {
                let r = self.parse_unary()?;
                lhs = Expr::Bin(BinOp::FloorDiv, Box::new(lhs), Box::new(r));
            } else if self.eat_str(b"*") {
                let r = self.parse_unary()?;
                lhs = Expr::Bin(BinOp::Mul, Box::new(lhs), Box::new(r));
            } else if self.eat_str(b"/") {
                let r = self.parse_unary()?;
                lhs = Expr::Bin(BinOp::Div, Box::new(lhs), Box::new(r));
            } else if self.eat_str(b"%") {
                let r = self.parse_unary()?;
                lhs = Expr::Bin(BinOp::Mod, Box::new(lhs), Box::new(r));
            } else {
                break;
            }
        }
        Ok(lhs)
    }
    fn parse_unary(&mut self) -> Result<Expr, AetherError> {
        self.enter()?;
        let out = match self.peek() {
            Some(b'-') => {
                self.pos += 1;
                Expr::Neg(Box::new(self.parse_unary()?))
            }
            Some(b'+') => {
                self.pos += 1;
                self.parse_unary()?
            }
            _ => self.parse_power()?,
        };
        self.leave();
        Ok(out)
    }
    fn parse_power(&mut self) -> Result<Expr, AetherError> {
        let base = self.parse_primary()?;
        if self.eat_str(b"**") {
            let exp = self.parse_unary()?;
            Ok(Expr::Bin(BinOp::Pow, Box::new(base), Box::new(exp)))
        } else {
            Ok(base)
        }
    }
    fn parse_args(&mut self) -> Result<Vec<Expr>, AetherError> {
        let mut args = Vec::new();
        if self.peek() == Some(b')') {
            self.pos += 1;
            return Ok(args);
        }
        loop {
            args.push(self.parse_ternary()?);
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b')') => {
                    self.pos += 1;
                    break;
                }
                other => {
                    return Err(AetherError::ParseError(format!(
                        "Expected ',' or ')' in driver call, got {other:?}"
                    )));
                }
            }
        }
        Ok(args)
    }
    fn parse_primary(&mut self) -> Result<Expr, AetherError> {
        match self.peek() {
            Some(b'(') => {
                self.pos += 1;
                let v = self.parse_ternary()?;
                if self.peek() != Some(b')') {
                    return Err(AetherError::ParseError("Missing ')' in driver".into()));
                }
                self.pos += 1;
                Ok(v)
            }
            Some(c) if c.is_ascii_digit() || c == b'.' => {
                let st = self.pos;
                while self.pos < self.s.len()
                    && (self.s[self.pos].is_ascii_digit() || self.s[self.pos] == b'.')
                {
                    self.pos += 1;
                }
                if self.pos < self.s.len()
                    && (self.s[self.pos] == b'e' || self.s[self.pos] == b'E')
                {
                    self.pos += 1;
                    if self.pos < self.s.len()
                        && (self.s[self.pos] == b'+' || self.s[self.pos] == b'-')
                    {
                        self.pos += 1;
                    }
                    while self.pos < self.s.len() && self.s[self.pos].is_ascii_digit() {
                        self.pos += 1;
                    }
                }
                let txt = std::str::from_utf8(&self.s[st..self.pos]).unwrap_or("0");
                let v = txt
                    .parse::<f64>()
                    .map_err(|_| AetherError::ParseError(format!("Bad number '{txt}'")))?;
                if !v.is_finite() {
                    return Err(AetherError::InvalidInput(format!("Driver literal non-finite '{txt}'")));
                }
                Ok(Expr::Num(v))
            }
            Some(c) if c.is_ascii_alphabetic() || c == b'_' => {
                let st = self.pos;
                while self.pos < self.s.len()
                    && (self.s[self.pos].is_ascii_alphanumeric() || self.s[self.pos] == b'_')
                {
                    self.pos += 1;
                }
                let id = std::str::from_utf8(&self.s[st..self.pos]).unwrap_or("");
                if self.peek() == Some(b'(') {
                    self.pos += 1;
                    let args = self.parse_args()?;
                    Ok(Expr::Call(id.to_string(), args))
                } else {
                    match id {
                        "pi" => Ok(Expr::Num(std::f64::consts::PI)),
                        "e" => Ok(Expr::Num(std::f64::consts::E)),
                        "tau" => Ok(Expr::Num(std::f64::consts::TAU)),
                        "True" => Ok(Expr::Num(1.0)),
                        "False" => Ok(Expr::Num(0.0)),
                        _ => Ok(Expr::Var(id.to_string())),
                    }
                }
            }
            other => Err(AetherError::ParseError(format!(
                "Unexpected token {other:?} in driver"
            ))),
        }
    }
}

fn eval_driver_fn(id: &str, args: &[f64]) -> Result<f64, AetherError> {
    let need = |n: usize| -> Result<(), AetherError> {
        if args.len() != n {
            Err(AetherError::InvalidInput(format!(
                "Driver fn '{id}' expects {n} args, got {}",
                args.len()
            )))
        } else {
            Ok(())
        }
    };
    match id {
        "min" if !args.is_empty() => Ok(args.iter().copied().fold(f64::INFINITY, f64::min)),
        "max" if !args.is_empty() => Ok(args.iter().copied().fold(f64::NEG_INFINITY, f64::max)),
        "sin" => { need(1)?; Ok(args[0].sin()) }
        "cos" => { need(1)?; Ok(args[0].cos()) }
        "tan" => { need(1)?; Ok(args[0].tan()) }
        "asin" => { need(1)?; Ok(args[0].asin()) }
        "acos" => { need(1)?; Ok(args[0].acos()) }
        "atan" => { need(1)?; Ok(args[0].atan()) }
        "atan2" => { need(2)?; Ok(args[0].atan2(args[1])) }
        "abs" | "fabs" => { need(1)?; Ok(args[0].abs()) }
        "floor" => { need(1)?; Ok(args[0].floor()) }
        "ceil" => { need(1)?; Ok(args[0].ceil()) }
        "trunc" | "int" => { need(1)?; Ok(args[0].trunc()) }
        "round" => { need(1)?; Ok(args[0].round_ties_even()) }
        "sqrt" => {
            need(1)?;
            if args[0] < 0.0 {
                return Err(AetherError::InvalidInput("Driver sqrt negative".into()));
            }
            Ok(args[0].sqrt())
        }
        "exp" => { need(1)?; Ok(args[0].exp()) }
        "log" => match args.len() {
            1 => {
                if args[0] <= 0.0 {
                    return Err(AetherError::InvalidInput("Driver log non-positive".into()));
                }
                Ok(args[0].ln())
            }
            2 => {
                if args[0] <= 0.0 || args[1] <= 0.0 || (args[1] - 1.0).abs() < 1e-15 {
                    return Err(AetherError::InvalidInput("Driver log invalid domain".into()));
                }
                Ok(args[0].log(args[1]))
            }
            _ => Err(AetherError::InvalidInput("Driver fn 'log' expects 1 or 2 args".into())),
        },
        "pow" => { need(2)?; Ok(args[0].powf(args[1])) }
        "fmod" => {
            need(2)?;
            if args[1].abs() < 1e-15 {
                return Err(AetherError::InvalidInput("Driver fmod by zero".into()));
            }
            Ok(args[0] % args[1])
        }
        "radians" => { need(1)?; Ok(args[0].to_radians()) }
        "degrees" => { need(1)?; Ok(args[0].to_degrees()) }
        "clamp" => match args.len() {
            1 => Ok(args[0].clamp(0.0, 1.0)),
            3 => Ok(args[0].clamp(args[1], args[2])),
            _ => Err(AetherError::InvalidInput("Driver fn 'clamp' expects 1 or 3 args".into())),
        },
        "lerp" => { need(3)?; Ok(args[0] + (args[1] - args[0]) * args[2]) }
        "smoothstep" => {
            need(3)?;
            let denom = args[1] - args[0];
            if denom.abs() < 1e-15 {
                return Ok(if args[2] < args[0] { 0.0 } else { 1.0 });
            }
            let t = ((args[2] - args[0]) / denom).clamp(0.0, 1.0);
            Ok(t * t * (3.0 - 2.0 * t))
        }
        _ => Err(AetherError::ParseError(format!("Unknown driver fn '{id}'"))),
    }
}

#[cfg(test)]
mod driver_tests {
    use super::*;

    #[test]
    fn blender_simple_driver_expressions() {
        let mut vars = BTreeMap::new();
        vars.insert("x".into(), 0.5);
        vars.insert("y".into(), 2.0);
        assert!((eval_driver_expr("sin(pi * x) + clamp(y, 0, 1)", &vars).unwrap() - 2.0).abs() < 1e-12);
        assert_eq!(eval_driver_expr("10 if 0 < x < 1 and y == 2 else 0 / 0", &vars).unwrap(), 10.0);
        assert_eq!(eval_driver_expr("0 if x > 1 else min(3, 1.5, 2)", &vars).unwrap(), 1.5);
        assert!((eval_driver_expr("2 ** 3 ** 2", &vars).unwrap() - 512.0).abs() < 1e-12);
        assert!((eval_driver_expr("log(8, 2) + degrees(radians(45))", &vars).unwrap() - 48.0).abs() < 1e-12);
        assert!((eval_driver_expr("1e-2 + 2.5E+1", &vars).unwrap() - 25.01).abs() < 1e-12);
        assert!(eval_driver_expr("__import__('os').system('echo hi')", &vars).is_err());
    }
}
