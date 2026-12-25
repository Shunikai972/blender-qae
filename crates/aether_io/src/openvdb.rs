//! Pure-Rust OpenVDB (`.vdb`) binary reader & sparse `8^3` `Tree_float_5_4_3` writer
//! (`magic = 0x56444220` LE, exact OpenVDB `io/File.cc` byte order, zero C/unsafe).

use aether_core::AetherError;

pub const OPENVDB_MAGIC: [u8; 8] = [0x20, 0x42, 0x44, 0x56, 0x00, 0x00, 0x00, 0x00]; // " VDB\0\0\0\0"
pub const OPENVDB_DEFAULT_VERSION: u32 = 224;

#[derive(Debug, Clone)]
pub struct VdbGridDescriptor {
    pub name: String,
    pub grid_type: String,
    pub instance_parent: String,
    pub grid_pos: u64,
    pub block_pos: u64,
    pub end_pos: u64,
}

#[derive(Debug, Clone)]
pub struct VdbHeader {
    pub file_version: u32,
    pub library_major: u32,
    pub library_minor: u32,
    pub has_grid_offsets: bool,
    pub uuid: String,
    pub metadata: Vec<(String, String, String)>,
    pub grids: Vec<VdbGridDescriptor>,
}

fn read_vdb_bytes<'a>(data: &'a [u8], p: &mut usize) -> Option<&'a [u8]> {
    if p.checked_add(4)? > data.len() { return None; }
    let len = u32::from_le_bytes(data[*p..*p + 4].try_into().ok()?) as usize;
    *p += 4;
    if p.checked_add(len)? > data.len() { return None; }
    let out = &data[*p..*p + len];
    *p += len;
    Some(out)
}

fn read_vdb_str(data: &[u8], p: &mut usize) -> Option<String> {
    let b = read_vdb_bytes(data, p)?;
    Some(String::from_utf8_lossy(b).into_owned())
}

fn write_vdb_str(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u32).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
}

fn write_vdb_meta_entry(out: &mut Vec<u8>, name: &str, mtype: &str, val: &[u8]) {
    write_vdb_str(out, name);
    write_vdb_str(out, mtype);
    out.extend_from_slice(&(val.len() as u32).to_le_bytes());
    out.extend_from_slice(val);
}

