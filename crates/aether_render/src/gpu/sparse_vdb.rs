//! Native Vulkan sparse OpenVDB streaming consumer built strictly on A4's read-only
//! `aether_io::vdb_dense::SparseAffineStream` contract (`docs/CODEX_GEMINI_VDB_INTERFACE_W2.md`).
//!
//! Guarantees:
//! - Zero dense `side^3` tile expansion (tiles 8/128/4096 remain single records).
//! - Zero Rust-struct transmuting/casting into WGSL (`#![forbid(unsafe_code)]`, explicit LE packing).
//! - Separate GPU VRAM byte budget (`GpuSparseBudget::max_gpu_bytes`) vs CPU `source_bytes`.
//! - Activity bitmask preserved distinctly from voxel value (including inactive non-background
//!   leaf values and active equal-to-background voxels).
//! - V1 supports affine `f32` grids (`N = 1` scalar and `N = 3` vec3s); non-affine frustums and
//!   singular transforms are rejected explicitly by `SparseGrid::affine_stream_view`.

use super::{cached_compute_pipeline, vulkan_device};
use aether_io::vdb_dense::{SparseAffineStream, SparseStreamStats};
use std::sync::OnceLock;
use wgpu::util::DeviceExt;

const LEVEL_LEAF: u32 = 0;
const LEVEL_TILE_8: u32 = 1;
const LEVEL_TILE_128: u32 = 2;
const LEVEL_TILE_4096: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuSparseBudget {
    pub max_tiles: usize,
    pub max_leaf_blocks: usize,
    pub max_source_bytes: usize,
    pub max_gpu_bytes: usize,
}

impl Default for GpuSparseBudget {
    fn default() -> Self {
        Self {
            max_tiles: 262_144,
            max_leaf_blocks: 8_192,
            max_source_bytes: 64 * 1024 * 1024,
            max_gpu_bytes: 128 * 1024 * 1024,
        }
    }
}

/// Explicitly packed CPU staging buffers ready for Vulkan storage-buffer upload.
#[derive(Debug, Clone)]
pub struct GpuSparseVdb {
    pub channels: u32,
    pub background: [f32; 4],
    /// Row-vector affine matrices converted from f64 (`p_idx = [p, 1] * world_to_index`).
    pub index_to_world: [[f32; 4]; 4],
    pub world_to_index: [[f32; 4]; 4],
    pub stats: SparseStreamStats,
    pub hash_mask: u32,
    pub gpu_bytes: usize,
    /// Open-addressed hash table: `4 * u32` per slot (`kx, ky, kz, (level << 28) | (idx + 1)`).
    hash_table_bytes: Vec<u8>,
    /// Tiles: `32` bytes per tile (`[ox, oy, oz, side, active_u32, v0, v1, v2]`).
    tiles_bytes: Vec<u8>,
    /// Leaf headers: `80` bytes per leaf (`[ox, oy, oz, val_ofs, mask[0..16]]`).
    leaf_headers_bytes: Vec<u8>,
    /// Leaf values: `512 * channels * 4` bytes per leaf, OpenVDB x-major (`x*64 + y*8 + z`).
    leaf_values_bytes: Vec<u8>,
}

fn push_u32(dst: &mut Vec<u8>, v: u32) {
    dst.extend_from_slice(&v.to_le_bytes());
}

fn push_i32(dst: &mut Vec<u8>, v: i32) {
    dst.extend_from_slice(&v.to_le_bytes());
}

fn push_f32(dst: &mut Vec<u8>, v: f32) {
    dst.extend_from_slice(&v.to_le_bytes());
}

fn hash_key(level: u32, key: [i32; 3]) -> u32 {
    let mut h = (key[0] as u32).wrapping_mul(73_856_093);
    h ^= (key[1] as u32).wrapping_mul(19_349_663);
    h ^= (key[2] as u32).wrapping_mul(83_492_791);
    h ^= level.wrapping_mul(2_654_435_761);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h
}

fn mat_f64_to_f32(m: &[[f64; 4]; 4]) -> Result<[[f32; 4]; 4], String> {
    let mut out = [[0.0f32; 4]; 4];
    for r in 0..4 {
        for c in 0..4 {
            let v = m[r][c] as f32;
            if !v.is_finite() {
                return Err("sparse_vdb: non-finite matrix entry after f32 conversion".into());
            }
            out[r][c] = v;
        }
    }
    let a = out[0];
    let b = out[1];
    let c = out[2];
    let det = a[0] * (b[1] * c[2] - b[2] * c[1])
        - a[1] * (b[0] * c[2] - b[2] * c[0])
        + a[2] * (b[0] * c[1] - b[1] * c[0]);
    if !det.is_finite() || det.abs() < 1e-18 {
        return Err("sparse_vdb: transform becomes singular in f32".into());
    }
    Ok(out)
}

fn insert_slot(table: &mut [u32], mask: u32, level: u32, origin: [i32; 3], idx_plus_1: u32) -> Result<(), String> {
    if idx_plus_1 == 0 || idx_plus_1 >= (1 << 28) {
        return Err("sparse_vdb: record index overflow".into());
    }
    let tag = (level << 28) | idx_plus_1;
    let mut slot = hash_key(level, origin) & mask;
    for _ in 0..=mask {
        let base = (slot as usize) * 4;
        if table[base + 3] == 0 {
            table[base] = origin[0] as u32;
            table[base + 1] = origin[1] as u32;
            table[base + 2] = origin[2] as u32;
            table[base + 3] = tag;
            return Ok(());
        }
        slot = (slot + 1) & mask;
    }
    Err("sparse_vdb: hash table full".into())
}

impl GpuSparseVdb {
    /// Pack a validated A4 `SparseAffineStream<N, f32>` (`N = 1` or `N = 3`) into explicit GPU
    /// buffers without expanding any tile or transmuting Rust structs.
    pub fn from_stream<const N: usize>(
        stream: &SparseAffineStream<'_, N, f32>,
        budget: GpuSparseBudget,
    ) -> Result<Self, String> {
        if N != 1 && N != 3 {
            return Err(format!("sparse_vdb: V1 supports N=1 or N=3 f32 grids, got N={N}"));
        }
        let stats = stream.stats();
        if stats.tiles > budget.max_tiles
            || stats.leaf_blocks > budget.max_leaf_blocks
            || stats.source_bytes > budget.max_source_bytes
        {
            return Err("sparse_vdb: stream exceeds caller record/source budget".into());
        }
        let total_records = stats
            .tiles
            .checked_add(stats.leaf_blocks)
            .ok_or("sparse_vdb: record count overflow")?;
        let hash_cap = total_records
            .checked_mul(2)
            .ok_or("sparse_vdb: hash capacity overflow")?
            .max(1)
            .next_power_of_two();
        if hash_cap > (1 << 24) {
            return Err("sparse_vdb: hash table exceeds V1 bound".into());
        }
        let hash_bytes = hash_cap.checked_mul(16).ok_or("sparse_vdb: byte overflow")?;
        let tiles_bytes_len = stats.tiles.max(1).checked_mul(32).ok_or("sparse_vdb: byte overflow")?;
        let leaf_hdr_len = stats.leaf_blocks.max(1).checked_mul(80).ok_or("sparse_vdb: byte overflow")?;
        let leaf_val_floats = stats
            .leaf_blocks
            .checked_mul(512 * N)
            .ok_or("sparse_vdb: leaf value overflow")?
            .max(1);
        let leaf_val_len = leaf_val_floats.checked_mul(4).ok_or("sparse_vdb: byte overflow")?;
        let params_len = 160usize;
        let gpu_bytes = hash_bytes
            .checked_add(tiles_bytes_len)
            .and_then(|v| v.checked_add(leaf_hdr_len))
            .and_then(|v| v.checked_add(leaf_val_len))
            .and_then(|v| v.checked_add(params_len))
            .ok_or("sparse_vdb: gpu byte overflow")?;
        if gpu_bytes > budget.max_gpu_bytes {
            return Err(format!(
                "sparse_vdb: packed gpu bytes ({gpu_bytes}) exceed max_gpu_bytes ({})",
                budget.max_gpu_bytes
            ));
        }

        let index_to_world = mat_f64_to_f32(stream.index_to_world())?;
        let world_to_index = mat_f64_to_f32(stream.world_to_index())?;

        let bg_slice = stream.background();
        let mut background = [0.0f32; 4];
        for c in 0..N {
            if !bg_slice[c].is_finite() {
                return Err("sparse_vdb: non-finite background value".into());
            }
            background[c] = bg_slice[c];
        }

        let hash_mask = (hash_cap - 1) as u32;
        let mut hash_slots = vec![0u32; hash_cap * 4];
        let mut tiles_bytes = Vec::with_capacity(tiles_bytes_len);
        for (idx, tile) in stream.tiles().enumerate() {
            let level = match tile.side {
                8 => LEVEL_TILE_8,
                128 => LEVEL_TILE_128,
                4096 => LEVEL_TILE_4096,
                other => return Err(format!("sparse_vdb: unsupported tile side {other}")),
            };
            let mut vals = [0.0f32; 3];
            for c in 0..N {
                if !tile.value[c].is_finite() {
                    return Err("sparse_vdb: non-finite tile value".into());
                }
                vals[c] = tile.value[c];
            }
            push_i32(&mut tiles_bytes, tile.origin[0]);
            push_i32(&mut tiles_bytes, tile.origin[1]);
            push_i32(&mut tiles_bytes, tile.origin[2]);
            push_i32(&mut tiles_bytes, tile.side);
            push_u32(&mut tiles_bytes, u32::from(tile.active));
            push_f32(&mut tiles_bytes, vals[0]);
            push_f32(&mut tiles_bytes, vals[1]);
            push_f32(&mut tiles_bytes, vals[2]);
            insert_slot(&mut hash_slots, hash_mask, level, tile.origin, (idx + 1) as u32)?;
        }
        if stats.tiles == 0 {
            tiles_bytes.resize(32, 0);
        }

        let mut leaf_headers_bytes = Vec::with_capacity(leaf_hdr_len);
        let mut leaf_values_bytes = Vec::with_capacity(leaf_val_len);
        let mut val_ofs: u32 = 0;
        for (idx, leaf) in stream.leaf_blocks().enumerate() {
            if leaf.values.len() != 512 {
                return Err("sparse_vdb: leaf block must contain exactly 512 values".into());
            }
            push_i32(&mut leaf_headers_bytes, leaf.origin[0]);
            push_i32(&mut leaf_headers_bytes, leaf.origin[1]);
            push_i32(&mut leaf_headers_bytes, leaf.origin[2]);
            push_u32(&mut leaf_headers_bytes, val_ofs);
            for chunk in leaf.active_mask.chunks_exact(4) {
                let word = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                push_u32(&mut leaf_headers_bytes, word);
            }
            for v in leaf.values {
                for &x in v {
                    if !x.is_finite() {
                        return Err("sparse_vdb: non-finite leaf voxel value".into());
                    }
                    push_f32(&mut leaf_values_bytes, x);
                }
            }
            val_ofs = val_ofs
                .checked_add((512 * N) as u32)
                .ok_or("sparse_vdb: leaf payload offset overflow")?;
            insert_slot(&mut hash_slots, hash_mask, LEVEL_LEAF, leaf.origin, (idx + 1) as u32)?;
        }
        if stats.leaf_blocks == 0 {
            leaf_headers_bytes.resize(80, 0);
            leaf_values_bytes.resize(4, 0);
        }

        let mut hash_table_bytes = Vec::with_capacity(hash_bytes);
        for w in hash_slots {
            push_u32(&mut hash_table_bytes, w);
        }

        Ok(Self {
            channels: N as u32,
            background,
            index_to_world,
            world_to_index,
            stats,
            hash_mask,
            gpu_bytes,
            hash_table_bytes,
            tiles_bytes,
            leaf_headers_bytes,
            leaf_values_bytes,
        })
    }

