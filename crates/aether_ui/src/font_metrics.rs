//! Pure-Rust TrueType/OpenType metrics parser (`head`/`hhea`/`hmtx`) & line layout (`source/blender/blenfont`).
use aether_core::AetherError;

#[derive(Debug, Clone)]
pub struct FontMetrics {
    pub units_per_em: u16,
    pub ascender: i16,
    pub descender: i16,
    pub line_gap: i16,
    pub advances: Vec<u16>,
}

impl FontMetrics {
    /// Parse minimal SFNT `head`, `hhea`, and `hmtx` metrics from raw TTF/OTF bytes.
    pub fn parse_sfnt(bytes: &[u8]) -> Result<Self, AetherError> {
        let bad = || AetherError::ParseError("Invalid SFNT font binary".into());
        if bytes.len() < 12 {
            return Err(bad());
        }
        let num_tables = u16::from_be_bytes([bytes[4], bytes[5]]) as usize;
        let find = |tag: &[u8; 4]| -> Option<&[u8]> {
            for i in 0..num_tables {
                let off = 12 + i * 16;
                if off + 16 > bytes.len() { return None; }
                if &bytes[off..off + 4] == tag {
                    let t_off = u32::from_be_bytes(bytes[off + 8..off + 12].try_into().ok()?) as usize;
                    let t_len = u32::from_be_bytes(bytes[off + 12..off + 16].try_into().ok()?) as usize;
                    return bytes.get(t_off..t_off.checked_add(t_len)?);
                }
            }
            None
        };
        let head = find(b"head").ok_or_else(bad)?;
        let hhea = find(b"hhea").ok_or_else(bad)?;
        let hmtx = find(b"hmtx").ok_or_else(bad)?;
        if head.len() < 20 || hhea.len() < 36 {
            return Err(bad());
        }
        let units_per_em = u16::from_be_bytes([head[18], head[19]]);
        let ascender = i16::from_be_bytes([hhea[4], hhea[5]]);
        let descender = i16::from_be_bytes([hhea[6], hhea[7]]);
        let line_gap = i16::from_be_bytes([hhea[8], hhea[9]]);
        let n_h = u16::from_be_bytes([hhea[34], hhea[35]]) as usize;
        if units_per_em == 0 || hmtx.len() < n_h * 4 {
            return Err(bad());
        }
        let advances = (0..n_h).map(|i| u16::from_be_bytes([hmtx[i * 4], hmtx[i * 4 + 1]])).collect();
        Ok(Self { units_per_em, ascender, descender, line_gap, advances })
    }

    pub fn line_height_px(&self, font_size_px: f32) -> f32 {
        let em = (self.ascender as i32 - self.descender as i32 + self.line_gap as i32) as f32;
        em * font_size_px / self.units_per_em as f32
    }
}

/// Greedy word-wrapping layout using fixed-width/monospace fallback metrics.
pub fn wrap_lines(text: &str, max_cols: usize) -> Vec<String> {
    let lim = max_cols.max(1);
    let mut out = Vec::new();
    for para in text.split('\n') {
        let mut cur = String::new();
        for word in para.split_whitespace() {
            if cur.is_empty() {
                cur.push_str(word);
            } else if cur.len() + 1 + word.len() <= lim {
                cur.push(' ');
                cur.push_str(word);
            } else {
                out.push(std::mem::take(&mut cur));
                cur.push_str(word);
            }
        }
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_and_sfnt_parse_work() {
        let lines = wrap_lines("alpha beta gamma delta", 11);
        assert_eq!(lines, vec!["alpha beta", "gamma delta"]);
        // Build minimal SFNT with head/hhea/hmtx
        let mut sfnt = vec![0u8; 12 + 3 * 16];
        sfnt[4..6].copy_from_slice(&3u16.to_be_bytes());
        let mut push_tbl = |idx: usize, tag: &[u8; 4], data: &[u8]| {
            let off = sfnt.len() as u32;
            let len = data.len() as u32;
            sfnt.extend_from_slice(data);
            let e = 12 + idx * 16;
            sfnt[e..e + 4].copy_from_slice(tag);
            sfnt[e + 8..e + 12].copy_from_slice(&off.to_be_bytes());
            sfnt[e + 12..e + 16].copy_from_slice(&len.to_be_bytes());
        };
        let mut head = vec![0u8; 20];
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        let mut hhea = vec![0u8; 36];
        hhea[4..6].copy_from_slice(&800i16.to_be_bytes());
        hhea[6..8].copy_from_slice(&(-200i16).to_be_bytes());
        hhea[34..36].copy_from_slice(&2u16.to_be_bytes());
        let hmtx = [0x02u8, 0x00, 0, 0, 0x03, 0x00, 0, 0];
        push_tbl(0, b"head", &head);
        push_tbl(1, b"hhea", &hhea);
        push_tbl(2, b"hmtx", &hmtx);
        let m = FontMetrics::parse_sfnt(&sfnt).unwrap();
        assert_eq!(m.advances, vec![512, 768]);
        assert!((m.line_height_px(20.0) - 20.0).abs() < 1e-5);
        assert!(FontMetrics::parse_sfnt(b"short").is_err());
    }
}