/// Parse an OpenVDB `.vdb` file header, library version, UUID, file metadata map,
/// and all grid descriptors (matching OpenVDB `io/File.cc` exact field order).
pub fn parse_vdb_header(data: &[u8]) -> Result<VdbHeader, AetherError> {
    if data.len() < 20 || &data[0..8] != OPENVDB_MAGIC {
        return Err(AetherError::ParseError("Invalid OpenVDB magic header".into()));
    }
    let mut p = 8usize;
    let file_version = u32::from_le_bytes(data[p..p + 4].try_into().unwrap());
    p += 4;
    let (library_major, library_minor) = if file_version >= 211 {
        if p + 8 > data.len() {
            return Err(AetherError::ParseError("Truncated OpenVDB library version".into()));
        }
        let maj = u32::from_le_bytes(data[p..p + 4].try_into().unwrap());
        let min = u32::from_le_bytes(data[p + 4..p + 8].try_into().unwrap());
        p += 8;
        (maj, min)
    } else {
        (0, 0)
    };
    let invalid=||AetherError::ParseError("OpenVDB truncated header, excessive count, or invalid descriptor offsets".into());
    let take=|p:&mut usize,n:usize| {let e=p.checked_add(n)?;let v=data.get(*p..e)?;*p=e;Some(v)};
    let u32word=|p:&mut usize|Some(u32::from_le_bytes(take(p,4)?.try_into().ok()?));
    let u64word=|p:&mut usize|Some(u64::from_le_bytes(take(p,8)?.try_into().ok()?));
    let has_grid_offsets = if file_version>=212 {match take(&mut p,1).ok_or_else(invalid)?[0]{0=>false,1=>true,_=>return Err(invalid())}}else{false};
    let uuid=if file_version>=218{std::str::from_utf8(take(&mut p,36).ok_or_else(invalid)?).map_err(|_|invalid())?.to_owned()}else{String::new()};
    let meta_cnt=u32word(&mut p).ok_or_else(invalid)?;
    if meta_cnt>128{return Err(invalid())}
    let mut metadata=Vec::new();
    for _ in 0..meta_cnt{
        let name=read_vdb_str(data,&mut p).ok_or_else(invalid)?;
        let ty=read_vdb_str(data,&mut p).ok_or_else(invalid)?;
        let raw=read_vdb_bytes(data,&mut p).ok_or_else(invalid)?;
        let val=if ty=="string"{std::str::from_utf8(raw).map_err(|_|invalid())?.to_owned()}else{format!("{} bytes",raw.len())};
        metadata.push((name,ty,val));
    }
    let grid_cnt=u32word(&mut p).ok_or_else(invalid)?;
    if grid_cnt>64 || (!has_grid_offsets && grid_cnt>0){return Err(invalid())}
    let mut grids=Vec::new();
    for _ in 0..grid_cnt{
        let name=read_vdb_str(data,&mut p).ok_or_else(invalid)?;
        let grid_type=read_vdb_str(data,&mut p).ok_or_else(invalid)?;
        let instance_parent=read_vdb_str(data,&mut p).ok_or_else(invalid)?;
        let grid_pos=u64word(&mut p).ok_or_else(invalid)?;
        let block_pos=u64word(&mut p).ok_or_else(invalid)?;
        let end_pos=u64word(&mut p).ok_or_else(invalid)?;
        if grid_pos < p as u64 || end_pos<grid_pos || end_pos>data.len() as u64 ||
            (instance_parent.is_empty()&&(block_pos<grid_pos||end_pos<block_pos)) ||
            (!instance_parent.is_empty()&&block_pos!=0) ||
            grids.iter().any(|g:&VdbGridDescriptor|g.name==name){return Err(invalid())}
        grids.push(VdbGridDescriptor{name,grid_type,instance_parent,grid_pos,block_pos,end_pos});
        p=end_pos as usize;
    }
    Ok(VdbHeader { file_version, library_major, library_minor, has_grid_offsets, uuid, metadata, grids })
}