    fn pack_params(&self, count: u32, mode: u32) -> Vec<u8> {
        let mut out = Vec::with_capacity(160);
        for c in self.background {
            push_f32(&mut out, c);
        }
        for row in self.world_to_index {
            for x in row {
                push_f32(&mut out, x);
            }
        }
        for row in self.index_to_world {
            for x in row {
                push_f32(&mut out, x);
            }
        }
        push_u32(&mut out, self.hash_mask);
        push_u32(&mut out, self.channels);
        push_u32(&mut out, count);
        push_u32(&mut out, mode);
        out
    }
}

const SPARSE_QUERY_WGSL: &str = r#"
struct Params {
    background: vec4f,
    w2i_0: vec4f,
    w2i_1: vec4f,
    w2i_2: vec4f,
    w2i_3: vec4f,
    i2w_0: vec4f,
    i2w_1: vec4f,
    i2w_2: vec4f,
    i2w_3: vec4f,
    hash_mask: u32,
    channels: u32,
    count: u32,
    mode: u32,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> hash_table: array<vec4u>;
@group(0) @binding(2) var<storage, read> tiles: array<vec4u>;
@group(0) @binding(3) var<storage, read> leaf_headers: array<u32>;
@group(0) @binding(4) var<storage, read> leaf_values: array<f32>;
@group(0) @binding(5) var<storage, read> queries: array<vec4u>;
@group(0) @binding(6) var<storage, read_write> results: array<vec4f>;

fn floor_div_i32(v: i32, s: i32) -> i32 {
    let q = v / s;
    let r = v - q * s;
    return select(q - 1, q, r >= 0);
}

fn hash_key(level: u32, key: vec3i) -> u32 {
    var h = (bitcast<u32>(key.x)) * 73856093u;
    h = h ^ ((bitcast<u32>(key.y)) * 19349663u);
    h = h ^ ((bitcast<u32>(key.z)) * 83492791u);
    h = h ^ (level * 2654435761u);
    h = h ^ (h >> 16u);
    h = h * 0x7feb352du;
    h = h ^ (h >> 15u);
    return h;
}

fn lookup_slot(level: u32, origin: vec3i) -> u32 {
    let mask = params.hash_mask;
    let want_tag = level << 28u;
    let ox = bitcast<u32>(origin.x);
    let oy = bitcast<u32>(origin.y);
    let oz = bitcast<u32>(origin.z);
    var slot = hash_key(level, origin) & mask;
    for (var step = 0u; step <= mask; step = step + 1u) {
        let e = hash_table[slot];
        if (e.w == 0u) {
            return 0u;
        }
        if (e.x == ox && e.y == oy && e.z == oz && ((e.w & 0xf0000000u) == want_tag)) {
            return e.w & 0x0fffffffu;
        }
        slot = (slot + 1u) & mask;
    }
    return 0u;
}

fn sample_sparse_index(p: vec3i) -> vec4f {
    // Level 0: Leaf 8x8x8 (OpenVDB x-major: x*64 + y*8 + z). Inactive non-background values are preserved.
    let o8 = vec3i(floor_div_i32(p.x, 8) * 8, floor_div_i32(p.y, 8) * 8, floor_div_i32(p.z, 8) * 8);
    let leaf_hit = lookup_slot(0u, o8);
    if (leaf_hit != 0u) {
        let idx = leaf_hit - 1u;
        let base = idx * 20u;
        let vox = u32((p.x - o8.x) * 64 + (p.y - o8.y) * 8 + (p.z - o8.z));
        let mask_word = leaf_headers[base + 4u + (vox >> 5u)];
        let is_on = ((mask_word >> (vox & 31u)) & 1u) != 0u;
        let vo = leaf_headers[base + 3u] + vox * params.channels;
        var out = vec4f(0.0, 0.0, 0.0, select(0.0, 1.0, is_on));
        out.x = leaf_values[vo];
        if (params.channels == 3u) {
            out.y = leaf_values[vo + 1u];
            out.z = leaf_values[vo + 2u];
        }
        return out;
    }
    // Levels 1..3: tiles of side 8, 128, 4096 (never expanded).
    let t8 = lookup_slot(1u, o8);
    if (t8 != 0u) {
        let w = tiles[(t8 - 1u) * 2u + 1u];
        return vec4f(bitcast<f32>(w.y), bitcast<f32>(w.z), bitcast<f32>(w.w), select(0.0, 1.0, w.x != 0u));
    }
    let o128 = vec3i(floor_div_i32(p.x, 128) * 128, floor_div_i32(p.y, 128) * 128, floor_div_i32(p.z, 128) * 128);
    let t128 = lookup_slot(2u, o128);
    if (t128 != 0u) {
        let w = tiles[(t128 - 1u) * 2u + 1u];
        return vec4f(bitcast<f32>(w.y), bitcast<f32>(w.z), bitcast<f32>(w.w), select(0.0, 1.0, w.x != 0u));
    }
    let o4096 = vec3i(floor_div_i32(p.x, 4096) * 4096, floor_div_i32(p.y, 4096) * 4096, floor_div_i32(p.z, 4096) * 4096);
    let t4096 = lookup_slot(3u, o4096);
    if (t4096 != 0u) {
        let w = tiles[(t4096 - 1u) * 2u + 1u];
        return vec4f(bitcast<f32>(w.y), bitcast<f32>(w.z), bitcast<f32>(w.w), select(0.0, 1.0, w.x != 0u));
    }
    return vec4f(params.background.xyz, 0.0);
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3u) {
    let i = gid.x;
    if (i >= params.count) { return; }
    let q = queries[i];
    if (params.mode == 0u) {
        // Exact signed i32 index-space query.
        let p = vec3i(bitcast<i32>(q.x), bitcast<i32>(q.y), bitcast<i32>(q.z));
        results[i] = sample_sparse_index(p);
    } else if (params.mode == 1u) {
        // Row-vector affine world-space query -> nearest index voxel.
        let w = vec3f(bitcast<f32>(q.x), bitcast<f32>(q.y), bitcast<f32>(q.z));
        let idx_f = w.x * params.w2i_0.xyz + w.y * params.w2i_1.xyz + w.z * params.w2i_2.xyz + params.w2i_3.xyz;
        let pi = vec3i(floor(idx_f + vec3f(0.5)));
        results[i] = sample_sparse_index(pi);
    } else {
        // Mode 2: exact trilinear affine world-space query across 8 signed voxel corners.
        // Preserves raw inactive non-background values in `.xyz` and outputs trilinear active fraction in `.w`.
        let w = vec3f(bitcast<f32>(q.x), bitcast<f32>(q.y), bitcast<f32>(q.z));
        let idx_f = w.x * params.w2i_0.xyz + w.y * params.w2i_1.xyz + w.z * params.w2i_2.xyz + params.w2i_3.xyz;
        let pf = floor(idx_f);
        let f = idx_f - pf;
        let p0 = vec3i(pf);
        let c000 = sample_sparse_index(p0);
        let c100 = sample_sparse_index(p0 + vec3i(1, 0, 0));
        let c010 = sample_sparse_index(p0 + vec3i(0, 1, 0));
        let c110 = sample_sparse_index(p0 + vec3i(1, 1, 0));
        let c001 = sample_sparse_index(p0 + vec3i(0, 0, 1));
        let c101 = sample_sparse_index(p0 + vec3i(1, 0, 1));
        let c011 = sample_sparse_index(p0 + vec3i(0, 1, 1));
        let c111 = sample_sparse_index(p0 + vec3i(1, 1, 1));
        let c00 = mix(c000, c100, f.x);
        let c10 = mix(c010, c110, f.x);
        let c01 = mix(c001, c101, f.x);
        let c11 = mix(c011, c111, f.x);
        let c0 = mix(c00, c10, f.y);
        let c1 = mix(c01, c11, f.y);
        results[i] = mix(c0, c1, f.z);
    }
}
"#;

const SPARSE_RAYMARCH_WGSL: &str = r#"
struct RayParams {
    background: vec4f,
    w2i_0: vec4f,
    w2i_1: vec4f,
    w2i_2: vec4f,
    w2i_3: vec4f,
    cam_pos: vec4f,
    cam_fwd: vec4f,
    cam_right: vec4f,
    cam_up: vec4f,
    box_min: vec4f,
    box_max: vec4f,
    scatter_rgb_sigma: vec4f,
    dims_hash_ch_steps: vec4u,
};

@group(0) @binding(0) var<uniform> rp: RayParams;
@group(0) @binding(1) var<storage, read> hash_table: array<vec4u>;
@group(0) @binding(2) var<storage, read> tiles: array<vec4u>;
@group(0) @binding(3) var<storage, read> leaf_headers: array<u32>;
@group(0) @binding(4) var<storage, read> leaf_values: array<f32>;
@group(0) @binding(5) var<storage, read_write> out_rgba: array<vec4f>;

fn floor_div_i32(v: i32, s: i32) -> i32 {
    let q = v / s;
    let r = v - q * s;
    return select(q - 1, q, r >= 0);
}

fn hash_key(level: u32, key: vec3i) -> u32 {
    var h = (bitcast<u32>(key.x)) * 73856093u;
    h = h ^ ((bitcast<u32>(key.y)) * 19349663u);
    h = h ^ ((bitcast<u32>(key.z)) * 83492791u);
    h = h ^ (level * 2654435761u);
    h = h ^ (h >> 16u);
    h = h * 0x7feb352du;
    h = h ^ (h >> 15u);
    return h;
}

fn lookup_slot(level: u32, origin: vec3i) -> u32 {
    let mask = rp.dims_hash_ch_steps.z;
    let want_tag = level << 28u;
    let ox = bitcast<u32>(origin.x);
    let oy = bitcast<u32>(origin.y);
    let oz = bitcast<u32>(origin.z);
    var slot = hash_key(level, origin) & mask;
    for (var step = 0u; step <= mask; step = step + 1u) {
        let e = hash_table[slot];
        if (e.w == 0u) { return 0u; }
        if (e.x == ox && e.y == oy && e.z == oz && ((e.w & 0xf0000000u) == want_tag)) {
            return e.w & 0x0fffffffu;
        }
        slot = (slot + 1u) & mask;
    }
    return 0u;
}

fn sample_density_world(w: vec3f) -> f32 {
    let idx_f = w.x * rp.w2i_0.xyz + w.y * rp.w2i_1.xyz + w.z * rp.w2i_2.xyz + rp.w2i_3.xyz;
    let p = vec3i(floor(idx_f + vec3f(0.5)));
    let o8 = vec3i(floor_div_i32(p.x, 8) * 8, floor_div_i32(p.y, 8) * 8, floor_div_i32(p.z, 8) * 8);
    let lh = lookup_slot(0u, o8);
    if (lh != 0u) {
        let base = (lh - 1u) * 20u;
        let vox = u32((p.x - o8.x) * 64 + (p.y - o8.y) * 8 + (p.z - o8.z));
        let is_on = ((leaf_headers[base + 4u + (vox >> 5u)] >> (vox & 31u)) & 1u) != 0u;
        if (!is_on) { return 0.0; }
        return max(leaf_values[leaf_headers[base + 3u] + vox], 0.0);
    }
    let t8 = lookup_slot(1u, o8);
    if (t8 != 0u) {
        let wv = tiles[(t8 - 1u) * 2u + 1u];
        return select(0.0, max(bitcast<f32>(wv.y), 0.0), wv.x != 0u);
    }
    let o128 = vec3i(floor_div_i32(p.x, 128) * 128, floor_div_i32(p.y, 128) * 128, floor_div_i32(p.z, 128) * 128);
    let t128 = lookup_slot(2u, o128);
    if (t128 != 0u) {
        let wv = tiles[(t128 - 1u) * 2u + 1u];
        return select(0.0, max(bitcast<f32>(wv.y), 0.0), wv.x != 0u);
    }
    let o4096 = vec3i(floor_div_i32(p.x, 4096) * 4096, floor_div_i32(p.y, 4096) * 4096, floor_div_i32(p.z, 4096) * 4096);
    let t4096 = lookup_slot(3u, o4096);
    if (t4096 != 0u) {
        let wv = tiles[(t4096 - 1u) * 2u + 1u];
        return select(0.0, max(bitcast<f32>(wv.y), 0.0), wv.x != 0u);
    }
    return 0.0;
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3u) {
    let w = rp.dims_hash_ch_steps.x;
    let h = rp.dims_hash_ch_steps.y;
    if (gid.x >= w || gid.y >= h) { return; }
    let ndc_x = ((f32(gid.x) + 0.5) / f32(w)) * 2.0 - 1.0;
    let ndc_y = 1.0 - ((f32(gid.y) + 0.5) / f32(h)) * 2.0;
    let rd = normalize(rp.cam_fwd.xyz + rp.cam_right.xyz * ndc_x + rp.cam_up.xyz * ndc_y);
    let inv_d = 1.0 / select(rd, vec3f(1e-8), abs(rd) < vec3f(1e-8));
    let t0 = (rp.box_min.xyz - rp.cam_pos.xyz) * inv_d;
    let t1 = (rp.box_max.xyz - rp.cam_pos.xyz) * inv_d;
    let tmin_v = min(t0, t1);
    let tmax_v = max(t0, t1);
    let t_enter = max(max(tmin_v.x, tmin_v.y), max(tmin_v.z, 0.0));
    let t_exit = min(min(tmax_v.x, tmax_v.y), tmax_v.z);
    let out_i = gid.y * w + gid.x;
    if (t_exit <= t_enter) {
        out_rgba[out_i] = vec4f(0.0, 0.0, 0.0, 1.0);
        return;
    }
    let steps = max(rp.dims_hash_ch_steps.w, 1u);
    let dt = (t_exit - t_enter) / f32(steps);
    let sigma = max(rp.scatter_rgb_sigma.w, 0.0);
    var trans = 1.0;
    var rad = vec3f(0.0);
    for (var s = 0u; s < steps; s = s + 1u) {
        let p = rp.cam_pos.xyz + rd * (t_enter + (f32(s) + 0.5) * dt);
        let d = sample_density_world(p);
        if (d > 0.0) {
            let step_t = exp(-d * sigma * dt);
            rad = rad + trans * rp.scatter_rgb_sigma.xyz * (1.0 - step_t);
            trans = trans * step_t;
            if (trans < 1e-4) { break; }
        }
    }
    out_rgba[out_i] = vec4f(rad, trans);
}
"#;

fn dispatch_query(vdb: &GpuSparseVdb, query_bytes: &[u8], count: u32, mode: u32) -> Result<Vec<([f32; 3], bool)>, String> {
    if count == 0 {
        return Ok(Vec::new());
    }
    let (device, queue, _) = vulkan_device()?;
    static PIPE: OnceLock<wgpu::ComputePipeline> = OnceLock::new();
    let pipe = cached_compute_pipeline(&PIPE, &device, "sparse_vdb_query", SPARSE_QUERY_WGSL);
    let params = vdb.pack_params(count, mode);
    let out_len = (count as usize) * 16;

    let ub = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("sparse_vdb_params"),
        contents: &params,
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let hb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("sparse_vdb_hash"),
        contents: &vdb.hash_table_bytes,
        usage: wgpu::BufferUsages::STORAGE,
    });
    let tb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("sparse_vdb_tiles"),
        contents: &vdb.tiles_bytes,
        usage: wgpu::BufferUsages::STORAGE,
    });
    let lhb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("sparse_vdb_leaf_hdr"),
        contents: &vdb.leaf_headers_bytes,
        usage: wgpu::BufferUsages::STORAGE,
    });
    let lvb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("sparse_vdb_leaf_val"),
        contents: &vdb.leaf_values_bytes,
        usage: wgpu::BufferUsages::STORAGE,
    });
    let qb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("sparse_vdb_queries"),
        contents: query_bytes,
        usage: wgpu::BufferUsages::STORAGE,
    });
    let ob = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sparse_vdb_out"),
        size: out_len as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let rb = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sparse_vdb_readback"),
        size: out_len as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let bgl = pipe.get_bind_group_layout(0);
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("sparse_vdb_bg"),
        layout: &bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: ub.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: hb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: tb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: lhb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 4, resource: lvb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 5, resource: qb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 6, resource: ob.as_entire_binding() },
        ],
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("sparse_vdb_enc") });
    {
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("sparse_vdb_pass"), timestamp_writes: None });
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, &bg, &[]);
        pass.dispatch_workgroups(count.div_ceil(64), 1, 1);
    }
    enc.copy_buffer_to_buffer(&ob, 0, &rb, 0, out_len as u64);
    queue.submit(Some(enc.finish()));
    let slice = rb.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
    device.poll(wgpu::Maintain::Wait);
    rx.recv().map_err(|_| "sparse_vdb readback dropped".to_string())?.map_err(|e| e.to_string())?;
    let data = slice.get_mapped_range();
    let mut out = Vec::with_capacity(count as usize);
    for c in data.chunks_exact(16) {
        let x = f32::from_le_bytes([c[0], c[1], c[2], c[3]]);
        let y = f32::from_le_bytes([c[4], c[5], c[6], c[7]]);
        let z = f32::from_le_bytes([c[8], c[9], c[10], c[11]]);
        let w = f32::from_le_bytes([c[12], c[13], c[14], c[15]]);
        out.push(([x, y, z], w > 0.5));
    }
    drop(data);
    rb.unmap();
    Ok(out)
}

