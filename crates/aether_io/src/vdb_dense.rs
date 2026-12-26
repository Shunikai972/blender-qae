//! Bounded decoding for OpenVDB v224 uniform float (`Tree_float_5_4_3`) and half-float
//! (`Tree_half_5_4_3`) grids with signed root children, non-zero uniform background tiles,
//! and full leaf buffers (raw or ZIP).
use crate::{exr::f16_bits_to_f32, parse_vdb_header, zlib_decompress};

pub struct DenseGrid {
    pub dims: [usize; 3],
    pub origin: [f64; 3],
    pub voxel_size: f64,
    pub background: f64,
    pub values: Vec<f64>,
}

struct Reader<'a>(&'a [u8], bool, usize);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, tail) = self.0.split_at_checked(n)?;
        self.0 = tail;
        Some(head)
    }
    fn word(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn field(&mut self) -> Option<&'a [u8]> {
        let n = self.word()?;
        self.take(n as usize)
    }
    fn decode_scalar(&self, raw: &[u8]) -> Option<f64> {
        let v = match self.2 {
            4 => f32::from_le_bytes(raw.try_into().ok()?),
            2 => f16_bits_to_f32(u16::from_le_bytes(raw.try_into().ok()?)),
            _ => return None,
        };
        v.is_finite().then_some(v as f64)
    }
    fn values(&mut self, n: usize) -> Option<Vec<u8>> {
        if self.take(1)? != [6] {
            return None;
        }
        if self.1 {
            let count = i64::from_le_bytes(self.take(8)?.try_into().ok()?);
            if count > 0 {
                let v = zlib_decompress(self.take(count as usize)?, n).ok()?;
                return (v.len() == n).then_some(v);
            }
            if count != -(n as i64) {
                return None;
            }
        }
        Some(self.take(n)?.to_vec())
    }
    fn children(&mut self, bytes: usize, bg: &mut Option<f64>) -> Option<Vec<usize>> {
        let mask = self.take(bytes)?;
        if self.take(bytes)?.iter().any(|&x| x != 0) {
            return None;
        }
        let tile_vals = self.values(bytes * 8 * self.2)?;
        for (i, raw) in tile_vals.chunks_exact(self.2).enumerate() {
            if mask[i / 8] & (1 << (i % 8)) != 0 {
                continue;
            }
            let v = self.decode_scalar(raw)?;
            match *bg {
                None => *bg = Some(v),
                Some(prev) if (prev - v).abs() > 1e-6 => return None,
                _ => {}
            }
        }
        Some(
            (0..bytes * 8)
                .filter(|&i| mask[i / 8] & (1 << (i % 8)) != 0)
                .collect(),
        )
    }
}

