// SPDX-FileCopyrightText: 2011-2022 Blender Foundation
// SPDX-License-Identifier: Apache-2.0
//! Pure-Rust LM-63 `.ies` photometric profile parser & evaluator matching Blender 5.2.2 LTS Cycles
//! (`upstream/blender/intern/cycles/util/ies.cpp`, `kernel/util/ies.h`, `kernel/svm/ies.h`).

use std::f32::consts::{PI, TAU};

/// Candela (`lm/sr`) -> Cycles radiometric `W` (`4 * PI / 177.83`, D65 luminous efficacy).
const CD_TO_WATT: f64 = 0.070_665_076_839_4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IesType {
    TypeC = 1,
    TypeB = 2,
    TypeA = 3,
}

#[derive(Debug, Clone)]
pub struct IesProfile {
    pub ies_type: IesType,
    /// Sorted horizontal angles in radians.
    pub h_angles: Vec<f32>,
    /// Sorted vertical angles in radians.
    pub v_angles: Vec<f32>,
    /// Row-major `intensity[h * v_angles.len() + v]` scaled by `CD_TO_WATT`.
    pub intensity: Vec<f32>,
}

struct TextCursor<'a> {
    tokens: &'a [&'a str],
    pos: usize,
}

impl<'a> TextCursor<'a> {
    fn next_f64(&mut self) -> Result<f64, String> {
        let tok = *self.tokens.get(self.pos).ok_or_else(|| "Unexpected EOF in IES data".to_string())?;
        self.pos += 1;
        tok.parse::<f64>().map_err(|_| "Invalid float in IES data".to_string())
    }
    fn next_i64(&mut self) -> Result<i64, String> {
        let tok = *self.tokens.get(self.pos).ok_or_else(|| "Unexpected EOF in IES data".to_string())?;
        self.pos += 1;
        tok.parse::<i64>().map_err(|_| "Invalid integer in IES data".to_string())
    }
}

#[inline]
fn angle_close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

#[inline]
fn cubic_interp(v0: f32, v1: f32, v2: f32, v3: f32, x: f32) -> f32 {
    // Exact Cycles `cubic_interp` Catmull-Rom polynomial (`util/math_base.h`).
    (((-0.5 * v0 + 1.5 * v1 - 1.5 * v2 + 0.5 * v3) * x
        + (v0 - 2.5 * v1 + 2.0 * v2 - 0.5 * v3))
        * x
        + (-0.5 * v0 + 0.5 * v2))
        * x
        + v1
}

impl IesProfile {
    /// Parses an LM-63 `.ies` text file identically to Cycles `IESFile::load`.
    pub fn parse(ies_text: &str) -> Result<Self, String> {
        if ies_text.is_empty() {
            return Err("Empty IES profile".into());
        }
        let cleaned = ies_text.replace(',', " ");
        let tilt_pos = cleaned
            .find("\nTILT=")
            .ok_or_else(|| "Missing TILT= line in IES profile".to_string())?;
        let after_tilt = &cleaned[tilt_pos..];
        let body = if let Some(rest) = after_tilt.strip_prefix("\nTILT=INCLUDE") {
            let toks: Vec<&str> = rest.split_whitespace().collect();
            let mut cur = TextCursor { tokens: &toks, pos: 0 };
            let _geom = cur.next_f64()?;
            let num_tilt = cur.next_i64()?;
            if !(0..=1024).contains(&num_tilt) {
                return Err("Invalid IES tilt count".into());
            }
            for _ in 0..(2 * num_tilt) {
                let _ = cur.next_f64()?;
            }
            return Self::parse_numbers(&toks[cur.pos..]);
        } else {
            let nl = after_tilt[1..]
                .find('\n')
                .ok_or_else(|| "Missing IES header after TILT=".to_string())?;
            &after_tilt[nl + 2..]
        };
        let toks: Vec<&str> = body.split_whitespace().collect();
        Self::parse_numbers(&toks)
    }