/// Evaluate exact signed `i32` index-space queries against the packed sparse OpenVDB tree on Vulkan GPU.
/// Returns `(value, active)` matching `SparseAffineStream::sample(p)` (including inactive non-background values).
pub fn sample_sparse_vdb_index_gpu(vdb: &GpuSparseVdb, indices: &[[i32; 3]]) -> Result<Vec<([f32; 3], bool)>, String> {
    let mut qbytes = Vec::with_capacity(indices.len() * 16);
    for p in indices {
        push_i32(&mut qbytes, p[0]);
        push_i32(&mut qbytes, p[1]);
        push_i32(&mut qbytes, p[2]);
        push_u32(&mut qbytes, 0);
    }
    dispatch_query(vdb, &qbytes, indices.len() as u32, 0)
}

/// Evaluate world-space affine queries against the packed sparse OpenVDB tree on Vulkan GPU.
pub fn sample_sparse_vdb_world_gpu(vdb: &GpuSparseVdb, world_pts: &[[f32; 3]]) -> Result<Vec<([f32; 3], bool)>, String> {
    let mut qbytes = Vec::with_capacity(world_pts.len() * 16);
    for p in world_pts {
        push_f32(&mut qbytes, p[0]);
        push_f32(&mut qbytes, p[1]);
        push_f32(&mut qbytes, p[2]);
        push_u32(&mut qbytes, 0);
    }
    dispatch_query(vdb, &qbytes, world_pts.len() as u32, 1)
}

