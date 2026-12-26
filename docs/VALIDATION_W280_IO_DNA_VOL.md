# Wave 280 Validation — `aether_io` Image Codecs, `aether_dna` SDNA Evolution & `aether_volumes` Parity

**Reference:** Blender `5.2.2 LTS` (hash `d13f752e3b9c`)  
**Safety & Dependencies:** `#![forbid(unsafe_code)]`, zero Rust compiler warnings, zero new external crates (`Cargo.toml` / `Cargo.lock` untouched).  
**Cargo Target:** `target/sub_io_dna` (`--offline`)

## Summary

| Suite | Kind | Pass / Total | Max Abs Error | Report |
| --- | --- | --- | --- | --- |
| `cargo test --lib -p aether_io` | Unit tests | **80 / 80** | — | — |
| `cargo test --lib -p aether_dna` | Unit tests | **11 / 11** | — | — |
| `cargo test --lib -p aether_volumes` | Unit tests | **3 / 3** | — | — |
| `verify_w280_images.py` | Live Blender 5.2.2 LTS round-trip + guards | **37 / 37** | `0.000e+00` | [w280_images_parity_report.json](../mapping/w280_images_parity_report.json) |
| `verify_w280_dna.py` | Live Blender 5.2.2 LTS `DNA1` (11) + synthetic 32-bit BE/evolution/guards (6) | **17 / 17** | `0.000e+00` | [w280_dna_parity_report.json](../mapping/w280_dna_parity_report.json) |
| `verify_w280_volumes.py` | Analytic PDE/conservation invariants (11) + live Blender OpenVDB GN (2) | **13 / 13** | `1.032e-01` | [w280_volumes_parity_report.json](../mapping/w280_volumes_parity_report.json) |

`cargo check --offline --target-dir target/sub_io_dna -p aether_io --example w280_images -p aether_dna --example w280_dna -p aether_volumes --example w280_volumes --message-format=short` completed with **0 warnings** (exit 0).

---

## 1. `io.images` Pure-Rust Codecs (`crates/aether_io/src/image_codecs.rs`)

Implemented without duplicating existing `dpx_rgb10.rs` (DPX RGB10) or `exr*.rs` (OpenEXR), and reusing the crate's existing pure-Rust `zlib_compress_fixed_lz77` and `zlib_decompress`:

- **TARGA (`.tga`)**: uncompressed (`image_type = 2`) and RLE (`image_type = 10`, scanline-bounded packets) 24-bit BGR and 32-bit BGRA, supporting bottom-up (`desc & 0x20 == 0`) and top-down (`desc & 0x20 != 0`) origins plus horizontal flip on decode. Rejects colormapped/interlaced/unsupported bpp/truncation/packet overflow.
- **BMP (`.bmp`)**: uncompressed 24-bit BGR (with 4-byte row padding) and 32-bit BGRA `BITMAPINFOHEADER` (`BI_RGB = 0`), bottom-up and top-down heights, plus 32-bit `BI_BITFIELDS` decode with mask overlap checks.
- **Radiance HDR (`.hdr`)**: Ward RGBE uncompressed and adaptive scanline RLE (`-Y h +X w`, matching Blender `radhdr.cc` / `IMB_loadhdr`: `c * 2^(e - 136)`). RLE compressed the `19×13` fixture from `1035` bytes down to `424` bytes. Rejects negative/non-finite floats and invalid RLE counts/truncation.
- **PNG (`.png`)**: RGB8 (`color_type = 2`) and RGBA8 (`color_type = 6`) encoder using the `Sub` filter + shared pure-Rust RFC 1950/1951 LZ77 zlib; decoder supports 8-bit non-interlaced color types `0/2/3/4/6`, `PLTE`/`tRNS`, full per-chunk CRC32 verification, Adler-32 check, and all 5 RFC 2083 scanline unfilters (`None`, `Sub`, `Up`, `Average`, `Paeth`).
- **Round-trip verified:** All 19×13 non-4-byte-aligned fixtures passed `Blender → AETHER → Blender` with **`max_abs_error = 0.0`**, including `TARGA_RAW` RGB, `TARGA` RLE RGBA, synthetic bottom-up RGBA TGA, `BMP` RGB/RGBA, `PNG` RGB/RGBA, and `HDR` RLE/raw.
- **Note on PPM/PFM:** Probed live against Blender 5.2.2 LTS; `bpy.data.images.load` fails with `ERROR IMB_load_image_from_memory: unknown file-format` for both `.ppm` and `.pfm`, so they were intentionally excluded.