/// Write a valid OpenVDB `.vdb` header container (zero grids) with custom metadata.
pub fn write_vdb_header_only(uuid: &str, creator: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(128);
    out.extend_from_slice(&OPENVDB_MAGIC);
    out.extend_from_slice(&OPENVDB_DEFAULT_VERSION.to_le_bytes());
    out.extend_from_slice(&11u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.push(1);
    let mut u36 = [b'0'; 36];
    let ub = uuid.as_bytes();
    u36[..ub.len().min(36)].copy_from_slice(&ub[..ub.len().min(36)]);
    out.extend_from_slice(&u36);
    out.extend_from_slice(&1u32.to_le_bytes());
    write_vdb_meta_entry(&mut out, "creator", "string", creator.as_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out
}

/// Write an uncompressed OpenVDB `224` **`Tree_float_5_4_3`** file containing a single sparse
/// `8x8x8` leaf node (origin `(0, 0, 0)`) of `f32` voxels — readable directly by Blender 5.2.2 LTS
/// `bpy.ops.object.volume_import` with zero C/Blosc/Zlib dependencies.
pub fn write_vdb_sparse_float_grid(
    grid_name: &str,
    voxel_size: f64,
    voxels_8x8x8: &[f32; 512],
    threshold: f32,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(16384);
    out.extend_from_slice(&OPENVDB_MAGIC);
    out.extend_from_slice(&OPENVDB_DEFAULT_VERSION.to_le_bytes());
    out.extend_from_slice(&11u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.push(1); // has_grid_offsets
    out.extend_from_slice(b"AETHER00-0000-4000-8000-000000000057");
    out.extend_from_slice(&0u32.to_le_bytes()); // file metadata count = 0
    out.extend_from_slice(&1u32.to_le_bytes()); // grid count = 1

    // GridDescriptor header (offsets patched after writing grid body + leaf buffers).
    write_vdb_str(&mut out, grid_name);
    write_vdb_str(&mut out, "Tree_float_5_4_3");
    write_vdb_str(&mut out, ""); // instance parent
    let offs_patch = out.len();
    out.extend_from_slice(&0u64.to_le_bytes()); // grid_pos
    out.extend_from_slice(&0u64.to_le_bytes()); // block_pos
    out.extend_from_slice(&0u64.to_le_bytes()); // end_pos

    // Compute active mask & bbox.
    let mut mask = [0u64; 8];
    let mut active_cnt = 0i64;
    let mut bmin = [7i32; 3];
    let mut bmax = [0i32; 3];
    for x in 0..8usize {
        for y in 0..8usize {
            for z in 0..8usize {
                let idx = (x << 6) | (y << 3) | z;
                if voxels_8x8x8[idx].abs() > threshold {
                    mask[idx / 64] |= 1u64 << (idx % 64);
                    active_cnt += 1;
                    bmin = [bmin[0].min(x as i32), bmin[1].min(y as i32), bmin[2].min(z as i32)];
                    bmax = [bmax[0].max(x as i32), bmax[1].max(y as i32), bmax[2].max(z as i32)];
                }
            }
        }
    }
    if active_cnt == 0 {
        bmin = [0; 3];
        bmax = [0; 3];
    }

    let grid_pos = out.len() as u64;
    out.extend_from_slice(&0u32.to_le_bytes()); // compression flags = 0 (uncompressed)

    // Grid MetaMap (sorted alphabetically as OpenVDB writes it).
    out.extend_from_slice(&7u32.to_le_bytes());
    write_vdb_meta_entry(&mut out, "class", "string", b"fog volume");
    let mut bmax_b = [0u8; 12];
    let mut bmin_b = [0u8; 12];
    for k in 0..3 {
        bmax_b[k * 4..k * 4 + 4].copy_from_slice(&bmax[k].to_le_bytes());
        bmin_b[k * 4..k * 4 + 4].copy_from_slice(&bmin[k].to_le_bytes());
    }
    write_vdb_meta_entry(&mut out, "file_bbox_max", "vec3i", &bmax_b);
    write_vdb_meta_entry(&mut out, "file_bbox_min", "vec3i", &bmin_b);
    write_vdb_meta_entry(&mut out, "file_compression", "string", b"none");
    write_vdb_meta_entry(&mut out, "file_voxel_count", "int64", &active_cnt.to_le_bytes());
    write_vdb_meta_entry(&mut out, "file_voxel_size", "float", &(voxel_size as f32).to_le_bytes());
    write_vdb_meta_entry(&mut out, "name", "string", grid_name.as_bytes());

    // Transform: UniformScaleMap (15 x f64 = 120 bytes matching OpenVDB ScaleMap serialization).
    write_vdb_str(&mut out, "UniformScaleMap");
    let inv = 1.0 / voxel_size.max(1e-9);
    let inv_sqr = inv * inv;
    let inv_2 = 0.5 * inv;
    for val in [voxel_size, voxel_size, inv, inv_sqr, inv_2] {
        for _ in 0..3 {
            out.extend_from_slice(&val.to_le_bytes());
        }
    }

    // RootNode<InternalNode<InternalNode<LeafNode<f32, 3>, 4>, 5>> topology:
    out.extend_from_slice(&1u32.to_le_bytes()); // num_bg_buffers = 1
    out.extend_from_slice(&0f32.to_le_bytes()); // background = 0.0
    out.extend_from_slice(&0u32.to_le_bytes()); // num_tiles = 0
    out.extend_from_slice(&1u32.to_le_bytes()); // num_children = 1

    // InternalNode<5> (32^3 internal nodes, covering 4096^3 voxels): origin = (0,0,0)
    out.extend_from_slice(&[0u8; 12]);
    let mut n5_child = [0u64; 512]; // 32768 bits = 4096 bytes
    n5_child[0] = 1;
    for w in n5_child { out.extend_from_slice(&w.to_le_bytes()); }
    out.extend_from_slice(&[0u8; 4096]); // value_mask = all inactive
    // OpenVDB v224 uncompressed InternalNode<5> value table: 1-byte metadata (0x06 = NO_MASK_AND_ALL_VALS) + 32768 * f32 (131072 B).
    out.push(0x06);
    out.extend(std::iter::repeat(0u8).take(32768 * 4));

    // InternalNode<4> (16^3 leaf nodes, covering 128^3 voxels): child index 0 present
    let mut n4_child = [0u64; 64]; // 4096 bits = 512 bytes
    n4_child[0] = 1;
    for w in n4_child { out.extend_from_slice(&w.to_le_bytes()); }
    out.extend_from_slice(&[0u8; 512]); // value_mask = all inactive
    out.push(0x06);
    out.extend(std::iter::repeat(0u8).take(4096 * 4));

    // LeafNode<f32, 3> topology: 64-byte active value mask.
    for w in mask { out.extend_from_slice(&w.to_le_bytes()); }

    // Buffer stream (`block_pos`): LeafNode<f32, 3> value mask (64 B) + 0x06 flag + 512 uncompressed f32 values (2048 B).
    let block_pos = out.len() as u64;
    for w in mask { out.extend_from_slice(&w.to_le_bytes()); }
    out.push(0x06);
    for &v in voxels_8x8x8.iter() {
        out.extend_from_slice(&v.to_le_bytes());
    }
    let end_pos = out.len() as u64;

    out[offs_patch..offs_patch + 8].copy_from_slice(&grid_pos.to_le_bytes());
    out[offs_patch + 8..offs_patch + 16].copy_from_slice(&block_pos.to_le_bytes());
    out[offs_patch + 16..offs_patch + 24].copy_from_slice(&end_pos.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vdb_header_roundtrip_preserves_version_uuid_and_metadata() {
        let bytes = write_vdb_header_only("12345678-1234-1234-1234-123456789abc", "AETHER");
        let h = parse_vdb_header(&bytes).unwrap();
        assert_eq!(h.file_version, OPENVDB_DEFAULT_VERSION);
        assert_eq!((h.library_major, h.library_minor), (11, 0));
        assert!(h.has_grid_offsets);
        assert_eq!(h.uuid, "12345678-1234-1234-1234-123456789abc");
        assert_eq!(h.metadata, vec![("creator".into(), "string".into(), "AETHER".into())]);
    }

    #[test]
    fn parses_real_blender_522_smoke_vdb_descriptors() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf();
        let p = root.join("tests").join("ref_smoke_522.vdb");
        if !p.exists() {
            return;
        }
        let data = std::fs::read(&p).unwrap();
        let h = parse_vdb_header(&data).unwrap();
        assert_eq!(h.file_version, 225);
        assert_eq!((h.library_major, h.library_minor), (13, 0));
        let names: Vec<&str> = h.grids.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, vec!["velocity", "density", "shadow", "temperature", "flame"]);
        assert_eq!(h.grids[1].grid_type, "Tree_float_5_4_3_HalfFloat");
    }

    #[test]
    fn writes_sparse_8x8x8_float_grid_vdb_descriptor() {
        let mut vox = [0.0f32; 512];
        for x in 2..6 {
            for y in 2..6 {
                for z in 2..6 {
                    vox[(x << 6) | (y << 3) | z] = 1.0;
                }
            }
        }
        let bytes = write_vdb_sparse_float_grid("density", 0.25, &vox, 0.01);
        let h = parse_vdb_header(&bytes).unwrap();
        assert_eq!(h.grids.len(), 1);
        assert_eq!(h.grids[0].name, "density");
        assert_eq!(h.grids[0].grid_type, "Tree_float_5_4_3");
        assert!(h.grids[0].end_pos == bytes.len() as u64);
    }

    #[test]
    fn writes_multi_leaf_16x16x16_sparse_vdb_grid() {
        let mut leaves = Vec::new();
        for lx in 0..2i32 {
            for ly in 0..2i32 {
                for lz in 0..2i32 {
                    let mut vox = [0.0f32; 512];
                    for x in 0..8usize { for y in 0..8usize { for z in 0..8usize {
                        let gx = (lx * 8 + x as i32) as f32 - 7.5;
                        let gy = (ly * 8 + y as i32) as f32 - 7.5;
                        let gz = (lz * 8 + z as i32) as f32 - 7.5;
                        let d = (gx * gx + gy * gy + gz * gz).sqrt();
                        if d <= 5.5 { vox[(x << 6) | (y << 3) | z] = 1.0 - d / 6.0; }
                    }}}
                    leaves.push(([lx, ly, lz], vox));
                }
            }
        }
        let bytes = write_vdb_multi_leaf_float_grid("density", 0.25, &leaves, 0.01);
        let h = parse_vdb_header(&bytes).unwrap();
        assert_eq!(h.grids.len(), 1);
        assert_eq!(h.grids[0].end_pos, bytes.len() as u64);
    }
}

/// Signed leaf coordinates are grouped into 4096-voxel root children.
/// Leaves outside the i32 voxel range are skipped. First duplicate wins.
pub fn write_vdb_multi_leaf_float_grid(
    grid_name: &str,
    voxel_size: f64,
    leaves: &[([i32; 3], [f32; 512])],
    threshold: f32,
) -> Vec<u8> {
    write_tree(grid_name,voxel_size,leaves,threshold,false)
}

pub fn write_vdb_zip(grid_name:&str,voxel_size:f64,leaves:&[([i32;3],[f32;512])],threshold:f32)->Vec<u8>{
    write_tree(grid_name,voxel_size,leaves,threshold,true)
}

fn write_tree(grid_name:&str,voxel_size:f64,leaves:&[([i32;3],[f32;512])],threshold:f32,zip:bool)->Vec<u8>{
    fn values(out:&mut Vec<u8>,raw:&[u8],zip:bool){
        if zip {
            let compressed=crate::zlib_compress_fixed_lz77(raw);
            if compressed.len()<raw.len(){
                out.extend((compressed.len() as i64).to_le_bytes());
                out.extend(compressed);
                return;
            }
            out.extend((-(raw.len() as i64)).to_le_bytes());
        }
        out.extend(raw);
    }
    let mut sorted: Vec<(&[i32; 3], &[f32; 512], [u64; 8], i64)> = Vec::new();
    let mut bmin = [i32::MAX; 3];
    let mut bmax = [i32::MIN; 3];
    let mut total_active = 0i64;
    let origin = |c: &[i32; 3]| c.map(|x| (x >> 9) * 4096);
    let tile = |c: &[i32; 3]| (((c[0] >> 4) & 31) << 10 | ((c[1] >> 4) & 31) << 5 | (c[2] >> 4) & 31) as usize;
    let slot = |c: &[i32; 3]| ((c[0] & 15) << 8 | (c[1] & 15) << 4 | (c[2] & 15)) as usize;
    let mut seen = std::collections::BTreeSet::new();
    for (lc, vox) in leaves {
        if !seen.insert(*lc) {
            continue;
        }
        if lc.iter().any(|&c| c.checked_mul(8).is_none()) {
            continue;
        }
        let mut mask = [0u64; 8];
        let mut act = 0i64;
        for x in 0..8usize {
            for y in 0..8usize {
                for z in 0..8usize {
                    let idx = (x << 6) | (y << 3) | z;
                    if vox[idx].abs() > threshold {
                        mask[idx / 64] |= 1u64 << (idx % 64);
                        act += 1;
                        let gx = lc[0] * 8 + x as i32;
                        let gy = lc[1] * 8 + y as i32;
                        let gz = lc[2] * 8 + z as i32;
                        bmin = [bmin[0].min(gx), bmin[1].min(gy), bmin[2].min(gz)];
                        bmax = [bmax[0].max(gx), bmax[1].max(gy), bmax[2].max(gz)];
                    }
                }
            }
        }
        total_active += act;
        sorted.push((lc, vox, mask, act));
    }
    sorted.sort_by_key(|(lc, _, _, _)| (origin(lc), tile(lc), slot(lc)));
    if total_active == 0 {
        bmin = [0; 3];
        bmax = [0; 3];
    }

    let mut out = Vec::with_capacity(160_000 + sorted.len() * 2200);
    out.extend_from_slice(&OPENVDB_MAGIC);
    out.extend_from_slice(&OPENVDB_DEFAULT_VERSION.to_le_bytes());
    out.extend_from_slice(&11u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.push(1);
    out.extend_from_slice(b"AETHER00-0000-4000-8000-000000000070");
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes());

    write_vdb_str(&mut out, grid_name);
    write_vdb_str(&mut out, "Tree_float_5_4_3");
    write_vdb_str(&mut out, "");
    let offs_patch = out.len();
    out.extend_from_slice(&[0u8; 24]);

    let grid_pos = out.len() as u64;
    out.extend_from_slice(&u32::from(zip).to_le_bytes());
    out.extend_from_slice(&7u32.to_le_bytes());
    write_vdb_meta_entry(&mut out, "class", "string", b"fog volume");
    let mut bmax_b = [0u8; 12];
    let mut bmin_b = [0u8; 12];
    for k in 0..3 {
        bmax_b[k * 4..k * 4 + 4].copy_from_slice(&bmax[k].to_le_bytes());
        bmin_b[k * 4..k * 4 + 4].copy_from_slice(&bmin[k].to_le_bytes());
    }
    write_vdb_meta_entry(&mut out, "file_bbox_max", "vec3i", &bmax_b);
    write_vdb_meta_entry(&mut out, "file_bbox_min", "vec3i", &bmin_b);
    write_vdb_meta_entry(&mut out, "file_compression", "string", if zip {b"zip"} else {b"none"});
    write_vdb_meta_entry(&mut out, "file_voxel_count", "int64", &total_active.to_le_bytes());
    write_vdb_meta_entry(
        &mut out,
        "file_voxel_size",
        "float",
        &(voxel_size as f32).to_le_bytes(),
    );
    write_vdb_meta_entry(&mut out, "name", "string", grid_name.as_bytes());

    write_vdb_str(&mut out, "UniformScaleMap");
    let inv = 1.0 / voxel_size.max(1e-9);
    for val in [voxel_size, voxel_size, inv, inv * inv, 0.5 * inv] {
        for _ in 0..3 {
            out.extend_from_slice(&val.to_le_bytes());
        }
    }

    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&0f32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    let roots: Vec<_> = sorted.chunk_by(|a,b| origin(a.0)==origin(b.0)).collect();
    out.extend((roots.len() as u32).to_le_bytes());
    for branch in roots {
        for v in origin(branch[0].0) { out.extend(v.to_le_bytes()); }
        let mut n5_child = [0u64; 512];
        for &(lc, ..) in branch {
            n5_child[tile(lc) / 64] |= 1 << (tile(lc) % 64);
        }
        for w in n5_child {
            out.extend_from_slice(&w.to_le_bytes());
        }
        out.extend_from_slice(&[0u8; 4096]);
        out.push(0x06);
        values(&mut out,&vec![0;32768*4],zip);

        // Topology is depth-first. Buffers follow all topologies in the same leaf order.
        for group in branch.chunk_by(|a, b| tile(a.0) == tile(b.0)) {
            let mut mask = [0u64; 64];
            for &(lc, ..) in group {
                mask[slot(lc) / 64] |= 1 << (slot(lc) % 64);
            }
            for w in mask {
                out.extend_from_slice(&w.to_le_bytes());
            }
            out.extend_from_slice(&[0u8; 512]);
            out.push(0x06);
            values(&mut out,&[0;4096*4],zip);
            for &(_, _, bits, _) in group {
                for w in bits {
                    out.extend_from_slice(&w.to_le_bytes());
                }
            }
        }
    }
    // Leaf buffers in matching ascending slot order
    let block_pos = out.len() as u64;
    for &(_, vox, mask, _) in &sorted {
        for w in mask {
            out.extend_from_slice(&w.to_le_bytes());
        }
        out.push(0x06);
        let buffer:Vec<_>=vox.iter().flat_map(|x|x.to_le_bytes()).collect();
        values(&mut out,&buffer,zip);
    }
    let end_pos = out.len() as u64;

    out[offs_patch..offs_patch + 8].copy_from_slice(&grid_pos.to_le_bytes());
    out[offs_patch + 8..offs_patch + 16].copy_from_slice(&block_pos.to_le_bytes());
    out[offs_patch + 16..offs_patch + 24].copy_from_slice(&end_pos.to_le_bytes());
    out
}
