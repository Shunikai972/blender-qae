//! Blender `.blend` `TEST` thumbnail block writer and reader (`source/blender/blendthumb`).
//! Format: `[width:i32][height:i32][width*height*4 RGBA8 pixels]` (bottom-up per Blender ImBuf).
use aether_core::AetherError;

/// Encode raw RGBA8 thumbnail pixels into Blender's `TEST` preview block payload.
pub fn encode_blend_thumb_block(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, AetherError> {
    let n = (width as usize)
        .checked_mul(height as usize)
        .and_then(|p| p.checked_mul(4))
        .ok_or_else(|| AetherError::InvalidInput("Thumbnail dimensions overflow".into()))?;
    if width == 0 || height == 0 || width > 512 || height > 512 || rgba.len() != n {
        return Err(AetherError::InvalidInput("Invalid thumbnail dimensions or RGBA length".into()));
    }
    let mut out = Vec::with_capacity(8 + n);
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(height as i32).to_le_bytes());
    out.extend_from_slice(rgba);
    Ok(out)
}

/// Decode a Blender `TEST` preview block payload into `(width, height, rgba8)`.
pub fn decode_blend_thumb_block(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), AetherError> {
    if bytes.len() < 8 {
        return Err(AetherError::ParseError("Truncated TEST thumbnail header".into()));
    }
    let w = i32::from_le_bytes(bytes[0..4].try_into().unwrap());
    let h = i32::from_le_bytes(bytes[4..8].try_into().unwrap());
    if w <= 0 || h <= 0 || w > 512 || h > 512 {
        return Err(AetherError::ParseError("Invalid TEST thumbnail dimensions".into()));
    }
    let expected = (w as usize) * (h as usize) * 4;
    let payload = bytes
        .get(8..8 + expected)
        .ok_or_else(|| AetherError::ParseError("Truncated TEST thumbnail pixel buffer".into()))?;
    Ok((w as u32, h as u32, payload.to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blend_thumb_roundtrip_and_validation() {
        let px: Vec<u8> = (0..4 * 2 * 4).map(|i| (i * 7) as u8).collect();
        let blk = encode_blend_thumb_block(4, 2, &px).unwrap();
        let (w, h, back) = decode_blend_thumb_block(&blk).unwrap();
        assert_eq!((w, h, back), (4, 2, px));
        assert!(encode_blend_thumb_block(0, 2, &[]).is_err());
        assert!(decode_blend_thumb_block(&blk[..blk.len() - 1]).is_err());
    }
}