/// Evaluate trilinear world-space affine queries directly on the packed sparse OpenVDB tree on
/// Vulkan GPU (zero dense allocation). Returns `(trilinear_rgb_value, trilinear_active_fraction)`
/// preserving raw inactive non-background values across leaf/tile boundaries.
pub fn sample_sparse_vdb_trilinear_world_gpu(
    vdb: &GpuSparseVdb,
    world_pts: &[[f32; 3]],
) -> Result<Vec<([f32; 3], f32)>, String> {
    if world_pts.is_empty() {
        return Ok(Vec::new());
    }
    let (device, queue, _) = vulkan_device()?;
    static PIPE: OnceLock<wgpu::ComputePipeline> = OnceLock::new();
    let pipe = cached_compute_pipeline(&PIPE, &device, "sparse_vdb_query", SPARSE_QUERY_WGSL);
    let count = world_pts.len() as u32;
    let params = vdb.pack_params(count, 2);
    let mut qbytes = Vec::with_capacity(world_pts.len() * 16);
    for p in world_pts {
        push_f32(&mut qbytes, p[0]);
        push_f32(&mut qbytes, p[1]);
        push_f32(&mut qbytes, p[2]);
        push_u32(&mut qbytes, 0);
    }
    let out_len = (count as usize) * 16;
    let ub = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &params, usage: wgpu::BufferUsages::UNIFORM });
    let hb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &vdb.hash_table_bytes, usage: wgpu::BufferUsages::STORAGE });
    let tb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &vdb.tiles_bytes, usage: wgpu::BufferUsages::STORAGE });
    let lhb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &vdb.leaf_headers_bytes, usage: wgpu::BufferUsages::STORAGE });
    let lvb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &vdb.leaf_values_bytes, usage: wgpu::BufferUsages::STORAGE });
    let qb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &qbytes, usage: wgpu::BufferUsages::STORAGE });
    let ob = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: out_len as u64, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let rb = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: out_len as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None, layout: &pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: ub.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: hb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: tb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: lhb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 4, resource: lvb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 5, resource: qb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 6, resource: ob.as_entire_binding() },
        ],
    });
    let mut enc = device.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, &bg, &[]);
        pass.dispatch_workgroups(count.div_ceil(64), 1, 1);
    }
    enc.copy_buffer_to_buffer(&ob, 0, &rb, 0, out_len as u64);
    queue.submit(Some(enc.finish()));
    let slice = rb.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
    device.poll(wgpu::Maintain::Wait);
    rx.recv().map_err(|_| "sparse_vdb trilinear readback dropped".to_string())?.map_err(|e| e.to_string())?;
    let data = slice.get_mapped_range();
    let mut out = Vec::with_capacity(count as usize);
    for c in data.chunks_exact(16) {
        out.push((
            [
                f32::from_le_bytes([c[0], c[1], c[2], c[3]]),
                f32::from_le_bytes([c[4], c[5], c[6], c[7]]),
                f32::from_le_bytes([c[8], c[9], c[10], c[11]]),
            ],
            f32::from_le_bytes([c[12], c[13], c[14], c[15]]),
        ));
    }
    drop(data);
    rb.unmap();
    Ok(out)
}

/// Physically-based **single-scatter lit sparse OpenVDB volume raymarcher** (trilinear density,
/// Henyey-Greenstein phase anisotropy `g`, directional sun shadow transmittance raymarch,
/// Beer-Lambert extinction + emission — zero dense `side^3` bounding box expansion).
#[derive(Debug, Clone)]
pub struct SparseLitVolumeConfig {
    pub width: u32,
    pub height: u32,
    pub steps: u32,
    pub shadow_steps: u32,
    pub cam_pos: [f32; 3],
    pub cam_target: [f32; 3],
    pub fov_deg: f32,
    pub box_min: [f32; 3],
    pub box_max: [f32; 3],
    pub density_scale: f32,
    pub scatter_albedo: [f32; 3],
    pub absorption_sigma: f32,
    pub anisotropy_g: f32,
    pub sun_dir: [f32; 3],
    pub sun_color: [f32; 3],
    pub sun_intensity: f32,
    pub emission_rgb: [f32; 3],
}

const SPARSE_LIT_RAYMARCH_WGSL: &str = r#"
struct LitParams {
    background: vec4f,
    w2i_0: vec4f,
    w2i_1: vec4f,
    w2i_2: vec4f,
    w2i_3: vec4f,
    cam_pos: vec4f,       // xyz=pos, w=density_scale
    cam_fwd: vec4f,       // xyz=fwd, w=anisotropy_g
    cam_right: vec4f,     // xyz=right, w=absorption_sigma
    cam_up: vec4f,        // xyz=up, w=sun_intensity
    box_min: vec4f,
    box_max: vec4f,
    scatter_rgb: vec4f,   // rgb=scatter_albedo, w=0
    sun_dir: vec4f,       // xyz=sun_dir (surface->sun), w=0
    sun_col: vec4f,       // rgb=sun_color, w=0
    emission_rgb: vec4f,  // rgb=emission, w=0
    dims_hash: vec4u,     // x=w, y=h, z=hash_mask, w=steps
    extra: vec4u,         // x=shadow_steps, y=0, z=0, w=0
};
@group(0) @binding(0) var<uniform> lp: LitParams;
@group(0) @binding(1) var<storage, read> hash_table: array<vec4u>;
@group(0) @binding(2) var<storage, read> tiles: array<vec4u>;
@group(0) @binding(3) var<storage, read> leaf_headers: array<u32>;
@group(0) @binding(4) var<storage, read> leaf_values: array<f32>;
@group(0) @binding(5) var<storage, read_write> out_rgba: array<vec4f>;