    fn parse_numbers(toks: &[&str]) -> Result<Self, String> {
        let mut cur = TextCursor { tokens: toks, pos: 0 };
        let _num_lamps = cur.next_i64()?;
        let _lumens = cur.next_f64()?;
        let mut factor = cur.next_f64()?;
        let v_num = cur.next_i64()?;
        let h_num = cur.next_i64()?;
        let ptype = cur.next_i64()?;
        let ies_type = match ptype {
            1 => IesType::TypeC,
            2 => IesType::TypeB,
            3 => IesType::TypeA,
            _ => return Err(format!("Unsupported IES photometric type {ptype}")),
        };
        if v_num <= 0 || h_num <= 0 || v_num > 4096 || h_num > 4096 {
            return Err("Invalid IES angle table dimensions".into());
        }
        let v_num = v_num as usize;
        let h_num = h_num as usize;
        let _units = cur.next_i64()?;
        let _w = cur.next_f64()?;
        let _l = cur.next_f64()?;
        let _h = cur.next_f64()?;
        factor *= cur.next_f64()?; // ballast factor
        factor *= cur.next_f64()?; // ballast-lamp photometric factor
        let _watts = cur.next_f64()?;
        factor *= CD_TO_WATT;

        let mut v_angles = Vec::with_capacity(v_num);
        for _ in 0..v_num {
            v_angles.push(cur.next_f64()? as f32);
        }
        let mut h_angles = Vec::with_capacity(h_num);
        for _ in 0..h_num {
            h_angles.push(cur.next_f64()? as f32);
        }
        let mut rows: Vec<Vec<f32>> = Vec::with_capacity(h_num);
        for _ in 0..h_num {
            let mut row = Vec::with_capacity(v_num);
            for _ in 0..v_num {
                row.push((factor * cur.next_f64()?) as f32);
            }
            rows.push(row);
        }

        match ies_type {
            IesType::TypeA => Self::process_type_a(&mut h_angles, &mut v_angles, &mut rows),
            IesType::TypeB => Self::process_type_b(&mut h_angles, &mut v_angles, &mut rows),
            IesType::TypeC => Self::process_type_c(&mut h_angles, &mut rows),
        }

        for a in &mut v_angles {
            *a *= PI / 180.0;
        }
        for a in &mut h_angles {
            *a *= PI / 180.0;
        }
        let vn = v_angles.len();
        let mut intensity = Vec::with_capacity(h_angles.len() * vn);
        for row in rows {
            intensity.extend(row);
        }
        Ok(Self { ies_type, h_angles, v_angles, intensity })
    }

    fn process_type_a(h_angles: &mut Vec<f32>, v_angles: &mut [f32], rows: &mut Vec<Vec<f32>>) {
        for v in v_angles.iter_mut() {
            *v += 90.0;
        }
        let mut new_h = Vec::with_capacity(h_angles.len() * 2);
        let mut new_r = Vec::with_capacity(rows.len() * 2);
        for i in (0..h_angles.len()).rev() {
            new_h.push(180.0 - h_angles[i]);
            new_r.push(rows[i].clone());
        }
        if angle_close(h_angles[0], 0.0) {
            for i in 1..h_angles.len() {
                new_h.push(180.0 + h_angles[i]);
                new_r.push(rows[i].clone());
            }
        }
        *h_angles = new_h;
        *rows = new_r;
    }