pub fn read_dense_grid(data: &[u8], name: Option<&str>) -> Option<DenseGrid> {
    if data.len() > 32 * 1024 * 1024 {
        return None;
    }
    let header = parse_vdb_header(data).ok()?;
    let g = header
        .grids
        .iter()
        .find(|g| name.is_none_or(|n| g.name == n))?;
    let (elem_bytes, root_bg_bytes) = match g.grid_type.as_str() {
        "Tree_float_5_4_3" => (4, 4),
        "Tree_half_5_4_3" => (2, 2),
        "Tree_float_5_4_3_HalfFloat" => (2, 4),
        _ => return None,
    };
    if !matches!(header.file_version, 224 | 225) || !g.instance_parent.is_empty() {
        return None;
    }
    let mut r = Reader(
        data.get(g.grid_pos as usize..g.block_pos as usize)?,
        false,
        elem_bytes,
    );
    let comp = r.word()?;
    if comp > 7 {
        return None;
    }
    let zip_on = (comp & 1) != 0;
    let active_mode = (comp & 2) != 0;
    let blosc_on = (comp & 4) != 0;
    r.1 = zip_on || blosc_on;
    let is_half = elem_bytes == 2;
    let read_scalar_buf =
        |rd: &mut Reader<'_>, n_all: usize, n_active: usize| -> Option<(u8, Vec<u8>)> {
            let flag = rd.take(1)?[0];
            let expected = match flag {
                6 => n_all * elem_bytes,
                0 if active_mode => n_active * elem_bytes,
                1 => elem_bytes,
                _ => return None,
            };
            if expected == 0 {
                if rd.1 && !is_half {
                    let cnt = i64::from_le_bytes(rd.take(8)?.try_into().ok()?);
                    if cnt != 0 {
                        return None;
                    }
                }
                return Some((flag, Vec::new()));
            }
            let buf = if rd.1 {
                let cnt = i64::from_le_bytes(rd.take(8)?.try_into().ok()?);
                if cnt > 0 {
                    let raw_c = rd.take(cnt as usize)?;
                    let v = if blosc_on {
                        crate::blosc::blosc_decompress(raw_c, expected).ok()?
                    } else {
                        zlib_decompress(raw_c, expected).ok()?
                    };
                    if v.len() != expected {
                        return None;
                    }
                    v
                } else if cnt == -(expected as i64) {
                    rd.take(expected)?.to_vec()
                } else {
                    return None;
                }
            } else {
                rd.take(expected)?.to_vec()
            };
            Some((flag, buf))
        };
    let n = r.word()?;
    if n > 128 {
        return None;
    }
    for _ in 0..n {
        r.field()?;
        r.field()?;
        r.field()?;
    }
    if r.field()? != b"UniformScaleMap" {
        return None;
    }
    let scale = r.take(120)?;
    let voxel_size = f64::from_le_bytes(scale[..8].try_into().ok()?);
    if !voxel_size.is_finite()
        || voxel_size <= 0.
        || scale[..8] != scale[8..16]
        || scale[..8] != scale[16..24]
    {
        return None;
    }
    if r.word()? != 1 {
        return None;
    }
    let bg_bytes = r.take(root_bg_bytes)?;
    let bg_root = if root_bg_bytes == 4 {
        let v = f32::from_le_bytes(bg_bytes.try_into().ok()?);
        v.is_finite().then_some(v as f64)?
    } else {
        r.decode_scalar(bg_bytes)?
    };
    if r.word()? != 0 {
        return None;
    }
    let count = r.word()?;
    if !(1..=128).contains(&count) {
        return None;
    }
    let read_children_sc =
        |rd: &mut Reader<'_>, bytes: usize, bg: &mut Option<f64>| -> Option<Vec<usize>> {
            let mask = rd.take(bytes)?;
            if rd.take(bytes)?.iter().any(|&x| x != 0) {
                return None;
            }
            let n_all = bytes * 8;
            let (flag, tile_vals) = read_scalar_buf(rd, n_all, 0)?;
            if flag == 6 {
                for (i, raw) in tile_vals.chunks_exact(elem_bytes).enumerate() {
                    if mask[i / 8] & (1 << (i % 8)) != 0 {
                        continue;
                    }
                    let v = rd.decode_scalar(raw)?;
                    match *bg {
                        None => *bg = Some(v),
                        Some(prev) if (prev - v).abs() > 1e-6 => return None,
                        _ => {}
                    }
                }
            } else if flag == 1 {
                *bg = Some(rd.decode_scalar(&tile_vals)?);
            }
            Some(
                (0..n_all)
                    .filter(|&i| mask[i / 8] & (1 << (i % 8)) != 0)
                    .collect(),
            )
        };
    let mut bg = if comp <= 1 { None } else { Some(bg_root) };
    let mut roots = std::collections::BTreeSet::new();
    let mut remaining = 512usize;
    let mut leaves = vec![];
    let mut lo = [i64::MAX; 3];
    let mut hi = [i64::MIN; 3];
    for _ in 0..count {
        let root = [r.word()? as i32, r.word()? as i32, r.word()? as i32];
        if root.iter().any(|v| v % 4096 != 0) || !roots.insert(root) {
            return None;
        }
        let tiles = if comp <= 1 {
            r.children(4096, &mut bg)?
        } else {
            read_children_sc(&mut r, 4096, &mut bg)?
        };
        remaining = remaining.checked_sub(tiles.len())?;
        for t in tiles {
            let sub = if comp <= 1 {
                r.children(512, &mut bg)?
            } else {
                read_children_sc(&mut r, 512, &mut bg)?
            };
            for s in sub {
                if leaves.len() >= 8192 {
                    return None;
                }
                let mut xyz = [0; 3];
                for i in 0..3 {
                    let b = 2 - i;
                    xyz[i] = i64::from(root[i])
                        + (((t >> (5 * b)) & 31) * 128 + ((s >> (4 * b)) & 15) * 8) as i64;
                    lo[i] = lo[i].min(xyz[i]);
                    hi[i] = hi[i].max(xyz[i] + 8);
                }
                leaves.push((xyz, r.take(64)?));
            }
        }
    }
    if leaves.is_empty() || !r.0.is_empty() {
        return None;
    }
    let background = bg.unwrap_or(0.0);
    let dims = std::array::from_fn(|i| (hi[i] - lo[i]) as usize);
    let origin = std::array::from_fn(|i| (lo[i] as f64 - 0.5) * voxel_size);
    let len = dims.iter().try_fold(1usize, |a, &b| a.checked_mul(b))?;
    if len > 4_194_304 || origin.iter().any(|x: &f64| !x.is_finite()) {
        return None;
    }
    let mut values = vec![background; len];
    r.0 = data.get(g.block_pos as usize..g.end_pos as usize)?;
    for ([a, b, c], mask) in leaves {
        if mask != r.take(64)? {
            return None;
        }
        let n_active: usize = mask.iter().map(|b| b.count_ones() as usize).sum();
        let (flag, block) = if comp <= 1 {
            (6, r.values(512 * elem_bytes)?)
        } else {
            read_scalar_buf(&mut r, 512, n_active)?
        };
        let mut cur_act = 0usize;
        for i in 0..512usize {
            if mask[i / 8] & (1 << (i % 8)) == 0 {
                continue;
            }
            let raw = match flag {
                6 => &block[i * elem_bytes..(i + 1) * elem_bytes],
                0 => {
                    let s = &block[cur_act * elem_bytes..(cur_act + 1) * elem_bytes];
                    cur_act += 1;
                    s
                }
                1 => &block[0..elem_bytes],
                _ => return None,
            };
            let x = (a - lo[0]) as usize + (i >> 6);
            let y = (b - lo[1]) as usize + ((i >> 3) & 7);
            let z = (c - lo[2]) as usize + (i & 7);
            let val = r.decode_scalar(raw)?;
            values[x + dims[0] * (y + dims[1] * z)] = val;
        }
    }
    r.0.is_empty().then_some(DenseGrid {
        dims,
        origin,
        voxel_size,
        background,
        values,
    })
}