fn floor_div_i32(v: i32, s: i32) -> i32 {
    let q = v / s;
    let r = v - q * s;
    return select(q - 1, q, r >= 0);
}
fn hash_key(level: u32, key: vec3i) -> u32 {
    var h = (bitcast<u32>(key.x)) * 73856093u;
    h = h ^ ((bitcast<u32>(key.y)) * 19349663u);
    h = h ^ ((bitcast<u32>(key.z)) * 83492791u);
    h = h ^ (level * 2654435761u);
    h = h ^ (h >> 16u);
    h = h * 0x7feb352du;
    h = h ^ (h >> 15u);
    return h;
}
fn lookup_slot(level: u32, origin: vec3i) -> u32 {
    let mask = lp.dims_hash.z;
    let want_tag = level << 28u;
    let ox = bitcast<u32>(origin.x);
    let oy = bitcast<u32>(origin.y);
    let oz = bitcast<u32>(origin.z);
    var slot = hash_key(level, origin) & mask;
    for (var step = 0u; step <= mask; step = step + 1u) {
        let e = hash_table[slot];
        if (e.w == 0u) { return 0u; }
        if (e.x == ox && e.y == oy && e.z == oz && ((e.w & 0xf0000000u) == want_tag)) {
            return e.w & 0x0fffffffu;
        }
        slot = (slot + 1u) & mask;
    }
    return 0u;
}
fn sample_active_density_idx(p: vec3i) -> f32 {
    let o8 = vec3i(floor_div_i32(p.x, 8) * 8, floor_div_i32(p.y, 8) * 8, floor_div_i32(p.z, 8) * 8);
    let lh = lookup_slot(0u, o8);
    if (lh != 0u) {
        let base = (lh - 1u) * 20u;
        let vox = u32((p.x - o8.x) * 64 + (p.y - o8.y) * 8 + (p.z - o8.z));
        let is_on = ((leaf_headers[base + 4u + (vox >> 5u)] >> (vox & 31u)) & 1u) != 0u;
        if (!is_on) { return 0.0; }
        return max(leaf_values[leaf_headers[base + 3u] + vox], 0.0);
    }
    let t8 = lookup_slot(1u, o8);
    if (t8 != 0u) {
        let wv = tiles[(t8 - 1u) * 2u + 1u];
        return select(0.0, max(bitcast<f32>(wv.y), 0.0), wv.x != 0u);
    }
    let o128 = vec3i(floor_div_i32(p.x, 128) * 128, floor_div_i32(p.y, 128) * 128, floor_div_i32(p.z, 128) * 128);
    let t128 = lookup_slot(2u, o128);
    if (t128 != 0u) {
        let wv = tiles[(t128 - 1u) * 2u + 1u];
        return select(0.0, max(bitcast<f32>(wv.y), 0.0), wv.x != 0u);
    }
    let o4096 = vec3i(floor_div_i32(p.x, 4096) * 4096, floor_div_i32(p.y, 4096) * 4096, floor_div_i32(p.z, 4096) * 4096);
    let t4096 = lookup_slot(3u, o4096);
    if (t4096 != 0u) {
        let wv = tiles[(t4096 - 1u) * 2u + 1u];
        return select(0.0, max(bitcast<f32>(wv.y), 0.0), wv.x != 0u);
    }
    return 0.0;
}
fn sample_density_trilinear(w: vec3f) -> f32 {
    let idx_f = w.x * lp.w2i_0.xyz + w.y * lp.w2i_1.xyz + w.z * lp.w2i_2.xyz + lp.w2i_3.xyz;
    let pf = floor(idx_f);
    let f = idx_f - pf;
    let p0 = vec3i(pf);
    let c000 = sample_active_density_idx(p0);
    let c100 = sample_active_density_idx(p0 + vec3i(1, 0, 0));
    let c010 = sample_active_density_idx(p0 + vec3i(0, 1, 0));
    let c110 = sample_active_density_idx(p0 + vec3i(1, 1, 0));
    let c001 = sample_active_density_idx(p0 + vec3i(0, 0, 1));
    let c101 = sample_active_density_idx(p0 + vec3i(1, 0, 1));
    let c011 = sample_active_density_idx(p0 + vec3i(0, 1, 1));
    let c111 = sample_active_density_idx(p0 + vec3i(1, 1, 1));
    let c0 = mix(mix(c000, c100, f.x), mix(c010, c110, f.x), f.y);
    let c1 = mix(mix(c001, c101, f.x), mix(c011, c111, f.x), f.y);
    return mix(c0, c1, f.z);
}
fn hg_phase(cos_t: f32, g: f32) -> f32 {
    let g2 = g * g;
    return (1.0 - g2) / (12.5663706144 * pow(max(1.0 + g2 - 2.0 * g * cos_t, 1e-4), 1.5));
}
fn ray_box_t_exit(ro: vec3f, rd: vec3f) -> f32 {
    let inv_d = 1.0 / select(rd, vec3f(1e-8), abs(rd) < vec3f(1e-8));
    let t0 = (lp.box_min.xyz - ro) * inv_d;
    let t1 = (lp.box_max.xyz - ro) * inv_d;
    let tmax_v = max(t0, t1);
    return min(min(tmax_v.x, tmax_v.y), tmax_v.z);
}
@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3u) {
    let w = lp.dims_hash.x;
    let h = lp.dims_hash.y;
    if (gid.x >= w || gid.y >= h) { return; }
    let ndc_x = ((f32(gid.x) + 0.5) / f32(w)) * 2.0 - 1.0;
    let ndc_y = 1.0 - ((f32(gid.y) + 0.5) / f32(h)) * 2.0;
    let rd = normalize(lp.cam_fwd.xyz + lp.cam_right.xyz * ndc_x + lp.cam_up.xyz * ndc_y);
    let inv_d = 1.0 / select(rd, vec3f(1e-8), abs(rd) < vec3f(1e-8));
    let t0 = (lp.box_min.xyz - lp.cam_pos.xyz) * inv_d;
    let t1 = (lp.box_max.xyz - lp.cam_pos.xyz) * inv_d;
    let t_enter = max(max(min(t0, t1).x, min(t0, t1).y), max(min(t0, t1).z, 0.0));
    let t_exit = min(min(max(t0, t1).x, max(t0, t1).y), max(t0, t1).z);
    let out_i = gid.y * w + gid.x;
    if (t_exit <= t_enter) {
        out_rgba[out_i] = vec4f(0.0, 0.0, 0.0, 1.0);
        return;
    }
    let steps = max(lp.dims_hash.w, 1u);
    let sh_steps = lp.extra.x;
    let dt = (t_exit - t_enter) / f32(steps);
    let dscale = max(lp.cam_pos.w, 0.0);
    let sun_d = normalize(lp.sun_dir.xyz);
    let phase = hg_phase(dot(rd, sun_d), clamp(lp.cam_fwd.w, -0.95, 0.95));
    let sigma_s = lp.scatter_rgb.xyz * dscale;
    let sigma_a = vec3f(max(lp.cam_right.w, 0.0) * dscale);
    let sigma_t = sigma_s + sigma_a;
    var trans = vec3f(1.0);
    var rad = vec3f(0.0);
    for (var s = 0u; s < steps; s = s + 1u) {
        let p = lp.cam_pos.xyz + rd * (t_enter + (f32(s) + 0.5) * dt);
        let d = sample_density_trilinear(p);
        if (d > 1e-6) {
            let st_d = sigma_t * d;
            let step_t = exp(-st_d * dt);
            var sun_t = vec3f(1.0);
            if (sh_steps > 0u && lp.cam_up.w > 0.0) {
                let s_exit = max(ray_box_t_exit(p, sun_d), 0.0);
                let sdt = s_exit / f32(sh_steps);
                var od = 0.0;
                for (var k = 0u; k < sh_steps; k = k + 1u) {
                    let sp = p + sun_d * ((f32(k) + 0.5) * sdt);
                    od = od + sample_density_trilinear(sp) * sdt;
                }
                sun_t = exp(-sigma_t * od);
            }
            let src = sigma_s * d * phase * sun_t * lp.sun_col.xyz * lp.cam_up.w + lp.emission_rgb.xyz * d;
            let contrib = select(src * dt, src * (vec3f(1.0) - step_t) / max(st_d, vec3f(1e-6)), any(st_d > vec3f(1e-5)));
            rad = rad + trans * contrib;
            trans = trans * step_t;
            if (max(max(trans.x, trans.y), trans.z) < 1e-4) { break; }
        }
    }
    let avg_t = (trans.x + trans.y + trans.z) / 3.0;
    out_rgba[out_i] = vec4f(rad, avg_t);
}
"#;

pub fn render_sparse_vdb_lit_volume_gpu(
    vdb: &GpuSparseVdb,
    cfg: &SparseLitVolumeConfig,
) -> Result<Vec<[f32; 4]>, String> {
    if vdb.channels != 1 {
        return Err("sparse_vdb: lit volume raymarch requires scalar N=1 grid".into());
    }
    if cfg.width == 0 || cfg.height == 0 {
        return Err("sparse_vdb: empty image dimensions".into());
    }
    let norm = |v: [f32; 3]| -> [f32; 3] {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-8);
        [v[0] / l, v[1] / l, v[2] / l]
    };
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let fwd = norm([cfg.cam_target[0] - cfg.cam_pos[0], cfg.cam_target[1] - cfg.cam_pos[1], cfg.cam_target[2] - cfg.cam_pos[2]]);
    let up_ref = if fwd[2].abs() > 0.95 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
    let right_n = norm(cross(fwd, up_ref));
    let up_n = norm(cross(right_n, fwd));
    let tan_half = (cfg.fov_deg.to_radians() * 0.5).tan();
    let aspect = cfg.width as f32 / cfg.height as f32;
    let right = [right_n[0] * tan_half * aspect, right_n[1] * tan_half * aspect, right_n[2] * tan_half * aspect];
    let up = [up_n[0] * tan_half, up_n[1] * tan_half, up_n[2] * tan_half];

    let mut params = Vec::with_capacity(272);
    for x in vdb.background { push_f32(&mut params, x); }
    for row in vdb.world_to_index { for x in row { push_f32(&mut params, x); } }
    for x in [
        cfg.cam_pos[0], cfg.cam_pos[1], cfg.cam_pos[2], cfg.density_scale,
        fwd[0], fwd[1], fwd[2], cfg.anisotropy_g,
        right[0], right[1], right[2], cfg.absorption_sigma,
        up[0], up[1], up[2], cfg.sun_intensity,
        cfg.box_min[0], cfg.box_min[1], cfg.box_min[2], 0.0,
        cfg.box_max[0], cfg.box_max[1], cfg.box_max[2], 0.0,
        cfg.scatter_albedo[0], cfg.scatter_albedo[1], cfg.scatter_albedo[2], 0.0,
        cfg.sun_dir[0], cfg.sun_dir[1], cfg.sun_dir[2], 0.0,
        cfg.sun_color[0], cfg.sun_color[1], cfg.sun_color[2], 0.0,
        cfg.emission_rgb[0], cfg.emission_rgb[1], cfg.emission_rgb[2], 0.0,
    ] {
        push_f32(&mut params, x);
    }
    for u in [cfg.width, cfg.height, vdb.hash_mask, cfg.steps.max(1), cfg.shadow_steps, 0, 0, 0] {
        push_u32(&mut params, u);
    }

    let (device, queue, _) = vulkan_device()?;
    static PIPE: OnceLock<wgpu::ComputePipeline> = OnceLock::new();
    let pipe = cached_compute_pipeline(&PIPE, &device, "sparse_vdb_lit_raymarch", SPARSE_LIT_RAYMARCH_WGSL);
    let out_len = (cfg.width as usize) * (cfg.height as usize) * 16;
    let ub = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &params, usage: wgpu::BufferUsages::UNIFORM });
    let hb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &vdb.hash_table_bytes, usage: wgpu::BufferUsages::STORAGE });
    let tb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &vdb.tiles_bytes, usage: wgpu::BufferUsages::STORAGE });
    let lhb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &vdb.leaf_headers_bytes, usage: wgpu::BufferUsages::STORAGE });
    let lvb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &vdb.leaf_values_bytes, usage: wgpu::BufferUsages::STORAGE });
    let ob = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: out_len as u64, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let rb = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: out_len as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None, layout: &pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: ub.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: hb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: tb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: lhb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 4, resource: lvb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 5, resource: ob.as_entire_binding() },
        ],
    });
    let mut enc = device.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, &bg, &[]);
        pass.dispatch_workgroups(cfg.width.div_ceil(8), cfg.height.div_ceil(8), 1);
    }
    enc.copy_buffer_to_buffer(&ob, 0, &rb, 0, out_len as u64);
    queue.submit(Some(enc.finish()));
    let slice = rb.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
    device.poll(wgpu::Maintain::Wait);
    rx.recv().map_err(|_| "sparse_vdb lit raymarch readback dropped".to_string())?.map_err(|e| e.to_string())?;
    let data = slice.get_mapped_range();
    let mut out = Vec::with_capacity((cfg.width * cfg.height) as usize);
    for c in data.chunks_exact(16) {
        out.push([
            f32::from_le_bytes([c[0], c[1], c[2], c[3]]),
            f32::from_le_bytes([c[4], c[5], c[6], c[7]]),
            f32::from_le_bytes([c[8], c[9], c[10], c[11]]),
            f32::from_le_bytes([c[12], c[13], c[14], c[15]]),
        ]);
    }
    drop(data);
    rb.unmap();
    Ok(out)
}

