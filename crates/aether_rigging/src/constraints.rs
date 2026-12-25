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

/// Safe arithmetic driver expression evaluator (`+`, `-`, `*`, `/`, `(`, `)`, `sin`, `cos`, variables).
pub fn eval_driver_expr(expr: &str, vars: &BTreeMap<String, f64>) -> Result<f64, AetherError> {
    let mut p = Parser { s: expr.as_bytes(), pos: 0, vars };
    let val = p.parse_expr()?;
    p.skip_ws();
    if p.pos != p.s.len() {
        return Err(AetherError::ParseError(format!("Trailing driver chars at {}", p.pos)));
    }
    Ok(val)
}

struct Parser<'a> {
    s: &'a [u8],
    pos: usize,
    vars: &'a BTreeMap<String, f64>,
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) { while self.pos < self.s.len() && self.s[self.pos].is_ascii_whitespace() { self.pos += 1; } }
    fn peek(&mut self) -> Option<u8> { self.skip_ws(); self.s.get(self.pos).copied() }
    fn parse_expr(&mut self) -> Result<f64, AetherError> {
        let mut lhs = self.parse_term()?;
        while let Some(c) = self.peek() {
            if c == b'+' { self.pos += 1; lhs += self.parse_term()?; }
            else if c == b'-' { self.pos += 1; lhs -= self.parse_term()?; }
            else { break; }
        }
        Ok(lhs)
    }
    fn parse_term(&mut self) -> Result<f64, AetherError> {
        let mut lhs = self.parse_factor()?;
        while let Some(c) = self.peek() {
            if c == b'*' { self.pos += 1; lhs *= self.parse_factor()?; }
            else if c == b'/' {
                self.pos += 1;
                let r = self.parse_factor()?;
                if r.abs() < 1e-15 { return Err(AetherError::InvalidInput("Driver division by zero".into())); }
                lhs /= r;
            } else { break; }
        }
        Ok(lhs)
    }
    fn parse_factor(&mut self) -> Result<f64, AetherError> {
        match self.peek() {
            Some(b'-') => { self.pos += 1; Ok(-self.parse_factor()?) }
            Some(b'+') => { self.pos += 1; self.parse_factor() }
            Some(b'(') => {
                self.pos += 1;
                let v = self.parse_expr()?;
                if self.peek() != Some(b')') { return Err(AetherError::ParseError("Missing ')' in driver".into())); }
                self.pos += 1;
                Ok(v)
            }
            Some(c) if c.is_ascii_digit() || c == b'.' => {
                let st = self.pos;
                while self.pos < self.s.len() && (self.s[self.pos].is_ascii_digit() || self.s[self.pos] == b'.') { self.pos += 1; }
                let txt = std::str::from_utf8(&self.s[st..self.pos]).unwrap_or("0");
                txt.parse::<f64>().map_err(|_| AetherError::ParseError(format!("Bad number '{txt}'")))
            }
            Some(c) if c.is_ascii_alphabetic() || c == b'_' => {
                let st = self.pos;
                while self.pos < self.s.len() && (self.s[self.pos].is_ascii_alphanumeric() || self.s[self.pos] == b'_') { self.pos += 1; }
                let id = std::str::from_utf8(&self.s[st..self.pos]).unwrap_or("");
                if self.peek() == Some(b'(') {
                    self.pos += 1;
                    let arg = self.parse_expr()?;
                    if self.peek() != Some(b')') { return Err(AetherError::ParseError("Missing ')' after fn".into())); }
                    self.pos += 1;
                    match id {
                        "sin" => Ok(arg.sin()),
                        "cos" => Ok(arg.cos()),
                        "abs" => Ok(arg.abs()),
                        "sqrt" => Ok(arg.max(0.0).sqrt()),
                        _ => Err(AetherError::ParseError(format!("Unknown driver fn '{id}'"))),
                    }
                } else {
                    self.vars.get(id).copied().ok_or_else(|| AetherError::NotFound(format!("Driver var '{id}'")))
                }
            }
            other => Err(AetherError::ParseError(format!("Unexpected token {other:?} in driver"))),
        }
    }
}