pub struct DenseVec3Grid {
    pub dims: [usize; 3],
    pub origin: [f64; 3],
    pub voxel_size: f64,
    pub background: [f32; 3],
    pub values: Vec<[f32; 3]>,
}

/// Bounded decoding for OpenVDB v224/v225 3-component float/half vector grids
/// (`Tree_vec3s_5_4_3` and Mantaflow `Tree_vec3s_5_4_3_HalfFloat`), supporting signed root
/// children and raw/ZIP leaf buffers.
pub fn read_dense_vec3_grid(data: &[u8], name: Option<&str>) -> Option<DenseVec3Grid> {
    if data.len() > 32 * 1024 * 1024 {
        return None;
    }
    let header = parse_vdb_header(data).ok()?;
    let g = header.grids.iter().find(|g| {
        name.is_none_or(|n| g.name == n)
            && matches!(
                g.grid_type.as_str(),
                "Tree_vec3s_5_4_3" | "Tree_vec3s_5_4_3_HalfFloat"
            )
    })?;
    if !matches!(header.file_version, 224 | 225) || !g.instance_parent.is_empty() {
        return None;
    }
    let is_half = g.grid_type == "Tree_vec3s_5_4_3_HalfFloat";
    let elem_bytes = if is_half { 6 } else { 12 };
    let mut r = Reader(
        data.get(g.grid_pos as usize..g.block_pos as usize)?,
        false,
        elem_bytes,
    );
    let comp = r.word()?;
    if comp > 7 {
        return None;
    }
    let zip_on = (comp & 1) != 0;
    let active_mode = (comp & 2) != 0;
    let blosc_on = (comp & 4) != 0;
    r.1 = zip_on || blosc_on;
    let n = r.word()?;
    if n > 128 {
        return None;
    }
    for _ in 0..n {
        r.field()?;
        r.field()?;
        r.field()?;
    }
    if r.field()? != b"UniformScaleMap" {
        return None;
    }
    let scale = r.take(120)?;
    let voxel_size = f64::from_le_bytes(scale[..8].try_into().ok()?);
    if !voxel_size.is_finite()
        || voxel_size <= 0.0
        || scale[..8] != scale[8..16]
        || scale[..8] != scale[16..24]
    {
        return None;
    }
    // RootNode header: numBuffers(u32=1), background(vec3s=12B), num_tiles(u32=0), num_children(u32).
    if r.word()? != 1 {
        return None;
    }
    let bg_raw = r.take(12)?;
    let root_bg = [
        f32::from_le_bytes(bg_raw[0..4].try_into().ok()?),
        f32::from_le_bytes(bg_raw[4..8].try_into().ok()?),
        f32::from_le_bytes(bg_raw[8..12].try_into().ok()?),
    ];
    if r.word()? != 0 {
        return None;
    }
    let count = r.word()?;
    if !(1..=128).contains(&count) {
        return None;
    }

    let decode_vec3 = |raw: &[u8]| -> Option<[f32; 3]> {
        let (x, y, z) = if is_half {
            (
                f16_bits_to_f32(u16::from_le_bytes(raw[0..2].try_into().ok()?)),
                f16_bits_to_f32(u16::from_le_bytes(raw[2..4].try_into().ok()?)),
                f16_bits_to_f32(u16::from_le_bytes(raw[4..6].try_into().ok()?)),
            )
        } else {
            (
                f32::from_le_bytes(raw[0..4].try_into().ok()?),
                f32::from_le_bytes(raw[4..8].try_into().ok()?),
                f32::from_le_bytes(raw[8..12].try_into().ok()?),
            )
        };
        (x.is_finite() && y.is_finite() && z.is_finite()).then_some([x, y, z])
    };
    let read_vec3_buf =
        |rd: &mut Reader<'_>, n_all: usize, n_active: usize| -> Option<(u8, Vec<u8>)> {
            let flag = rd.take(1)?[0];
            let expected = match flag {
                6 => n_all * elem_bytes,
                0 if active_mode => n_active * elem_bytes,
                1 => elem_bytes,
                _ => return None,
            };
            if expected == 0 {
                if rd.1 && !is_half {
                    let cnt = i64::from_le_bytes(rd.take(8)?.try_into().ok()?);
                    if cnt != 0 {
                        return None;
                    }
                }
                return Some((flag, Vec::new()));
            }
            let buf = if rd.1 {
                let cnt = i64::from_le_bytes(rd.take(8)?.try_into().ok()?);
                if cnt > 0 {
                    let raw_c = rd.take(cnt as usize)?;
                    let v = if blosc_on {
                        crate::blosc::blosc_decompress(raw_c, expected).ok()?
                    } else {
                        zlib_decompress(raw_c, expected).ok()?
                    };
                    if v.len() != expected {
                        return None;
                    }
                    v
                } else if cnt == -(expected as i64) {
                    rd.take(expected)?.to_vec()
                } else {
                    return None;
                }
            } else {
                rd.take(expected)?.to_vec()
            };
            Some((flag, buf))
        };
    let read_children_vec3 =
        |rd: &mut Reader<'_>, bytes: usize, bg: &mut Option<[f32; 3]>| -> Option<Vec<usize>> {
            let mask = rd.take(bytes)?;
            let val_mask = rd.take(bytes)?;
            if val_mask.iter().any(|&x| x != 0) {
                return None;
            }
            let n_all = bytes * 8;
            let (flag, tile_vals) = read_vec3_buf(rd, n_all, 0)?;
            if flag == 6 {
                for (i, raw) in tile_vals.chunks_exact(elem_bytes).enumerate() {
                    if mask[i / 8] & (1 << (i % 8)) != 0 {
                        continue;
                    }
                    let v = decode_vec3(raw)?;
                    match *bg {
                        None => *bg = Some(v),
                        Some(p) if (0..3).any(|k| (p[k] - v[k]).abs() > 1e-6) => return None,
                        _ => {}
                    }
                }
            } else if flag == 1 {
                *bg = Some(decode_vec3(&tile_vals)?);
            }
            Some(
                (0..n_all)
                    .filter(|&i| mask[i / 8] & (1 << (i % 8)) != 0)
                    .collect(),
            )
        };

    let mut bg = Some(root_bg);
    let mut roots = std::collections::BTreeSet::new();
    let mut leaves = Vec::new();
    let mut lo = [i64::MAX; 3];
    let mut hi = [i64::MIN; 3];
    for _ in 0..count {
        let root = [r.word()? as i32, r.word()? as i32, r.word()? as i32];
        if root.iter().any(|v| v % 4096 != 0) || !roots.insert(root) {
            return None;
        }
        for t in read_children_vec3(&mut r, 4096, &mut bg)? {
            for s in read_children_vec3(&mut r, 512, &mut bg)? {
                if leaves.len() >= 8192 {
                    return None;
                }
                let mut xyz = [0i64; 3];
                for i in 0..3 {
                    let b = 2 - i;
                    xyz[i] = i64::from(root[i])
                        + (((t >> (5 * b)) & 31) * 128 + ((s >> (4 * b)) & 15) * 8) as i64;
                    lo[i] = lo[i].min(xyz[i]);
                    hi[i] = hi[i].max(xyz[i] + 8);
                }
                leaves.push((xyz, r.take(64)?));
            }
        }
    }
    if leaves.is_empty() || !r.0.is_empty() {
        return None;
    }
    let background = bg.unwrap_or([0.0; 3]);
    let dims = std::array::from_fn(|i| (hi[i] - lo[i]) as usize);
    let origin = std::array::from_fn(|i| (lo[i] as f64 - 0.5) * voxel_size);
    let len = dims.iter().try_fold(1usize, |a, &b| a.checked_mul(b))?;
    if len > 2_097_152 || origin.iter().any(|x: &f64| !x.is_finite()) {
        return None;
    }
    let mut values = vec![background; len];
    r.0 = data.get(g.block_pos as usize..g.end_pos as usize)?;
    for ([a, b, c], mask) in leaves {
        if mask != r.take(64)? {
            return None;
        }
        let n_active: usize = mask.iter().map(|b| b.count_ones() as usize).sum();
        let (flag, block) = read_vec3_buf(&mut r, 512, n_active)?;
        let mut cur_act = 0usize;
        for i in 0..512usize {
            let is_on = mask[i / 8] & (1 << (i % 8)) != 0;
            if !is_on {
                continue;
            }
            let raw = match flag {
                6 => &block[i * elem_bytes..(i + 1) * elem_bytes],
                0 => {
                    let s = &block[cur_act * elem_bytes..(cur_act + 1) * elem_bytes];
                    cur_act += 1;
                    s
                }
                1 => &block[0..elem_bytes],
                _ => return None,
            };
            let x = (a - lo[0]) as usize + (i >> 6);
            let y = (b - lo[1]) as usize + ((i >> 3) & 7);
            let z = (c - lo[2]) as usize + (i & 7);
            values[x + dims[0] * (y + dims[1] * z)] = decode_vec3(raw)?;
        }
    }
    r.0.is_empty().then_some(DenseVec3Grid {
        dims,
        origin,
        voxel_size,
        background,
        values,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_scalar_and_nonzero_background_decode() {
        let one_half = 0x3800u16.to_le_bytes(); // 0.5 in IEEE 754 binary16
        let r = Reader(&[], false, 2);
        assert_eq!(r.decode_scalar(&one_half), Some(0.5));
        let mut child_buf = Vec::new();
        child_buf.extend_from_slice(&[1u8, 0, 0, 0]); // mask: child 0 active (not checked for bg)
        child_buf.extend_from_slice(&[0u8; 4]); // value mask: none
        child_buf.push(6); // raw value flag
        for _ in 0..32 {
            child_buf.extend_from_slice(&one_half);
        }
        let mut rc = Reader(&child_buf, false, 2);
        let mut bg = None;
        let idx = rc.children(4, &mut bg).unwrap();
        assert_eq!(idx, vec![0]);
        assert_eq!(bg, Some(0.5));
    }

    #[test]
    fn decodes_real_blender_522_smoke_vdb_density_and_velocity() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let p = root.join("tests").join("ref_smoke_522.vdb");
        if !p.exists() {
            return;
        }
        let data = std::fs::read(&p).unwrap();
        let d = read_dense_grid(&data, Some("density")).expect("decode density Blosc1 HalfFloat");
        assert!(
            d.values.iter().any(|&v| v > 0.01),
            "expected nonzero smoke density"
        );
        assert!(d.dims.iter().all(|&x| x >= 8));
        let v = read_dense_vec3_grid(&data, Some("velocity"))
            .expect("decode velocity Blosc1 HalfFloat");
        assert!(v.dims.iter().all(|&x| x >= 8));
    }
}

