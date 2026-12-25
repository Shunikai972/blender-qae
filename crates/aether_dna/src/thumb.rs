//! Pure-Rust `.blend` embedded preview thumbnail extractor (`TEST` block),
//! modeled on `source/blender/blendthumb/`.

use crate::BlendFile;

#[derive(Debug, Clone)]
pub struct BlendThumbnail {
    pub width: u32,
    pub height: u32,
    /// Raw RGBA8 bottom-up pixels extracted from the `.blend` `TEST` block.
    pub rgba: Vec<u8>,
}

/// Extract embedded RGBA8 preview thumbnail from Blender's `TEST` block (if present).
pub fn extract_blend_thumbnail(bf: &BlendFile) -> Option<BlendThumbnail> {
    let blk = bf.blocks.iter().find(|b| b.code == "TEST")?;
    let end = blk.data_offset.checked_add(blk.len)?;
    let sl = bf.raw.get(blk.data_offset..end)?;
    if sl.len() < 8 {
        return None;
    }
    let w = usize::try_from(i32::from_le_bytes(sl[0..4].try_into().ok()?)).ok()?;
    let h = usize::try_from(i32::from_le_bytes(sl[4..8].try_into().ok()?)).ok()?;
    let expected = w.checked_mul(h)?.checked_mul(4)?;
    if w == 0 || h == 0 || sl.len() < 8 + expected {
        return None;
    }
    Some(BlendThumbnail {
        width: w as u32,
        height: h as u32,
        rgba: sl[8..8 + expected].to_vec(),
    })
}