/// Raymarch a scalar (`N = 1`) sparse OpenVDB grid directly inside a world-space view box on Vulkan GPU.
/// Returns linear `(R, G, B, transmittance)` per pixel without ever materializing a dense bounding box.
#[allow(clippy::too_many_arguments)]
pub fn render_sparse_vdb_volume_gpu(
    vdb: &GpuSparseVdb,
    width: u32,
    height: u32,
    steps: u32,
    cam_pos: [f32; 3],
    cam_target: [f32; 3],
    fov_deg: f32,
    box_min: [f32; 3],
    box_max: [f32; 3],
    scatter_rgb: [f32; 3],
    sigma: f32,
) -> Result<Vec<[f32; 4]>, String> {
    if vdb.channels != 1 {
        return Err("sparse_vdb: raymarch requires scalar N=1 density grid".into());
    }
    if width == 0 || height == 0 {
        return Err("sparse_vdb: empty image dimensions".into());
    }
    let norm = |v: [f32; 3]| -> [f32; 3] {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-8);
        [v[0] / l, v[1] / l, v[2] / l]
    };
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let fwd = norm([cam_target[0] - cam_pos[0], cam_target[1] - cam_pos[1], cam_target[2] - cam_pos[2]]);
    let up_ref = if fwd[2].abs() > 0.95 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
    let right_n = norm(cross(fwd, up_ref));
    let up_n = norm(cross(right_n, fwd));
    let tan_half = (fov_deg.to_radians() * 0.5).tan();
    let aspect = width as f32 / height as f32;
    let right = [right_n[0] * tan_half * aspect, right_n[1] * tan_half * aspect, right_n[2] * tan_half * aspect];
    let up = [up_n[0] * tan_half, up_n[1] * tan_half, up_n[2] * tan_half];

    let mut params = Vec::with_capacity(208);
    for x in vdb.background { push_f32(&mut params, x); }
    for row in vdb.world_to_index { for x in row { push_f32(&mut params, x); } }
    for x in cam_pos { push_f32(&mut params, x); } push_f32(&mut params, 0.0);
    for x in fwd { push_f32(&mut params, x); } push_f32(&mut params, 0.0);
    for x in right { push_f32(&mut params, x); } push_f32(&mut params, 0.0);
    for x in up { push_f32(&mut params, x); } push_f32(&mut params, 0.0);
    for x in box_min { push_f32(&mut params, x); } push_f32(&mut params, 0.0);
    for x in box_max { push_f32(&mut params, x); } push_f32(&mut params, 0.0);
    for x in scatter_rgb { push_f32(&mut params, x); } push_f32(&mut params, sigma);
    push_u32(&mut params, width);
    push_u32(&mut params, height);
    push_u32(&mut params, vdb.hash_mask);
    push_u32(&mut params, steps);

    let (device, queue, _) = vulkan_device()?;
    static PIPE: OnceLock<wgpu::ComputePipeline> = OnceLock::new();
    let pipe = cached_compute_pipeline(&PIPE, &device, "sparse_vdb_raymarch", SPARSE_RAYMARCH_WGSL);
    let out_len = (width as usize) * (height as usize) * 16;
    let ub = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("sparse_rm_params"), contents: &params, usage: wgpu::BufferUsages::UNIFORM,
    });
    let hb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("sparse_rm_hash"), contents: &vdb.hash_table_bytes, usage: wgpu::BufferUsages::STORAGE,
    });
    let tb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("sparse_rm_tiles"), contents: &vdb.tiles_bytes, usage: wgpu::BufferUsages::STORAGE,
    });
    let lhb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("sparse_rm_leaf_hdr"), contents: &vdb.leaf_headers_bytes, usage: wgpu::BufferUsages::STORAGE,
    });
    let lvb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("sparse_rm_leaf_val"), contents: &vdb.leaf_values_bytes, usage: wgpu::BufferUsages::STORAGE,
    });
    let ob = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sparse_rm_out"), size: out_len as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false,
    });
    let rb = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sparse_rm_readback"), size: out_len as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false,
    });
    let bgl = pipe.get_bind_group_layout(0);
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("sparse_rm_bg"),
        layout: &bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: ub.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: hb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: tb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: lhb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 4, resource: lvb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 5, resource: ob.as_entire_binding() },
        ],
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("sparse_rm_enc") });
    {
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("sparse_rm_pass"), timestamp_writes: None });
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, &bg, &[]);
        pass.dispatch_workgroups(width.div_ceil(8), height.div_ceil(8), 1);
    }
    enc.copy_buffer_to_buffer(&ob, 0, &rb, 0, out_len as u64);
    queue.submit(Some(enc.finish()));
    let slice = rb.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
    device.poll(wgpu::Maintain::Wait);
    rx.recv().map_err(|_| "sparse_vdb raymarch readback dropped".to_string())?.map_err(|e| e.to_string())?;
    let data = slice.get_mapped_range();
    let mut out = Vec::with_capacity((width * height) as usize);
    for c in data.chunks_exact(16) {
        out.push([
            f32::from_le_bytes([c[0], c[1], c[2], c[3]]),
            f32::from_le_bytes([c[4], c[5], c[6], c[7]]),
            f32::from_le_bytes([c[8], c[9], c[10], c[11]]),
            f32::from_le_bytes([c[12], c[13], c[14], c[15]]),
        ]);
    }
    drop(data);
    rb.unmap();
    Ok(out)
}

#[derive(Clone, Copy)]
pub(super) struct OccTri {
    pub(super) v0: [f32; 3],
    pub(super) e1: [f32; 3],
    pub(super) e2: [f32; 3],
    bmin: [f32; 3],
    bmax: [f32; 3],
    ctr: [f32; 3],
}

pub(super) struct OccNode {
    pub(super) bmin: [f32; 3],
    pub(super) left_or_first: u32,
    pub(super) bmax: [f32; 3],
    pub(super) count: u32,
}

pub(super) fn build_occ_bvh(meshes: &[&aether_geometry::Mesh]) -> (Vec<OccNode>, Vec<OccTri>) {
    let mut tris = Vec::new();
    for m in meshes {
        for f in &m.faces {
            if f.vertices.len() < 3 { continue; }
            let i0 = f.vertices[0] as usize;
            if i0 >= m.vertices.len() { continue; }
            let p0 = m.vertices[i0];
            let v0 = [p0[0] as f32, p0[1] as f32, p0[2] as f32];
            for k in 1..(f.vertices.len() - 1) {
                let i1 = f.vertices[k] as usize;
                let i2 = f.vertices[k + 1] as usize;
                if i1 >= m.vertices.len() || i2 >= m.vertices.len() { continue; }
                let p1 = m.vertices[i1];
                let p2 = m.vertices[i2];
                let v1 = [p1[0] as f32, p1[1] as f32, p1[2] as f32];
                let v2 = [p2[0] as f32, p2[1] as f32, p2[2] as f32];
                let e1 = [v1[0] - v0[0], v1[1] - v0[1], v1[2] - v0[2]];
                let e2 = [v2[0] - v0[0], v2[1] - v0[1], v2[2] - v0[2]];
                let bmin = [v0[0].min(v1[0]).min(v2[0]), v0[1].min(v1[1]).min(v2[1]), v0[2].min(v1[2]).min(v2[2])];
                let bmax = [v0[0].max(v1[0]).max(v2[0]), v0[1].max(v1[1]).max(v2[1]), v0[2].max(v1[2]).max(v2[2])];
                let ctr = [(bmin[0] + bmax[0]) * 0.5, (bmin[1] + bmax[1]) * 0.5, (bmin[2] + bmax[2]) * 0.5];
                tris.push(OccTri { v0, e1, e2, bmin, bmax, ctr });
            }
        }
    }
    if tris.is_empty() {
        return (Vec::new(), Vec::new());
    }
    fn rec(nodes: &mut Vec<OccNode>, tris: &mut [OccTri], ni: usize, base: usize, depth: usize) {
        let mut bmin = [f32::INFINITY; 3];
        let mut bmax = [f32::NEG_INFINITY; 3];
        let mut cmin = [f32::INFINITY; 3];
        let mut cmax = [f32::NEG_INFINITY; 3];
        for t in tris.iter() {
            for k in 0..3 {
                bmin[k] = bmin[k].min(t.bmin[k]);
                bmax[k] = bmax[k].max(t.bmax[k]);
                cmin[k] = cmin[k].min(t.ctr[k]);
                cmax[k] = cmax[k].max(t.ctr[k]);
            }
        }
        nodes[ni].bmin = bmin;
        nodes[ni].bmax = bmax;
        if tris.len() <= 4 || depth >= 28 {
            nodes[ni].left_or_first = base as u32;
            nodes[ni].count = tris.len() as u32;
            return;
        }
        let ext = [cmax[0] - cmin[0], cmax[1] - cmin[1], cmax[2] - cmin[2]];
        let axis = if ext[1] > ext[0] && ext[1] >= ext[2] { 1 } else if ext[2] > ext[0] { 2 } else { 0 };
        if ext[axis] < 1e-7 {
            nodes[ni].left_or_first = base as u32;
            nodes[ni].count = tris.len() as u32;
            return;
        }
        let mid = tris.len() / 2;
        tris.select_nth_unstable_by(mid, |a, b| a.ctr[axis].total_cmp(&b.ctr[axis]));
        let lc = nodes.len();
        nodes.push(OccNode { bmin: [0.0; 3], left_or_first: 0, bmax: [0.0; 3], count: 0 });
        nodes.push(OccNode { bmin: [0.0; 3], left_or_first: 0, bmax: [0.0; 3], count: 0 });
        nodes[ni].left_or_first = lc as u32;
        nodes[ni].count = 0;
        let (left, right) = tris.split_at_mut(mid);
        rec(nodes, left, lc, base, depth + 1);
        rec(nodes, right, lc + 1, base + mid, depth + 1);
    }
    let mut nodes = vec![OccNode { bmin: [0.0; 3], left_or_first: 0, bmax: [0.0; 3], count: 0 }];
    let total = tris.len();
    let _ = total;
    rec(&mut nodes, &mut tris, 0, 0, 0);
    (nodes, tris)
}

const SPARSE_MESH_COMPOSITE_WGSL: &str = r#"
struct LitParams {
    background: vec4f,
    w2i_0: vec4f,
    w2i_1: vec4f,
    w2i_2: vec4f,
    w2i_3: vec4f,
    cam_pos: vec4f,
    cam_fwd: vec4f,
    cam_right: vec4f,
    cam_up: vec4f,
    box_min: vec4f,
    box_max: vec4f,
    scatter_rgb: vec4f,
    sun_dir: vec4f,
    sun_col: vec4f,
    emission_rgb: vec4f,
    dims_hash: vec4u,
    extra: vec4u, // x=shadow_steps, y=has_bvh, z=has_bg_tex, w=0
};
struct MeshNode { bmin_first: vec4f, bmax_count: vec4f };
struct MeshTri { v0: vec4f, e1: vec4f, e2: vec4f };