#[path = "codex_volumes/point_data.rs"]
mod point_data;
pub use point_data::{read_point_data_grid,PointDataGrid,PointDataBudget,PointDataRef,PointLeafBlock,PointAttribute,PointAttributeValues};
#[path = "codex_volumes/gpu_stream.rs"]
mod gpu_stream;
pub use gpu_stream::{SparseAffineStream,SparseStreamBudget,SparseStreamStats,SparseTileRef,SparseLeafRef};
#[path = "codex_volumes/manta_cache.rs"]
pub mod manta_cache;
#[path = "codex_volumes/bphys_cache.rs"]
pub mod bphys_cache;
#[path = "codex_volumes/sparse_io.rs"]
mod sparse_io;
pub use sparse_io::{SparseArchiveGrid, SparseEncoding, FrustumTransform, SparseGridInstance, write_sparse_archive, write_sparse_archive_with_instances,write_sparse_archive_with_points};

/// Index-space sparse tree. Each tile covers [origin, origin + side) on all axes.
/// Absent keys resolve to the root background, including negative coordinates.
pub struct SparseGrid<const N: usize, T = f32> {
    /// Length of the first transformed basis vector; use the matrix for anisotropic grids.
    pub voxel_size: f64,
    /// Row-vector convention. If a frustum is present this is the secondary affine part only.
    pub index_to_world: [[f64;4];4],
    pub frustum: Option<FrustumTransform>,
    /// Typed grid metadata, wire payloads in little-endian OpenVDB encoding.
    pub metadata: std::collections::BTreeMap<String,(String,Vec<u8>)>,
    pub background: [T; N],
    pub compression: u32,
    tiles: std::collections::BTreeMap<(i32, [i32; 3]), ([T; N], bool)>,
    leaves: std::collections::BTreeMap<[i32; 3], ([u8; 64], Vec<[T; N]>)>,
}
impl<const N: usize,T:Copy> SparseGrid<N,T> {
    /// Active tiles are single regions (never expanded); active leaf voxels have side 1.
    pub fn active_regions(&self)->impl Iterator<Item=([i32;3],i32,[T;N])> + '_{
        let tiles=self.tiles.iter().filter_map(|(&(s,p),&(v,on))|on.then_some((p,s,v)));
        let voxels=self.leaves.iter().flat_map(|(&p,(mask,vals))|{
            vals.iter().enumerate().filter_map(move |(i,&v)|bit(mask,i).then(||([p[0]+((i>>6)&7) as i32,p[1]+((i>>3)&7) as i32,p[2]+(i&7) as i32],1,v)))
        });
        tiles.chain(voxels)
    }

    pub fn leaf_count(&self) -> usize {
        self.leaves.len()
    }
    pub fn sample(&self, p: [i32; 3]) -> ([T; N], bool) {
        let base = |size: i32| p.map(|v| v.div_euclid(size) * size);
        if let Some((mask, v)) = self.leaves.get(&base(8)) {
            let i = ((p[0] & 7) * 64 + (p[1] & 7) * 8 + (p[2] & 7)) as usize;
            return (v[i], mask[i / 8] & (1 << (i % 8)) != 0);
        }
        for size in [8, 128, 4096] {
            if let Some(&v) = self.tiles.get(&(size, base(size))) {
                return v;
            }
        }
        (self.background, false)
    }
}
trait Scalar:Copy+Default+PartialEq {
    const WIDTH:usize;
    const BOOL:bool=false;
    fn accepts(n:usize,tag:&str)->bool;
    fn neg(self)->Self;
    fn decode(b:&[u8])->Option<Self>;
}
impl Scalar for f32{
    const WIDTH:usize=4;
    fn accepts(n:usize,tag:&str)->bool{matches!((n,tag),(1,"Tree_float_5_4_3"|"Tree_float_5_4_3_HalfFloat")|(3,"Tree_vec3s_5_4_3"|"Tree_vec3s_5_4_3_HalfFloat"))}
    fn neg(self)->Self{-self}
    fn decode(b:&[u8])->Option<Self>{let v=if b.len()==2{f16_bits_to_f32(u16::from_le_bytes(b.try_into().ok()?))}else{f32::from_le_bytes(b.try_into().ok()?)};v.is_finite().then_some(v)}
}
macro_rules! signed{($t:ty,$tag:literal)=>{impl Scalar for $t{
    const WIDTH:usize=std::mem::size_of::<$t>();fn accepts(n:usize,tag:&str)->bool{n==1&&tag==$tag}
    fn neg(self)->Self{self.wrapping_neg()}fn decode(b:&[u8])->Option<Self>{Some(Self::from_le_bytes(b.try_into().ok()?))}
}}}
impl Scalar for i32{
    const WIDTH:usize=4;
    fn accepts(n:usize,tag:&str)->bool{matches!((n,tag),(1,"Tree_int32_5_4_3")|(3,"Tree_vec3i_5_4_3"))}
    fn neg(self)->Self{self.wrapping_neg()}fn decode(b:&[u8])->Option<Self>{Some(Self::from_le_bytes(b.try_into().ok()?))}
}
impl Scalar for f64{
    const WIDTH:usize=8;
    fn accepts(n:usize,tag:&str)->bool{matches!((n,tag),(1,"Tree_double_5_4_3"|"Tree_double_5_4_3_HalfFloat")|(3,"Tree_vec3d_5_4_3"|"Tree_vec3d_5_4_3_HalfFloat"))}
    fn neg(self)->Self{-self}
    fn decode(b:&[u8])->Option<Self>{let v=if b.len()==2{f16_bits_to_f32(u16::from_le_bytes(b.try_into().ok()?)) as f64}else{f64::from_le_bytes(b.try_into().ok()?)};v.is_finite().then_some(v)}
}
signed!(i64,"Tree_int64_5_4_3");
impl Scalar for bool{
    const WIDTH:usize=1;const BOOL:bool=true;fn accepts(n:usize,tag:&str)->bool{n==1&&tag=="Tree_bool_5_4_3"}
    fn neg(self)->Self{!self}fn decode(b:&[u8])->Option<Self>{match b{[0]=>Some(false),[1]=>Some(true),_=>None}}
}
fn sparse_value<const N:usize,T:Scalar>(bytes:&[u8])->Option<[T;N]>{
    if N==0 || bytes.is_empty() || bytes.len()%N!=0{return None}
    let mut v=[T::default();N];for (dst,b) in v.iter_mut().zip(bytes.chunks_exact(bytes.len()/N)){*dst=T::decode(b)?;}Some(v)
}
fn bit(mask: &[u8], i: usize) -> bool {
    mask[i / 8] & (1 << (i % 8)) != 0
}
fn sparse_values<const N: usize,T:Scalar>(
    r: &mut Reader<'_>,
    grid: &SparseGrid<N,T>,
    active: &[u8],
) -> Option<Vec<[T; N]>> {
    let n = active.len() * 8;
    let flag = r.take(1)?[0];
    let bg = grid.background;
    let size = r.2 * N;
    let negative = bg.map(Scalar::neg);
    let mut off = [bg, bg];
    match flag {
        0 | 6 => {}
        1 => off[0] = negative,
        2 | 4 | 5 => {
            off[0] = sparse_value(r.take(T::WIDTH*N)?)?;
            if flag == 5 {
                off[1] = sparse_value(r.take(T::WIDTH*N)?)?
            }
        }
        3 => off[0] = negative,
        _ => return None,
    }
    let selector = if (3..=5).contains(&flag) {
        Some(r.take(active.len())?)
    } else {
        None
    };
    let full = flag == 6 || grid.compression & 2 == 0;
    let count = if full {
        n
    } else {
        active.iter().map(|b| b.count_ones() as usize).sum()
    };
    let len = count * size;
    let bytes = if len == 0 && r.2 == 2 { Vec::new() } else if grid.compression & 5 != 0 {
        let compressed = i64::from_le_bytes(r.take(8)?.try_into().ok()?);
        if compressed == -(len as i64) {
            r.take(len)?.to_vec()
        } else if compressed > 0 {
            let src = r.take(compressed as usize)?;
            if grid.compression & 4 != 0 {
                crate::blosc::blosc_decompress(src, len).ok()?
            } else {
                zlib_decompress(src, len).ok()?
            }
        } else {
            return None;
        }
    } else {
        r.take(len)?.to_vec()
    };
    if bytes.len() != len {
        return None;
    }
    let mut chunks = bytes.chunks_exact(size);
    (0..n)
        .map(|i| {
            if full || bit(active, i) {
                sparse_value(chunks.next()?)
            } else {
                Some(off[usize::from(selector.is_some_and(|s| bit(s, i)))])
            }
        })
        .collect()
}
/// Bounded 5/4/3 float or vec3s decoding. Memory depends on stored leaves and tiles.
pub fn read_sparse_grid<const N: usize>(data: &[u8], name: &str) -> Option<SparseGrid<N>> {
    let g=read_typed(data,name)?;g.frustum.is_none().then_some(g)
}
/// Opt-in to nonlinear float/vec3 grids. Use position_to_world/index, never the affine field alone.
pub fn read_sparse_mapped_grid<const N:usize>(data:&[u8],name:&str)->Option<SparseGrid<N>>{read_typed(data,name)}
/// Full double or Vec3d without f32 narrowing; nonlinear maps require opt-in.
pub fn read_sparse_f64<const N:usize>(data:&[u8],name:&str)->Option<SparseGrid<N,f64>>{let g=read_typed(data,name)?;g.frustum.is_none().then_some(g)}
pub fn read_sparse_mapped_f64<const N:usize>(data:&[u8],name:&str)->Option<SparseGrid<N,f64>>{read_typed(data,name)}
/// Three signed integer components (preserve i32 extrema).
pub fn read_sparse_vec3i(data:&[u8],name:&str)->Option<SparseGrid<3,i32>>{let g=read_typed(data,name)?;g.frustum.is_none().then_some(g)}
/// Read integer fields without converting to floating point (including 64-bit IDs).
pub fn read_sparse_i32(data:&[u8],name:&str)->Option<SparseGrid<1,i32>>{let g=read_typed(data,name)?;g.frustum.is_none().then_some(g)}
pub fn read_sparse_i64(data:&[u8],name:&str)->Option<SparseGrid<1,i64>>{let g=read_typed(data,name)?;g.frustum.is_none().then_some(g)}
/// Reads bool values and active bits separately, including inactive true voxels.
pub fn read_sparse_bool(data:&[u8],name:&str)->Option<SparseGrid<1,bool>>{let g=read_typed(data,name)?;g.frustum.is_none().then_some(g)}
fn read_typed<const N:usize,T:Scalar>(data:&[u8],name:&str)->Option<SparseGrid<N,T>>{
    if data.len() > 256 * 1024 * 1024 {
        return None;
    }
    let h = parse_vdb_header(data).ok()?;
    let g = h.grids.iter().find(|g| g.name == name)?;
    if !matches!(h.file_version, 224 | 225)
        || !T::accepts(N,&g.grid_type)
    {
        return None;
    }
    let body_end=if g.instance_parent.is_empty(){g.block_pos}else{g.end_pos};
    let mut r = Reader(
        data.get(g.grid_pos as usize..body_end as usize)?,
        false,
        if g.grid_type.ends_with("_HalfFloat") {2} else {T::WIDTH},
    );
    let compression = r.word()?;
    let meta = r.word()?;
    if compression > 7 || compression & 5 == 5 || meta > 128 {
        return None;
    }
    let mut metadata=std::collections::BTreeMap::new();
    for _ in 0..meta {
        let key=std::str::from_utf8(r.field()?).ok()?.to_owned();
        let ty=std::str::from_utf8(r.field()?).ok()?.to_owned();
        let raw=r.field()?;
        if raw.len()>8*1024*1024 || metadata.insert(key,(ty,raw.to_vec())).is_some() {return None}
    }
    let (index_to_world,frustum) = sparse_io::decode_transform(&mut r)?;
    let voxel_size=index_to_world[0][..3].iter().map(|x|x*x).sum::<f64>().sqrt();
    if !g.instance_parent.is_empty(){
        if !r.0.is_empty(){return None}
        // Resolve tree aliases independently from the instance's metadata/transform.
        // Validate exact type and reject alias cycles, missing parents and excessive depth.
        let mut source=g;let mut seen=std::collections::BTreeSet::new();
        while !source.instance_parent.is_empty(){
            if !seen.insert(source.name.as_str())||seen.len()>64{return None}
            source=h.grids.iter().find(|x|x.name==source.instance_parent)?;
            if source.grid_type!=g.grid_type{return None}
        }
        let mut tree=read_typed(data,&source.name)?;
        tree.index_to_world=index_to_world;tree.frustum=frustum;tree.voxel_size=voxel_size;tree.metadata=metadata;
        return Some(tree)
    }
    if r.word()? != 1 {return None}
    let background = sparse_value(r.take(N * T::WIDTH)?)?;
    let mut tree = SparseGrid {
        voxel_size,
        index_to_world,
        frustum,
        metadata,
        compression,
        background,
        tiles: Default::default(),
        leaves: Default::default(),
    };
    let tiles = r.word()?;
    let roots = r.word()?;
    if tiles > 65536 || roots > 1024 {
        return None;
    }
    let coord = |r: &mut Reader<'_>| Some([r.word()? as i32, r.word()? as i32, r.word()? as i32]);
    for _ in 0..tiles {
        let p = coord(&mut r)?;
        let val = sparse_value(r.take(N * T::WIDTH)?)?;
        let on = r.take(1)?[0] != 0;
        if p.iter().any(|x| x % 4096 != 0) || tree.tiles.insert((4096, p), (val, on)).is_some() {
            return None;
        }
    }
    let mut leaves = vec![];
    let mut remaining = 2048usize;
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..roots {
        let root = coord(&mut r)?;
        if root.iter().any(|x| x % 4096 != 0)
            || !seen.insert(root)
            || tree.tiles.contains_key(&(4096, root))
        {
            return None;
        }
        let mut stack = vec![(root, 5usize, 128)];
        while let Some((base, bits, side)) = stack.pop() {
            remaining = remaining.checked_sub(1)?;
            let n = 1usize << (bits * 3);
            let child = r.take(n / 8)?;
            let active = r.take(n / 8)?;
            let vals = sparse_values(&mut r, &tree, active)?;
            let mut next = vec![];
            for (i, v) in vals.into_iter().enumerate() {
                let on = bit(active, i);
                let p = std::array::from_fn(|j| {
                    base[j] + side * (((i >> (bits * (2 - j))) & ((1 << bits) - 1)) as i32)
                });
                if bit(child, i) {
                    if on {
                        return None;
                    }
                    if bits == 5 {
                        next.push((p, 4, 8))
                    } else {
                        if leaves.len() >= 8192 {
                            return None;
                        }
                        leaves.push((p, <[u8; 64]>::try_from(r.take(64)?).ok()?));
                    }
                } else if on || v != background {
                    if tree.tiles.len() >= 262144 {
                        return None;
                    }
                    tree.tiles.insert((side, p), (v, on));
                }
            }
            stack.extend(next.into_iter().rev());
        }
    }
    if !r.0.is_empty() {
        return None;
    }
    r.0 = data.get(g.block_pos as usize..g.end_pos as usize)?;
    for (p, mask) in leaves {
        if r.take(64)? != mask {
            return None;
        }
        let vals = if T::BOOL {
            if coord(&mut r)? != p{return None}
            let values=r.take(64)?;
            (0..512).map(|i|Some([T::decode(&[u8::from(bit(values,i))])?;N])).collect::<Option<Vec<_>>>()?
        }else{sparse_values(&mut r, &tree, &mask)?};
        tree.leaves.insert(p, (mask, vals));
    }
    r.0.is_empty().then_some(tree)
}
