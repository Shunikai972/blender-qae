#![forbid(unsafe_code)]
//! Wave 280 differential runner for pure-Rust image codecs (`TGA`, `BMP`, `HDR`, `PNG`)
//! against Blender 5.2.2 LTS (`save_render` / `bpy.data.images.load`).
use aether_io::{
    decode_bmp, decode_hdr, decode_png, decode_tga, encode_bmp, encode_hdr, encode_png,
    encode_tga_raw, encode_tga_rle, rgbe_encode_pixel, Image8, ImageF32,
};
use serde_json::json;
use std::fs;
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let d = Path::new(&args[0]);

    // 1. Decode Blender-saved fixtures (Blender -> AETHER)
    let bl_tga_raw = decode_tga(&fs::read(d.join("bl_raw_rgb.tga")).unwrap()).unwrap();
    let bl_tga_rle = decode_tga(&fs::read(d.join("bl_rle_rgba.tga")).unwrap()).unwrap();
    let bl_tga_bu = decode_tga(&fs::read(d.join("bl_raw_rgba_bu.tga")).unwrap()).unwrap();
    let bl_bmp_rgb = decode_bmp(&fs::read(d.join("bl_rgb.bmp")).unwrap()).unwrap();
    let bl_bmp_rgba = decode_bmp(&fs::read(d.join("bl_rgba.bmp")).unwrap()).unwrap();
    let bl_png_rgb = decode_png(&fs::read(d.join("bl_rgb.png")).unwrap()).unwrap();
    let bl_png_rgba = decode_png(&fs::read(d.join("bl_rgba.png")).unwrap()).unwrap();
    let bl_hdr = decode_hdr(&fs::read(d.join("bl_test.hdr")).unwrap()).unwrap();

    // 2. Re-encode decoded images via AETHER writers (AETHER -> Blender)
    fs::write(d.join("ae_raw_rgb.tga"), encode_tga_raw(&bl_tga_raw, false).unwrap()).unwrap();
    fs::write(d.join("ae_raw_td_rgb.tga"), encode_tga_raw(&bl_tga_raw, true).unwrap()).unwrap();
    fs::write(d.join("ae_rle_rgba.tga"), encode_tga_rle(&bl_tga_rle, true).unwrap()).unwrap();
    fs::write(d.join("ae_rle_bu_rgba.tga"), encode_tga_rle(&bl_tga_bu, false).unwrap()).unwrap();
    fs::write(d.join("ae_rgb.bmp"), encode_bmp(&bl_bmp_rgb).unwrap()).unwrap();
    fs::write(d.join("ae_rgba.bmp"), encode_bmp(&bl_bmp_rgba).unwrap()).unwrap();
    fs::write(d.join("ae_rgb.png"), encode_png(&bl_png_rgb).unwrap()).unwrap();
    fs::write(d.join("ae_rgba.png"), encode_png(&bl_png_rgba).unwrap()).unwrap();
    let hdr_rle = encode_hdr(&bl_hdr, true).unwrap();
    let hdr_raw = encode_hdr(&bl_hdr, false).unwrap();
    fs::write(d.join("ae_rle.hdr"), &hdr_rle).unwrap();
    fs::write(d.join("ae_raw.hdr"), &hdr_raw).unwrap();

    // 3. Hardening negative checks
    let tga_bytes = fs::read(d.join("ae_rle_rgba.tga")).unwrap(); // no TGA 2.0 footer — -1 truncates pixel stream
    let bmp_bytes = fs::read(d.join("bl_rgb.bmp")).unwrap();
    let png_bytes = fs::read(d.join("bl_rgba.png")).unwrap();
    let hdr_bytes = fs::read(d.join("bl_test.hdr")).unwrap();

    let mut bad_png_crc = png_bytes.clone();
    let n_png = bad_png_crc.len();
    bad_png_crc[n_png - 1] ^= 0x80;

    let mut bad_tga_cmap = [0u8; 18];
    bad_tga_cmap[1] = 1;
    bad_tga_cmap[2] = 1;

    let mut bad_bmp_magic = bmp_bytes.clone();
    bad_bmp_magic[0] = b'X';

    let mut bad_hdr_rle = hdr_bytes.clone();
    let n_hdr = bad_hdr_rle.len();
    bad_hdr_rle.truncate(n_hdr - 3);

    // Check internal round-trip of PNG/TGA/BMP encode->decode exact identity
    let rt_tga_raw = decode_tga(&fs::read(d.join("ae_raw_rgb.tga")).unwrap()).unwrap() == bl_tga_raw;
    let rt_tga_rle = decode_tga(&fs::read(d.join("ae_rle_rgba.tga")).unwrap()).unwrap() == bl_tga_rle;
    let rt_bmp_rgb = decode_bmp(&fs::read(d.join("ae_rgb.bmp")).unwrap()).unwrap() == bl_bmp_rgb;
    let rt_bmp_rgba = decode_bmp(&fs::read(d.join("ae_rgba.bmp")).unwrap()).unwrap() == bl_bmp_rgba;
    let rt_png_rgb = decode_png(&fs::read(d.join("ae_rgb.png")).unwrap()).unwrap() == bl_png_rgb;
    let rt_png_rgba = decode_png(&fs::read(d.join("ae_rgba.png")).unwrap()).unwrap() == bl_png_rgba;
    let rt_hdr_eq = decode_hdr(&hdr_rle).unwrap() == decode_hdr(&hdr_raw).unwrap();

    // Check odd-width BMP row padding & RGBE guards
    let odd_img = Image8::from_rgb(7, 5, &vec![123u8; 7 * 5 * 3]).unwrap();
    let odd_bmp_ok = decode_bmp(&encode_bmp(&odd_img).unwrap()).unwrap() == odd_img;

    let img_to_json = |img: &Image8| {
        json!({
            "width": img.width,
            "height": img.height,
            "has_alpha": img.has_alpha,
            "rgba": img.rgba,
        })
    };
    let hdr_to_json = |img: &ImageF32| {
        json!({
            "width": img.width,
            "height": img.height,
            "rgb": img.rgb,
        })
    };

    println!("{}", json!({
        "bl_tga_raw": img_to_json(&bl_tga_raw),
        "bl_tga_rle": img_to_json(&bl_tga_rle),
        "bl_tga_bu": img_to_json(&bl_tga_bu),
        "bl_bmp_rgb": img_to_json(&bl_bmp_rgb),
        "bl_bmp_rgba": img_to_json(&bl_bmp_rgba),
        "bl_png_rgb": img_to_json(&bl_png_rgb),
        "bl_png_rgba": img_to_json(&bl_png_rgba),
        "bl_hdr": hdr_to_json(&bl_hdr),
        "hdr_rle_bytes": hdr_rle.len(),
        "hdr_raw_bytes": hdr_raw.len(),
        "self_roundtrip": {
            "tga_raw": rt_tga_raw,
            "tga_rle": rt_tga_rle,
            "bmp_rgb": rt_bmp_rgb,
            "bmp_rgba": rt_bmp_rgba,
            "bmp_odd_padding": odd_bmp_ok,
            "png_rgb": rt_png_rgb,
            "png_rgba": rt_png_rgba,
            "hdr_rle_raw_eq": rt_hdr_eq,
        },
        "guards": {
            "tga_truncated": decode_tga(&tga_bytes[..tga_bytes.len() - 1]).is_err(),
            "tga_colormap_rejected": decode_tga(&bad_tga_cmap).is_err(),
            "bmp_truncated": decode_bmp(&bmp_bytes[..bmp_bytes.len() - 1]).is_err(),
            "bmp_bad_magic": decode_bmp(&bad_bmp_magic).is_err(),
            "png_bad_crc": decode_png(&bad_png_crc).is_err(),
            "png_truncated": decode_png(&png_bytes[..png_bytes.len() - 5]).is_err(),
            "hdr_truncated": decode_hdr(&bad_hdr_rle).is_err(),
            "hdr_negative_rejected": rgbe_encode_pixel([-0.5, 0.0, 0.0]).is_err(),
            "hdr_nan_rejected": rgbe_encode_pixel([f32::NAN, 0.0, 0.0]).is_err(),
            "dim_zero_rejected": Image8::new(0, 4, true, vec![]).is_err(),
            "dim_overflow_rejected": Image8::new(u32::MAX, u32::MAX, true, vec![]).is_err(),
        }
    }));
}