@group(0) @binding(0) var<uniform> lp: LitParams;
@group(0) @binding(1) var<storage, read> hash_table: array<vec4u>;
@group(0) @binding(2) var<storage, read> tiles: array<vec4u>;
@group(0) @binding(3) var<storage, read> leaf_headers: array<u32>;
@group(0) @binding(4) var<storage, read> leaf_values: array<f32>;
@group(0) @binding(5) var<storage, read> bvh_nodes: array<MeshNode>;
@group(0) @binding(6) var<storage, read> bvh_tris: array<MeshTri>;
@group(0) @binding(7) var<storage, read_write> out_rgba: array<vec4f>;
@group(0) @binding(8) var bg_tex: texture_2d<f32>;

fn floor_div_i32(v: i32, s: i32) -> i32 {
    let q = v / s;
    let r = v - q * s;
    return select(q - 1, q, r >= 0);
}
fn hash_key(level: u32, key: vec3i) -> u32 {
    var h = (bitcast<u32>(key.x)) * 73856093u;
    h = h ^ ((bitcast<u32>(key.y)) * 19349663u);
    h = h ^ ((bitcast<u32>(key.z)) * 83492791u);
    h = h ^ (level * 2654435761u);
    h = h ^ (h >> 16u);
    h = h * 0x7feb352du;
    h = h ^ (h >> 15u);
    return h;
}
fn lookup_slot(level: u32, origin: vec3i) -> u32 {
    let mask = lp.dims_hash.z;
    let want_tag = level << 28u;
    let ox = bitcast<u32>(origin.x);
    let oy = bitcast<u32>(origin.y);
    let oz = bitcast<u32>(origin.z);
    var slot = hash_key(level, origin) & mask;
    for (var step = 0u; step <= mask; step = step + 1u) {
        let e = hash_table[slot];
        if (e.w == 0u) { return 0u; }
        if (e.x == ox && e.y == oy && e.z == oz && ((e.w & 0xf0000000u) == want_tag)) {
            return e.w & 0x0fffffffu;
        }
        slot = (slot + 1u) & mask;
    }
    return 0u;
}
fn sample_active_density_idx(p: vec3i) -> f32 {
    let o8 = vec3i(floor_div_i32(p.x, 8) * 8, floor_div_i32(p.y, 8) * 8, floor_div_i32(p.z, 8) * 8);
    let lh = lookup_slot(0u, o8);
    if (lh != 0u) {
        let base = (lh - 1u) * 20u;
        let vox = u32((p.x - o8.x) * 64 + (p.y - o8.y) * 8 + (p.z - o8.z));
        let is_on = ((leaf_headers[base + 4u + (vox >> 5u)] >> (vox & 31u)) & 1u) != 0u;
        if (!is_on) { return 0.0; }
        return max(leaf_values[leaf_headers[base + 3u] + vox], 0.0);
    }
    let t8 = lookup_slot(1u, o8);
    if (t8 != 0u) {
        let wv = tiles[(t8 - 1u) * 2u + 1u];
        return select(0.0, max(bitcast<f32>(wv.y), 0.0), wv.x != 0u);
    }
    let o128 = vec3i(floor_div_i32(p.x, 128) * 128, floor_div_i32(p.y, 128) * 128, floor_div_i32(p.z, 128) * 128);
    let t128 = lookup_slot(2u, o128);
    if (t128 != 0u) {
        let wv = tiles[(t128 - 1u) * 2u + 1u];
        return select(0.0, max(bitcast<f32>(wv.y), 0.0), wv.x != 0u);
    }
    let o4096 = vec3i(floor_div_i32(p.x, 4096) * 4096, floor_div_i32(p.y, 4096) * 4096, floor_div_i32(p.z, 4096) * 4096);
    let t4096 = lookup_slot(3u, o4096);
    if (t4096 != 0u) {
        let wv = tiles[(t4096 - 1u) * 2u + 1u];
        return select(0.0, max(bitcast<f32>(wv.y), 0.0), wv.x != 0u);
    }
    return 0.0;
}
fn sample_density_trilinear(w: vec3f) -> f32 {
    let idx_f = w.x * lp.w2i_0.xyz + w.y * lp.w2i_1.xyz + w.z * lp.w2i_2.xyz + lp.w2i_3.xyz;
    let pf = floor(idx_f);
    let f = idx_f - pf;
    let p0 = vec3i(pf);
    let c0 = mix(
        mix(sample_active_density_idx(p0), sample_active_density_idx(p0 + vec3i(1, 0, 0)), f.x),
        mix(sample_active_density_idx(p0 + vec3i(0, 1, 0)), sample_active_density_idx(p0 + vec3i(1, 1, 0)), f.x),
        f.y
    );
    let c1 = mix(
        mix(sample_active_density_idx(p0 + vec3i(0, 0, 1)), sample_active_density_idx(p0 + vec3i(1, 0, 1)), f.x),
        mix(sample_active_density_idx(p0 + vec3i(0, 1, 1)), sample_active_density_idx(p0 + vec3i(1, 1, 1)), f.x),
        f.y
    );
    return mix(c0, c1, f.z);
}
fn hit_aabb(bmin: vec3f, bmax: vec3f, orig: vec3f, inv_d: vec3f, max_t: f32) -> bool {
    let t0 = (bmin - orig) * inv_d;
    let t1 = (bmax - orig) * inv_d;
    let tmin = max(max(min(t0.x, t1.x), min(t0.y, t1.y)), min(t0.z, t1.z));
    let tmax = min(min(max(t0.x, t1.x), max(t0.y, t1.y)), max(t0.z, t1.z));
    return tmax >= max(tmin, 0.0) && tmin < max_t;
}
fn trace_bvh_t(orig: vec3f, dir: vec3f, stop_any: bool) -> f32 {
    if (lp.extra.y == 0u) { return 1e20; }
    let inv_d = 1.0 / select(dir, vec3f(1e-8), abs(dir) < vec3f(1e-8));
    var best_t = 1e20;
    var stack: array<u32, 32>;
    stack[0] = 0u;
    var sp = 1u;
    while (sp > 0u) {
        sp = sp - 1u;
        let nd = bvh_nodes[stack[sp]];
        if (!hit_aabb(nd.bmin_first.xyz, nd.bmax_count.xyz, orig, inv_d, best_t)) { continue; }
        let first = bitcast<u32>(nd.bmin_first.w);
        let cnt = bitcast<u32>(nd.bmax_count.w);
        if (cnt > 0u) {
            for (var i = first; i < first + cnt; i = i + 1u) {
                let tr = bvh_tris[i];
                let h = cross(dir, tr.e2.xyz);
                let a = dot(tr.e1.xyz, h);
                if (abs(a) < 1e-6) { continue; }
                let inv_a = 1.0 / a;
                let s = orig - tr.v0.xyz;
                let u = inv_a * dot(s, h);
                if (u < 0.0 || u > 1.0) { continue; }
                let q = cross(s, tr.e1.xyz);
                let v = inv_a * dot(dir, q);
                if (v < 0.0 || u + v > 1.0) { continue; }
                let t = inv_a * dot(tr.e2.xyz, q);
                if (t > 1e-4 && t < best_t) {
                    if (stop_any) { return t; }
                    best_t = t;
                }
            }
        } else if (sp + 2u <= 32u) {
            stack[sp] = first;
            stack[sp + 1u] = first + 1u;
            sp = sp + 2u;
        }
    }
    return best_t;
}
fn hg_phase(cos_t: f32, g: f32) -> f32 {
    let g2 = g * g;
    return (1.0 - g2) / (12.5663706144 * pow(max(1.0 + g2 - 2.0 * g * cos_t, 1e-4), 1.5));
}
fn ray_box_t_exit(ro: vec3f, rd: vec3f) -> f32 {
    let inv_d = 1.0 / select(rd, vec3f(1e-8), abs(rd) < vec3f(1e-8));
    let tmax_v = max((lp.box_min.xyz - ro) * inv_d, (lp.box_max.xyz - ro) * inv_d);
    return min(min(tmax_v.x, tmax_v.y), tmax_v.z);
}
@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3u) {
    let w = lp.dims_hash.x;
    let h = lp.dims_hash.y;
    if (gid.x >= w || gid.y >= h) { return; }
    let ndc_x = ((f32(gid.x) + 0.5) / f32(w)) * 2.0 - 1.0;
    let ndc_y = 1.0 - ((f32(gid.y) + 0.5) / f32(h)) * 2.0;
    let rd = normalize(lp.cam_fwd.xyz + lp.cam_right.xyz * ndc_x + lp.cam_up.xyz * ndc_y);
    let out_i = gid.y * w + gid.x;
    var bg_rgb = vec3f(0.0);
    var scene_t = 1e20;
    if (lp.extra.z != 0u) {
        let bt = textureLoad(bg_tex, vec2i(i32(gid.x), i32(gid.y)), 0);
        bg_rgb = bt.xyz;
        if (bt.w > 0.0) { scene_t = bt.w; }
    } else if (lp.extra.y != 0u) {
        scene_t = trace_bvh_t(lp.cam_pos.xyz, rd, false);
    }
    let inv_d = 1.0 / select(rd, vec3f(1e-8), abs(rd) < vec3f(1e-8));
    let t0 = (lp.box_min.xyz - lp.cam_pos.xyz) * inv_d;
    let t1 = (lp.box_max.xyz - lp.cam_pos.xyz) * inv_d;
    let t_enter = max(max(min(t0, t1).x, min(t0, t1).y), max(min(t0, t1).z, 0.0));
    let t_exit = min(min(min(max(t0, t1).x, max(t0, t1).y), max(t0, t1).z), scene_t);
    if (t_exit <= t_enter) {
        out_rgba[out_i] = vec4f(bg_rgb, 1.0);
        return;
    }
    let steps = max(lp.dims_hash.w, 1u);
    let sh_steps = lp.extra.x;
    let dt = (t_exit - t_enter) / f32(steps);
    let dscale = max(lp.cam_pos.w, 0.0);
    let sun_d = normalize(lp.sun_dir.xyz);
    let phase = hg_phase(dot(rd, sun_d), clamp(lp.cam_fwd.w, -0.95, 0.95));
    let sigma_s = lp.scatter_rgb.xyz * dscale;
    let sigma_a = vec3f(max(lp.cam_right.w, 0.0) * dscale);
    let sigma_t = sigma_s + sigma_a;
    var trans = vec3f(1.0);
    var rad = vec3f(0.0);
    for (var s = 0u; s < steps; s = s + 1u) {
        let p = lp.cam_pos.xyz + rd * (t_enter + (f32(s) + 0.5) * dt);
        let d = sample_density_trilinear(p);
        if (d > 1e-6) {
            let st_d = sigma_t * d;
            let step_t = exp(-st_d * dt);
            var sun_t = vec3f(1.0);
            if (lp.cam_up.w > 0.0) {
                if (lp.extra.y != 0u && trace_bvh_t(p, sun_d, true) < 1e19) {
                    sun_t = vec3f(0.0);
                } else if (sh_steps > 0u) {
                    let s_exit = max(ray_box_t_exit(p, sun_d), 0.0);
                    let sdt = s_exit / f32(sh_steps);
                    var od = 0.0;
                    for (var k = 0u; k < sh_steps; k = k + 1u) {
                        od = od + sample_density_trilinear(p + sun_d * ((f32(k) + 0.5) * sdt)) * sdt;
                    }
                    sun_t = exp(-sigma_t * od);
                }
            }
            let src = sigma_s * d * phase * sun_t * lp.sun_col.xyz * lp.cam_up.w + lp.emission_rgb.xyz * d;
            let contrib = select(src * dt, src * (vec3f(1.0) - step_t) / max(st_d, vec3f(1e-6)), any(st_d > vec3f(1e-5)));
            rad = rad + trans * contrib;
            trans = trans * step_t;
            if (max(max(trans.x, trans.y), trans.z) < 1e-4) { break; }
        }
    }
    let avg_t = (trans.x + trans.y + trans.z) / 3.0;
    out_rgba[out_i] = vec4f(rad + trans * bg_rgb, avg_t);
}
"#;