    fn process_type_b(h_angles: &mut Vec<f32>, v_angles: &mut Vec<f32>, rows: &mut Vec<Vec<f32>>) {
        let mut tr = vec![Vec::with_capacity(h_angles.len()); v_angles.len()];
        for row in rows.iter() {
            for (vi, &val) in row.iter().enumerate() {
                tr[vi].push(val);
            }
        }
        *rows = tr;
        std::mem::swap(h_angles, v_angles);
        if angle_close(h_angles[0], 0.0) {
            let hn = h_angles.len();
            let mut nh = Vec::with_capacity(2 * hn - 1);
            let mut nr = Vec::with_capacity(2 * hn - 1);
            for i in (1..hn).rev() {
                nh.push(90.0 - h_angles[i]);
                nr.push(rows[i].clone());
            }
            for i in 0..hn {
                nh.push(90.0 + h_angles[i]);
                nr.push(rows[i].clone());
            }
            *h_angles = nh;
            *rows = nr;
        } else {
            for h in h_angles.iter_mut() {
                *h += 90.0;
            }
        }
        if angle_close(v_angles[0], 0.0) {
            let vn = v_angles.len();
            let mut nv = Vec::with_capacity(2 * vn - 1);
            for i in (1..vn).rev() {
                nv.push(90.0 - v_angles[i]);
            }
            for i in 0..vn {
                nv.push(90.0 + v_angles[i]);
            }
            for row in rows.iter_mut() {
                let mut nr = Vec::with_capacity(2 * vn - 1);
                for j in (1..vn).rev() {
                    nr.push(row[j]);
                }
                nr.extend_from_slice(row);
                *row = nr;
            }
            *v_angles = nv;
        } else {
            for v in v_angles.iter_mut() {
                *v += 90.0;
            }
        }
    }

    fn process_type_c(h_angles: &mut Vec<f32>, rows: &mut Vec<Vec<f32>>) {
        if angle_close(h_angles[0], 90.0) {
            for h in h_angles.iter_mut() {
                *h -= 90.0;
            }
        }
        if h_angles.len() == 1 {
            h_angles[0] = 0.0;
            h_angles.push(360.0);
            rows.push(rows[0].clone());
        }
        if angle_close(*h_angles.last().unwrap(), 90.0) {
            let hn = h_angles.len();
            for i in (0..(hn - 1)).rev() {
                h_angles.push(180.0 - h_angles[i]);
                rows.push(rows[i].clone());
            }
        }
        if angle_close(*h_angles.last().unwrap(), 180.0) {
            let hn = h_angles.len();
            for i in (0..(hn - 1)).rev() {
                h_angles.push(360.0 - h_angles[i]);
                rows.push(rows[i].clone());
            }
        }
        if angle_close(h_angles[0], 0.0) && !angle_close(*h_angles.last().unwrap(), 360.0) {
            let hn = h_angles.len();
            if hn >= 2 {
                let last_step = h_angles[hn - 1] - h_angles[hn - 2];
                let first_step = h_angles[1] - h_angles[0];
                let gap_step = 360.0 - h_angles[hn - 1];
                if angle_close(last_step, gap_step) || angle_close(first_step, gap_step) {
                    h_angles.push(360.0);
                    rows.push(rows[0].clone());
                }
            }
        }
    }

    /// Evaluates the exact packed table layout expected by Cycles `kernel_ies_interp`
    /// (`[h_num_bits, v_num_bits, h_angles..., v_angles..., intensity...]`).
    pub fn pack_words(&self) -> Vec<u32> {
        let mut out = Vec::with_capacity(2 + self.h_angles.len() + self.v_angles.len() + self.intensity.len());
        out.push(self.h_angles.len() as u32);
        out.push(self.v_angles.len() as u32);
        for &h in &self.h_angles {
            out.push(h.to_bits());
        }
        for &v in &self.v_angles {
            out.push(v.to_bits());
        }
        for &val in &self.intensity {
            out.push(val.to_bits());
        }
        out
    }

    /// Packs the IES profile as raw IEEE-754 little-endian bytes for zero-extra-binding upload
    /// inside `GpuTexture { width: packed_len, height: 1, rgba8 }`.
    pub fn pack_as_rgba8_bytes(&self) -> (u32, u32, Vec<u8>) {
        let words = self.pack_words();
        let mut bytes = Vec::with_capacity(words.len() * 4);
        for w in &words {
            bytes.extend_from_slice(&w.to_le_bytes());
        }
        (words.len() as u32, 1, bytes)
    }

    fn interp_vertical(&self, wrap_vlow: bool, wrap_vhigh: bool, v: usize, v_frac: f32, h: usize) -> f32 {
        let vn = self.v_angles.len();
        let row = &self.intensity[h * vn..(h + 1) * vn];
        let b = row[v];
        let c = row[v + 1];
        let a = if v > 0 { row[v - 1] } else if wrap_vlow { row[1] } else { b };
        let d = if v + 2 < vn { row[v + 2] } else if wrap_vhigh { row[vn - 2] } else { c };
        cubic_interp(a, b, c, d, v_frac)
    }

