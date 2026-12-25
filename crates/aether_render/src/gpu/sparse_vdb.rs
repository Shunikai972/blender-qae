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
    } else {
        // Row-vector affine world-space query -> nearest index voxel.
        let w = vec3f(bitcast<f32>(q.x), bitcast<f32>(q.y), bitcast<f32>(q.z));
        let idx_f = w.x * params.w2i_0.xyz + w.y * params.w2i_1.xyz + w.z * params.w2i_2.xyz + params.w2i_3.xyz;
        let pi = vec3i(floor(idx_f + vec3f(0.5)));
        results[i] = sample_sparse_index(pi);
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