/// Render a sparse OpenVDB volume directly composited with solid BVH meshes (zero dense `side^3`
/// expansion, `<= 7` storage buffers within WebGPU defaults):
/// - Primary raymarch stops at exact `bg_depth` (or `occluders` BVH hit distance when `bg_depth` is empty).
/// - Volumetric sun shadow rays cast exact BVH occlusion rays against `occluders` (real god-ray shadows!).
/// - Background HDR `bg_rgb` is attenuated through Beer-Lambert transmittance `trans`.
pub fn render_sparse_vdb_mesh_shadowed_gpu(
    vdb: &GpuSparseVdb,
    cfg: &SparseLitVolumeConfig,
    occluders: &[&aether_geometry::Mesh],
    bg_rgb: &[[f32; 3]],
    bg_depth: &[f32],
) -> Result<Vec<[f32; 4]>, String> {
    if vdb.channels != 1 {
        return Err("sparse_vdb: mesh-shadowed composite requires scalar N=1 grid".into());
    }
    if cfg.width == 0 || cfg.height == 0 {
        return Err("sparse_vdb: empty image dimensions".into());
    }
    let px_count = (cfg.width as usize) * (cfg.height as usize);
    let has_bg = !bg_rgb.is_empty() && bg_depth.len() == px_count && bg_rgb.len() == px_count;
    if (!bg_rgb.is_empty() || !bg_depth.is_empty()) && !has_bg {
        return Err("sparse_vdb: bg_rgb and bg_depth must both be empty or have width*height entries".into());
    }
    let (nodes, tris) = build_occ_bvh(occluders);
    let has_bvh = !nodes.is_empty();

    let norm = |v: [f32; 3]| -> [f32; 3] {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-8);
        [v[0] / l, v[1] / l, v[2] / l]
    };
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let fwd = norm([cfg.cam_target[0] - cfg.cam_pos[0], cfg.cam_target[1] - cfg.cam_pos[1], cfg.cam_target[2] - cfg.cam_pos[2]]);
    let up_ref = if fwd[2].abs() > 0.95 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
    let right_n = norm(cross(fwd, up_ref));
    let up_n = norm(cross(right_n, fwd));
    let tan_half = (cfg.fov_deg.to_radians() * 0.5).tan();
    let aspect = cfg.width as f32 / cfg.height as f32;
    let right = [right_n[0] * tan_half * aspect, right_n[1] * tan_half * aspect, right_n[2] * tan_half * aspect];
    let up = [up_n[0] * tan_half, up_n[1] * tan_half, up_n[2] * tan_half];

    let mut params = Vec::with_capacity(272);
    for x in vdb.background { push_f32(&mut params, x); }
    for row in vdb.world_to_index { for x in row { push_f32(&mut params, x); } }
    for x in [
        cfg.cam_pos[0], cfg.cam_pos[1], cfg.cam_pos[2], cfg.density_scale,
        fwd[0], fwd[1], fwd[2], cfg.anisotropy_g,
        right[0], right[1], right[2], cfg.absorption_sigma,
        up[0], up[1], up[2], cfg.sun_intensity,
        cfg.box_min[0], cfg.box_min[1], cfg.box_min[2], 0.0,
        cfg.box_max[0], cfg.box_max[1], cfg.box_max[2], 0.0,
        cfg.scatter_albedo[0], cfg.scatter_albedo[1], cfg.scatter_albedo[2], 0.0,
        cfg.sun_dir[0], cfg.sun_dir[1], cfg.sun_dir[2], 0.0,
        cfg.sun_color[0], cfg.sun_color[1], cfg.sun_color[2], 0.0,
        cfg.emission_rgb[0], cfg.emission_rgb[1], cfg.emission_rgb[2], 0.0,
    ] {
        push_f32(&mut params, x);
    }
    for u in [cfg.width, cfg.height, vdb.hash_mask, cfg.steps.max(1), cfg.shadow_steps, u32::from(has_bvh), u32::from(has_bg), 0] {
        push_u32(&mut params, u);
    }

    let mut node_bytes = Vec::with_capacity(nodes.len().max(1) * 32);
    for nd in &nodes {
        for x in nd.bmin { push_f32(&mut node_bytes, x); }
        push_u32(&mut node_bytes, nd.left_or_first);
        for x in nd.bmax { push_f32(&mut node_bytes, x); }
        push_u32(&mut node_bytes, nd.count);
    }
    if node_bytes.is_empty() { node_bytes.resize(32, 0); }

    let mut tri_bytes = Vec::with_capacity(tris.len().max(1) * 48);
    for tr in &tris {
        for x in tr.v0 { push_f32(&mut tri_bytes, x); } push_f32(&mut tri_bytes, 0.0);
        for x in tr.e1 { push_f32(&mut tri_bytes, x); } push_f32(&mut tri_bytes, 0.0);
        for x in tr.e2 { push_f32(&mut tri_bytes, x); } push_f32(&mut tri_bytes, 0.0);
    }
    if tri_bytes.is_empty() { tri_bytes.resize(48, 0); }

    let (tw, th) = if has_bg { (cfg.width, cfg.height) } else { (1u32, 1u32) };
    let mut bg_bytes = Vec::with_capacity((tw * th * 16) as usize);
    if has_bg {
        for i in 0..px_count {
            for x in bg_rgb[i] { push_f32(&mut bg_bytes, x); }
            push_f32(&mut bg_bytes, bg_depth[i]);
        }
    } else {
        for x in [0.0f32, 0.0, 0.0, 1e20] { push_f32(&mut bg_bytes, x); }
    }

    let (device, queue, _) = vulkan_device()?;
    static PIPE: OnceLock<wgpu::ComputePipeline> = OnceLock::new();
    let pipe = cached_compute_pipeline(&PIPE, &device, "sparse_vdb_mesh_composite", SPARSE_MESH_COMPOSITE_WGSL);
    let out_len = px_count * 16;
    let ub = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &params, usage: wgpu::BufferUsages::UNIFORM });
    let hb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &vdb.hash_table_bytes, usage: wgpu::BufferUsages::STORAGE });
    let tb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &vdb.tiles_bytes, usage: wgpu::BufferUsages::STORAGE });
    let lhb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &vdb.leaf_headers_bytes, usage: wgpu::BufferUsages::STORAGE });
    let lvb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &vdb.leaf_values_bytes, usage: wgpu::BufferUsages::STORAGE });
    let nb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &node_bytes, usage: wgpu::BufferUsages::STORAGE });
    let trb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &tri_bytes, usage: wgpu::BufferUsages::STORAGE });
    let ob = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: out_len as u64, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let rb = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: out_len as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
    let bg_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("sparse_vdb_bg"),
        size: wgpu::Extent3d { width: tw, height: th, depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba32Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        bg_tex.as_image_copy(), &bg_bytes,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(tw * 16), rows_per_image: Some(th) },
        wgpu::Extent3d { width: tw, height: th, depth_or_array_layers: 1 },
    );
    let bg_view = bg_tex.create_view(&Default::default());
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None, layout: &pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: ub.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: hb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: tb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: lhb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 4, resource: lvb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 5, resource: nb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 6, resource: trb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 7, resource: ob.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(&bg_view) },
        ],
    });
    let mut enc = device.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, &bg, &[]);
        pass.dispatch_workgroups(cfg.width.div_ceil(8), cfg.height.div_ceil(8), 1);
    }
    enc.copy_buffer_to_buffer(&ob, 0, &rb, 0, out_len as u64);
    queue.submit(Some(enc.finish()));
    let slice = rb.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
    device.poll(wgpu::Maintain::Wait);
    rx.recv().map_err(|_| "sparse_vdb mesh composite readback dropped".to_string())?.map_err(|e| e.to_string())?;
    let data = slice.get_mapped_range();
    let mut out = Vec::with_capacity(px_count);
    for c in data.chunks_exact(16) {
        out.push([
            f32::from_le_bytes([c[0], c[1], c[2], c[3]]),
            f32::from_le_bytes([c[4], c[5], c[6], c[7]]),
            f32::from_le_bytes([c[8], c[9], c[10], c[11]]),
            f32::from_le_bytes([c[12], c[13], c[14], c[15]]),
        ]);
    }
    drop(data);
    rb.unmap();
    Ok(out)
}
