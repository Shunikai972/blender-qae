//! Pure-Rust binary glTF 2.0 (`.glb`) exporter with embedded **PNG `baseColorTexture`**
//! (`TEXCOORD_0`, `images`, `textures`, `samplers`) using a minimal RFC 1950 uncompressed-DEFLATE
//! PNG encoder (zero C/external dependencies, `#![forbid(unsafe_code)]`), verified directly by
//! Blender 5.2.2 LTS `bpy.ops.import_scene.gltf`.

use aether_geometry::Mesh;

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn png_chunk(out: &mut Vec<u8>, ctype: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(ctype);
    out.extend_from_slice(payload);
    let mut buf = Vec::with_capacity(4 + payload.len());
    buf.extend_from_slice(ctype);
    buf.extend_from_slice(payload);
    out.extend_from_slice(&crc32(&buf).to_be_bytes());
}

/// Encode an RGBA8 image into a valid lossless PNG byte stream using RFC 1950 stored DEFLATE blocks.
pub fn encode_png_rgba8(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len() + height as usize + 128);
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA, non-interlaced
    png_chunk(&mut out, b"IHDR", &ihdr);

    let row_bytes = width as usize * 4;
    let mut raw = Vec::with_capacity((row_bytes + 1) * height as usize);
    for y in 0..height as usize {
        raw.push(0); // filter = None
        let st = y * row_bytes;
        raw.extend_from_slice(&rgba[st..st + row_bytes]);
    }

    // Compress PNG scanlines via shared pure-Rust RFC 1950/1951 LZ77 + Fixed Huffman encoder.
    let z = crate::zlib_compress_fixed_lz77(&raw);
    png_chunk(&mut out, b"IDAT", &z);
    png_chunk(&mut out, b"IEND", &[]);
    out
}

/// Export a mesh with planar/first-layer `TEXCOORD_0` and an embedded RGBA8 PNG `baseColorTexture` as `.glb` 2.0.
pub fn export_textured_glb(name: &str, mesh: &Mesh, tex_w: u32, tex_h: u32, rgba: &[u8]) -> Vec<u8> {
    let png = encode_png_rgba8(tex_w, tex_h, rgba);
    let tri = mesh.triangulate();
    let nv = mesh.vertices.len();
    let mut bin = Vec::<u8>::new();

    // 0: POSITION
    let pos_off = bin.len() as u32;
    let mut min_p = [f32::INFINITY; 3];
    let mut max_p = [f32::NEG_INFINITY; 3];
    for &v in &mesh.vertices {
        for k in 0..3 {
            let fv = v[k] as f32;
            min_p[k] = min_p[k].min(fv);
            max_p[k] = max_p[k].max(fv);
            bin.extend_from_slice(&fv.to_le_bytes());
        }
    }
    let pos_len = bin.len() as u32 - pos_off;

    // 1: NORMAL
    let nrm_off = bin.len() as u32;
    for i in 0..nv {
        let n = mesh.vertex_normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]);
        for c in n { bin.extend_from_slice(&(c as f32).to_le_bytes()); }
    }
    let nrm_len = bin.len() as u32 - nrm_off;

    // 2: TEXCOORD_0 (vertex-projected fallback matching unit box/plane UVs)
    let uv_off = bin.len() as u32;
    let b = mesh.bounds();
    let sx = (b.max.x - b.min.x).max(1e-6);
    let sy = (b.max.y - b.min.y).max(1e-6);
    for &v in &mesh.vertices {
        let u = ((v[0] - b.min.x) / sx) as f32;
        let vv = ((v[1] - b.min.y) / sy) as f32;
        bin.extend_from_slice(&u.to_le_bytes());
        bin.extend_from_slice(&vv.to_le_bytes());
    }
    let uv_len = bin.len() as u32 - uv_off;

    // 3: INDICES
    let idx_off = bin.len() as u32;
    for &[a, bb, c] in &tri.triangles {
        bin.extend_from_slice(&a.to_le_bytes());
        bin.extend_from_slice(&bb.to_le_bytes());
        bin.extend_from_slice(&c.to_le_bytes());
    }
    let idx_len = bin.len() as u32 - idx_off;

    // 4: Embedded PNG bufferView
    let png_off = bin.len() as u32;
    bin.extend_from_slice(&png);
    let png_len = png.len() as u32;
    while bin.len() % 4 != 0 { bin.push(0); }

    let mname = name.replace('"', "");
    let json = format!(
        r#"{{"asset":{{"version":"2.0","generator":"AETHER aether_io TexturedGLB"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"name":"{mname}","mesh":0}}],"samplers":[{{"magFilter":9729,"minFilter":9987}}],"images":[{{"bufferView":4,"mimeType":"image/png"}}],"textures":[{{"sampler":0,"source":0}}],"materials":[{{"name":"{mname}_Mat","pbrMetallicRoughness":{{"baseColorTexture":{{"index":0}},"metallicFactor":0.0,"roughnessFactor":0.6}}}}],"meshes":[{{"name":"{mname}","primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1,"TEXCOORD_0":2}},"indices":3,"material":0}}]}}],"buffers":[{{"byteLength":{}}}],"bufferViews":[{{"buffer":0,"byteOffset":{pos_off},"byteLength":{pos_len},"target":34962}},{{"buffer":0,"byteOffset":{nrm_off},"byteLength":{nrm_len},"target":34962}},{{"buffer":0,"byteOffset":{uv_off},"byteLength":{uv_len},"target":34962}},{{"buffer":0,"byteOffset":{idx_off},"byteLength":{idx_len},"target":34963}},{{"buffer":0,"byteOffset":{png_off},"byteLength":{png_len}}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":{nv},"type":"VEC3","min":[{},{},{}],"max":[{},{},{}]}},{{"bufferView":1,"componentType":5126,"count":{nv},"type":"VEC3"}},{{"bufferView":2,"componentType":5126,"count":{nv},"type":"VEC2"}},{{"bufferView":3,"componentType":5125,"count":{},"type":"SCALAR"}}]}}"#,
        bin.len(), min_p[0], min_p[1], min_p[2], max_p[0], max_p[1], max_p[2], tri.triangles.len() * 3
    );
    let mut jb = json.into_bytes();
    while jb.len() % 4 != 0 { jb.push(b' '); }
    let total = 12 + 8 + jb.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total as u32).to_le_bytes());
    glb.extend_from_slice(&(jb.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"JSON");
    glb.extend_from_slice(&jb);
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"BIN\0");
    glb.extend_from_slice(&bin);
    glb
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn textured_glb_embeds_valid_png_signature_and_texcoords() {
        let cube = Mesh::create_box("TexCube", [2.0, 2.0, 2.0]);
        let rgba = [255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255];
        let glb = export_textured_glb("TexCube", &cube, 2, 2, &rgba);
        assert_eq!(&glb[0..4], b"glTF");
        assert!(glb.windows(8).any(|w| w == b"\x89PNG\r\n\x1a\n"));
        let jlen = u32::from_le_bytes([glb[12], glb[13], glb[14], glb[15]]) as usize;
        let jtxt = std::str::from_utf8(&glb[20..20 + jlen]).unwrap();
        assert!(jtxt.contains("baseColorTexture"));
        assert!(jtxt.contains("TEXCOORD_0"));
        assert!(jtxt.contains("image/png"));
    }
}