    /// Evaluates Cycles `svm_node_ies` (`kernel/svm/ies.h:14-31`, `kernel/util/ies.h:58-143`).
    pub fn eval_dir(&self, dir: [f32; 3]) -> f32 {
        let l = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
        if l <= 1e-8 || self.h_angles.len() < 2 || self.v_angles.len() < 2 {
            return 0.0;
        }
        let vx = dir[0] / l;
        let vy = dir[1] / l;
        let vz = dir[2] / l;
        let v_angle = (-vz).clamp(-1.0, 1.0).acos();
        let h_angle = vx.atan2(vy) + PI;
        let hn = self.h_angles.len();
        let vn = self.v_angles.len();
        let v_low = self.v_angles[0];
        let v_high = self.v_angles[vn - 1];
        let h_low = self.h_angles[0];
        let h_high = self.h_angles[hn - 1];
        if v_angle < v_low || v_angle >= v_high || h_angle < h_low || h_angle >= h_high {
            return 0.0;
        }
        let wrap_h = h_low < 1e-7 && h_high > TAU - 1e-7;
        let wrap_vlow = v_low < 1e-7;
        let wrap_vhigh = v_high > PI - 1e-7;
        let mut h_i = 0usize;
        while h_i + 1 < hn - 1 && self.h_angles[h_i + 1] < h_angle {
            h_i += 1;
        }
        let mut v_i = 0usize;
        while v_i + 1 < vn - 1 && self.v_angles[v_i + 1] < v_angle {
            v_i += 1;
        }
        let h_frac = (h_angle - self.h_angles[h_i]) / (self.h_angles[h_i + 1] - self.h_angles[h_i]).max(1e-12);
        let v_frac = (v_angle - self.v_angles[v_i]) / (self.v_angles[v_i + 1] - self.v_angles[v_i]).max(1e-12);
        let b = self.interp_vertical(wrap_vlow, wrap_vhigh, v_i, v_frac, h_i);
        let c = self.interp_vertical(wrap_vlow, wrap_vhigh, v_i, v_frac, h_i + 1);
        let a = if h_i > 0 {
            self.interp_vertical(wrap_vlow, wrap_vhigh, v_i, v_frac, h_i - 1)
        } else if wrap_h {
            self.interp_vertical(wrap_vlow, wrap_vhigh, v_i, v_frac, hn - 2)
        } else {
            b
        };
        let d = if h_i + 2 < hn {
            self.interp_vertical(wrap_vlow, wrap_vhigh, v_i, v_frac, h_i + 2)
        } else if wrap_h {
            self.interp_vertical(wrap_vlow, wrap_vhigh, v_i, v_frac, 1)
        } else {
            b
        };
        cubic_interp(a, b, c, d, h_frac).max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ies_type_c_parse_pack_eval() {
        let sample = "IESNA:LM-63-2002\n[TEST] Asymmetric\nTILT=NONE\n1 1000 1.0 5 3 1 2 0 0 0\n1.0 1.0 10\n0 30 60 90 180\n0 90 180\n100 80 40 10 0\n120 90 30 5 0\n60 40 15 2 0\n";
        let prof = IesProfile::parse(sample).unwrap();
        assert_eq!(prof.ies_type, IesType::TypeC);
        assert_eq!(prof.h_angles.len(), 5); // 0, 90, 180, 270, 360 mirrored
        // At dir=(0,0,-1), atan2(0,0)+PI = PI (180 deg) selects row h=180 -> 60.0 candela.
        let down = prof.eval_dir([0.0, 0.0, -1.0]);
        assert!((down - (60.0 * CD_TO_WATT as f32)).abs() < 1e-3, "got {down}");
        let (w, h, bytes) = prof.pack_as_rgba8_bytes();
        assert_eq!(h, 1);
        assert_eq!(bytes.len(), (w as usize) * 4);
    }
}