## 2. `dna.sdna` 32/64-bit, Endianness & Field Evolution (`crates/aether_dna/src/sdna_compat.rs` + `lib.rs` fixes)

### Real bugs found & fixed in `crates/aether_dna/src/lib.rs`
1. **Blender 5.x `ID.name` silent truncation (`read_id_name`)**: Previously hardcoded to `66` bytes; Blender 5.2.2 LTS expanded `MAX_ID_NAME` to **`258`** bytes (`ID.name` SDNA size `258`). Updated to read `ID.name`'s actual SDNA field size (falling back to `66` only if absent), verified live with a 95-char object name.
2. **Unchecked `DNA1` block slice end (`from_bytes`)**: Replaced `dna_block.data_offset + dna_block.len` with `checked_add`.
3. **Negative `BHead4` / `SmallBHead8` / `LargeBHead8` length wrap (`parse_bheads`)**: Replaced `as usize` / `.max(0)` with `usize::try_from(...)`, explicitly rejecting negative block lengths.
4. **Malformed/non-aligned `DNA1` panic & overflow guards (`parse_sdna`, `parse_sdna_member_name`)**: Guarded `read_cstr_list` against `*pos > d.len()` after 4-byte alignment padding and unchecked `count`, plus `checked_mul` / `checked_add` on array dimensions, field sizes, and struct offsets.
5. **Zstd skippable frame offset overflow (`decompress_if_needed`)**: Added `checked_add` and `<= bytes.len()` bounds check.

### New schema-evolution reconstructor (`sdna_compat.rs`)
- `reconstruct_struct` implements Blender `dna_genfile.cc`-style field remapping across source/target `SdnaSchema`, handling added (zero-filled), removed (dropped), and reordered fields, `32↔64`-bit pointer width conversion (rejecting lossy `64→32` upper-bit truncation), `LE↔BE` endianness swaps, `char[]` resizing (e.g., `ID.name[66]` → `ID.name[258]`), embedded nested structs, and safe scalar conversions.
- `build_legacy_blend` / `encode_sdna` enable end-to-end `BlendFile::from_bytes` tests for 32-bit BE (`BLENDER_V279`) and 64-bit LE evolved schemas.
- **Live Blender 5.2.2 LTS `DNA1` checks (11/11 PASS):** `BLENDER17-01v0502`, Zstd, 8-byte LE pointers, `993` SDNA structs, `ID.name` size `258` with 95-char object name intact, and verified field layouts for `FileGlobal`, `Scene`, `Object` (including `size`), `Mesh` (`totvert`, `totedge`, `totpoly`, `totloop`, `attribute_storage`), `Material`, `bArmature`, `bAction`, and `ModifierData`, plus named `MA`/`AR`/`AC` block reads.
- **Synthetic fixtures & guards (6/6 PASS):** `BLENDER_V279` 32-bit BE parse, 32-bit BE → 64-bit LE evolved `Object` reconstruction (`copied=5, widened=3, zeroed_added=1, dropped_removed=1, converted_pointers=1, max_abs_error=0.0`), `64→32` pointer truncation rejection, bad magic rejection, truncated header rejection, and negative `BHead4` length rejection.

## 3. `aether_volumes` Parity & Analytic Invariants (`examples/w280_volumes.rs`)

Checks are strictly separated between **analytic PDE/conservation invariants** and **live Blender 5.2.2 LTS OpenVDB Geometry Nodes**:

### Analytic PDE & conservation invariants (11/11 PASS)
- **MAC projection (`mac.rs`)**:
  - Open-surface (Air Dirichlet `p = 0`): `||div||_inf` dropped `10.0 → 3.021e-10` in `37` iters.
  - Closed-box (solid walls + gauge pin): `||div||_inf` dropped `12.5 → 2.495e-10` in `49` iters, `closed_wall_leak = 0.0`.
  - Obstacle-in-channel: `||div||_inf = 2.091e-10` in `72` iters.
- **Gas advection & reaction (`gas.rs`)**:
  - 30-step buoyant plume with internal solid block (`dissipation = cooling = burn_rate = 0`): smoke mass error **`6.939e-17`**, `com_z: 0.625 → 0.7338 m`, `max_div_after = 2.371e-09`, `min_scalar = 0.0`, `solid_leak = 0.0`.
  - Reaction kinetics: exact match (`burned_err = 0.0`, `smoke_err = 0.0`).
  - Transactional CFL rejection leaves `frame` and `density` unchanged.
- **FLIP liquid (`liquid_surface.rs`, `mac.rs`) & Surface Nets (`lib.rs`)**:
  - Deterministic marker reseeding (`1 → 4` markers, bit-identical across runs).
  - Single-marker `marker_sdf` vs exact sphere SDF: `max_abs_error = 1.425e-08`.
  - 4-step FLIP simulation: 8/8 particles retained in bounds, `flip_max_div = 7.781e-16`.
  - UV-sphere Surface Nets volume convergence (`input_mesh_vol = 4.1219`, analytic `4/3 π = 4.1888`): `vs = 0.30 → 3.7003` (err `0.4216`), `vs = 0.15 → 4.0187` (err `0.1032`, ratio **`0.2449`**, matching $O(h^2)$).

### Live Blender 5.2.2 LTS OpenVDB Geometry Nodes (2/2 PASS)
- `GeometryNodeMeshToVolume` (`Voxel Size = 0.15`, `Interior Band Width = 0.15`) → `GeometryNodeVolumeToMesh` (`Threshold = 0.1`): AETHER `4.0187` vs Blender `4.1395` (**`2.92%`** relative volume diff, bbox error **`0.0377`**).
- `GeometryNodePointsToVolume` (`Voxel Size = 0.25`, `Radius = 0.45`, 6 points) → `GeometryNodeVolumeToMesh`: AETHER `0.8666` vs Blender `0.9843` (`11.95%` relative volume diff, bbox error **`0.0371`**).

---

## Remaining Honest Gaps
- **Out-of-scope image codecs** (not feasible cleanly without external codecs/deps): `AVIF`, `JPEG2000`, `WebP` (VP8/VP8L/AV1 entropy coding), `JPEG`, `TIFF`, `CINEON`, `IRIS`, `FFMPEG`; `PPM`/`PFM` are not supported by Blender 5.2.2 LTS `bpy.data.images.load`.
- **PNG codec limits**: Encode writes 8-bit RGB/RGBA with `Sub` filter and Fixed-Huffman LZ77 (no dynamic Huffman encoder or adaptive per-row filter selection); decode rejects Adam7 interlaced and 1/2/4/16-bit PNGs.
- **HDR codec limits**: Header `EXPOSURE=` / `GAMMA=` scaling factors are ignored on decode (raw RGBE values are returned); `32-bit_rle_xyze` is rejected.
- **SDNA evolution limits**: `sdna_compat.rs` converts fixed structs/pointers/scalars/char-arrays/embedded structs; it does not replay Blender's version-patch C++ code (`versioning_*.cc`) or remap function-pointer/custom-data semantics.
- **Volumes / Mantaflow parity**: Mantaflow C++ solver internals (`upstream/blender/intern/mantaflow/`) are **not** compared bitwise (noise, combustion, adaptive domain, and Mantaflow's exact PCG/FLIP seeding differ). Live Blender comparison covers OpenVDB Geometry Nodes volume-surface reconstruction only, while MAC/gas/FLIP dynamics are verified against analytic PDE and conservation invariants.
