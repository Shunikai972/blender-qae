//! Planar OpenEXR codecs in safe Rust via tinyexr_nrp. AETHER stores the bottom scanline first.
use aether_core::AetherError;
use tinyexr_nrp::{ChannelData, ChannelInfo, Compression, ExrHeader, ExrImage, PixelType};

#[derive(Debug, Clone, Copy)]
pub enum HalfCodec {
    Piz,
    Dwaa,
    Dwab,
}

pub fn export_half_codec(
    width: u32,
    height: u32,
    rgba: &[[f32; 4]],
    codec: HalfCodec,
) -> Result<Vec<u8>, AetherError> {
    if width == 0
        || height == 0
        || width as u64 * height as u64 != rgba.len() as u64
        || rgba.len() > 67_108_864
    {
        return Err(AetherError::InvalidInput("Invalid half-float dimensions".into()));
    }
    let mut header = ExrHeader::default();
    header.compression_type = match codec {
        HalfCodec::Piz => Compression::PIZ,
        HalfCodec::Dwaa => Compression::DWAA,
        HalfCodec::Dwab => Compression::DWAB,
    };
    let mut image = ExrImage {
        width: width as i32,
        height: height as i32,
        num_channels: 4,
        ..Default::default()
    };
    for (name, k) in [("A", 3), ("B", 2), ("G", 1), ("R", 0)] {
        header.channels.push(ChannelInfo {
            name: name.to_string(),
            pixel_type: PixelType::FLOAT,
            x_sampling: 1,
            y_sampling: 1,
            p_linear: 0,
        });
        header.pixel_types.push(PixelType::FLOAT);
        header.requested_pixel_types.push(PixelType::HALF);
        image.images.push(ChannelData::Float(
            rgba.chunks_exact(width as usize)
                .rev()
                .flatten()
                .map(|p| p[k])
                .collect(),
        ));
    }
    tinyexr_nrp::save_image(&image, &header).map_err(|e| AetherError::InvalidInput(e.message))
}

pub(crate) fn decode_half(bytes: &[u8]) -> Result<(u32, u32, Vec<[f32; 4]>), AetherError> {
    let img = tinyexr_nrp::load_rgba(bytes).map_err(|e| AetherError::ParseError(e.message))?;
    let pixels = img
        .data
        .chunks_exact(img.width as usize * 4)
        .rev()
        .flat_map(|row| row.chunks_exact(4).map(|p| [p[0], p[1], p[2], p[3]]))
        .collect();
    Ok((img.width as u32, img.height as u32, pixels))
}
