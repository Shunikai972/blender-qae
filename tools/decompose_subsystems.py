"""Generate mapping/subsystem_decomposition.json (Wave 124 — Sections 17 & 19).
Decomposes all general TESTED `subsystem.*` entries in mapping/features.json into
concrete Blender source dirs (measured file count), verified Rust crates, linked parity
reports, covered atomic capabilities, uncovered gaps, and exact next actions.
Never promotes any whole subsystem to PARITY_VERIFIED.
"""
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

SUBSYSTEM_MAP = {
    "CMakeLists.txt": ([], ["wave128"], "Pinned upstream MSVC/Ninja Release build, generated DNA/RNA and executable version smoke test", "Clang AST analysis and upstream test suite"),
    "animrig": (["aether_animation", "aether_rigging"], ["wave99", "wave101", "wave110", "wave89_90", "wave139"], "Layered Actions, slots, FCurves, Bezier/Cycle/Extrapolation, NLA, Drivers(SUM), Pose, autoside_names, rotation_mode_set", "Full action layers blending, arbitrary python drivers disabled by default"),
    "asset_system": (["aether_scene"], ["wave138"], "Asset metadata + real blender_assets.cats.txt catalog index parser/writer verified vs Blender 5.2.2", "Preview thumbnail gallery UI"),
    "blendthumb": (["aether_dna"], ["wave138"], "DNA header/preview TEST block parser & encoder roundtrip verified", "PNG-compressed preview encoding inside .blend save"),
    "blenfont": (["aether_ui"], ["wave138"], "Minimal bitmap/HUD text + SFNT head/hhea/hmtx metrics parser & line wrapping verified on real TTF", "Full FreeType/OpenType glyph shaping & kerning"),
    "blenkernel": (["aether_core", "aether_scene", "aether_geometry", "aether_modifiers", "aether_physics"], ["wave84", "wave87", "wave99", "wave101", "wave110", "wave116", "wave129"], "Scene/Object/Mesh/Collection/Modifier/Curve/GPencil-v3 kernels", "Full Metaball/Lattice/Speaker/MovieClip kernels"),
    "blenlib": (["aether_math", "aether_core", "aether_memory"], ["wave84"], "Vectors, matrices, quaternions, BVH, spatial hash, deterministic seeds", "BLI full container/task-pool surface"),
    "blenloader": (["aether_dna"], ["wave87", "wave99", "wave101", "wave110", "wave116", "wave141"], "Standalone template-free .blend v5 writer (raw & Zstd) incl. World, Curve, MetaBall + reader", "Library override roundtrip"),
    "blenloader_core": (["aether_dna"], ["wave87", "wave99"], "SDNA1 schema parser & block/pointer relocation", "Older pre-5.0 legacy version patching"),
    "blentranslation": (["aether_core"], ["wave135"], "UTF-8 strings + pure-Rust GNU Gettext .mo binary catalog parser verified on Blender 5.2.2 fr/blender.mo", "Runtime plural-form expressions & full UI string binding"),
    "bmesh": (["aether_bmesh"], ["wave85"], "BMesh edit ops, selection, extrude, inset, bevel, bridge, dissolve, cleanup", "Exact arbitrary non-manifold boolean edge cases"),
    "compositor": (["aether_compositor", "aether_render"], ["wave86", "wave131"], "90 real_compute compositor nodes + Vulkan GPU compute compositor verified vs Blender 5.2.2", "Full multi-pass realtime compositor graph scheduler"),
    "cpucheck": (["aether_core"], ["wave138"], "Safe portable Rust target feature detection (SSE2/SSE4.1/AVX/AVX2/FMA/AVX-512F) verified on host CPU", "AVX-512 runtime dispatch kernels"),
    "datatoc": (["aether_dna", "aether_core"], ["wave135"], "Embedded blender522.sdna + pure-Rust OCIO .cube 3D LUT trilinear parser verified on filmic_desat_33.cube", "Icons/fonts embedded bundles"),
    "depsgraph": (["aether_depsgraph"], ["wave110"], "Topological evaluation, dirty flags, driver propagation", "Full COW multi-threaded frame evaluation graph"),
    "draw": (["aether_render"], ["wave117", "wave123", "wave130", "wave131"], "Vulkan PBR viewport, PCF 3x3 shadows, UV, HDRI, FaceId/WorldPos, BVH path tracer, NormalMap/Bump/Displacement", "Full EEVEE Next screen-space GI & probe cache"),
    "editors": (["aether_mcp", "aether_ui"], ["wave85", "wave98", "wave136", "wave139"], "1242 declared native operators across 61/77 modules (0 unverified, 16/77 modules with refusals)", "975 refused routes and 257 unrouted operators"),
    "freestyle": (["aether_io"], ["wave138"], "SVG freestyle exporter + 3D silhouette/boundary/crease edge extractor verified on cube projection", "Full Python style-module viewmap chaining"),
    "functions": (["aether_nodes"], ["wave86"], "55 real_compute FunctionNode evaluators & field math", "JIT/multi-function SIMD batch evaluation"),
    "geometry": (["aether_geometry", "aether_nodes"], ["wave84", "wave119", "wave129"], "Mesh, topology graph, SDF, BVH, manifold Surface Nets", "Full curves/hair/volume attribute domain transfer"),
    "gpu": (["aether_render"], ["wave117", "wave123", "wave127", "wave129", "wave130", "wave131"], "wgpu 24.0.5 Vulkan compute & render pipelines, HDR+guide OIDN, GPU compositor (AMD Radeon RX 6600)", "Bindless descriptors & GPU-driven indirect culling"),
    "ikplugin": (["aether_rigging"], ["wave89_90", "wave138"], "FABRIK/CCD IK solver & bone constraints verified vs Blender 5.2.2 2-bone IK", "Full iTaSC solver"),
    "imbuf": (["aether_io", "aether_materials"], ["wave122", "wave132"], "PNG/EXR(f32,f16,RLE,ZIP,PIZ,DWAA,DWAB,MultiPart,tiled mipmaps/ripmaps,deep NONE/RLE/ZIPS UINT/HALF/FLOAT,subsampled) codecs", "AVIF/JPEG2000/WEBP/DPX"),
    "io": (["aether_io"], ["wave129", "wave126", "wave132", "wave103", "wave109", "wave114", "wave115", "wave118", "wave121", "wave122"], "OBJ/STL/PLY/GLB/FBX(pivots+constraints)/USDC(recursive subLayers/refs/payloads)/USDA/ABC/OpenVDB(ZIP,BLOSC LZ4/Zlib/Zstd/bitshuffle)/EXR/MDD/PC2", "Full custom dict USD & multi-prim animation import"),
    "makesdna": (["aether_dna"], ["wave87", "wave99", "wave101", "wave110", "wave116"], "blender522.sdna parser & struct layout generator", "Automated C-header struct regen"),
    "makesrna": (["aether_rna"], ["wave60"], "4,012 structs / 76,856 typed RNA properties generated from Blender 5.2.2", "Full runtime RNA callback hooks"),
    "modifiers": (["aether_modifiers"], ["wave84"], "83/83 modifier types PARITY_VERIFIED in differential suites", "Deep multi-modifier interactive cage editing"),
    "nodes": (["aether_nodes"], ["wave86"], "564 classes (544 real_compute, 20 explicit_context_compute, 0 blind relays)", "Full numerical shader equivalence across all BSDF/volume variants"),
    "python": (["aether_python"], ["wave129"], "Safe non-exec bpy parser & operator registry (arbitrary Python disabled)", "Sandboxed optional scripting runtime"),
    "render": (["aether_render"], ["wave117", "wave123", "wave127", "wave129", "wave130", "wave131", "wave137"], "CPU BVH raytracer + Vulkan BVH path tracer (exact Cycles HSV/Fresnel/LayerWeight/Blackbody/Wavelength, HDR+guides OIDN, NormalMap/Bump/Displacement, bump_shadowing_term, VolumeAbsorption, multi-texture, linked WGSL graphs)", "Full Cycles MIS/SVM/OSL/spectral parity"),
    "sequencer": (["aether_sequencer"], ["wave98"], "Headless strip/timeline evaluation & edits", "Full FFmpeg video encode/decode & waveforms"),
    "shader_fx": (["aether_compositor"], ["wave138"], "GPencil/ShaderFX stack (Blur/Colorize/Pixelate/Rim/Shadow/Glow/WaveDistort) numerically verified", "Full realtime viewport GPencil FX stack"),
    "simulation": (["aether_physics", "aether_volumes"], ["wave111", "wave119", "wave121", "wave122"], "XPBD Cloth bending/self-collision, Rigid CCD/Coulomb/2-body, OpenVDB ZIP/BLOSC", "Full FLIP/Mantaflow solver parity"),
    "windowmanager": (["aether_ui", "aether_mcp"], ["wave85", "wave98", "wave129"], "Headless MCP server + local HTTP Vulkan supervision UI + Undo/Redo", "Native multi-window OS desktop shell"),
}

def count_files(d: Path) -> int:
    if not d.exists():
        return 0
    return sum(1 for p in d.rglob("*") if p.is_file())

def main():
    feats = json.loads((ROOT / "mapping/features.json").read_text("utf8"))
    reports = {p.stem.replace("_parity_report", ""): p.name for p in sorted((ROOT / "mapping").glob("*parity_report.json"))}
    rows = []
    for f in feats:
        fid = f["id"]
        if not fid.startswith("subsystem.") or f.get("status") != "TESTED":
            continue
        short = fid.split(".", 1)[1]
        crates, rep_keys, covered, uncovered = SUBSYSTEM_MAP.get(short, ([], [], "Unmapped", "Needs audit"))
        src_dir = ROOT / "upstream/blender/source/blender" / short
        if short == "CMakeLists.txt":
            src_dir = ROOT / "upstream/blender/source/blender/CMakeLists.txt"
        verified_crates = [c for c in crates if (ROOT / "crates" / c).exists()]
        linked_reports = [reports[k] for k in rep_keys if k in reports]
        rows.append({
            "id": fid,
            "status_in_features_json": "TESTED",
            "blender_source_dir": src_dir.relative_to(ROOT).as_posix(),
            "blender_source_files": 1 if src_dir.is_file() else count_files(src_dir),
            "rust_crates": verified_crates,
            "linked_parity_reports": linked_reports,
            "atomic_coverage_level": "PARTIALLY_PORTED_VERIFIED" if linked_reports else "FOUNDATION_OR_MINIMAL",
            "covered_atomic_capabilities": covered,
            "uncovered_gaps": uncovered,
            "next_action": f"Expand differential coverage for: {uncovered}",
        })
    out = {
        "blender_version": "5.2.2 LTS",
        "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
        "total_tested_subsystems_decomposed": len(rows),
        "with_linked_differential_reports": sum(1 for r in rows if r["linked_parity_reports"]),
        "subsystems": rows,
    }
    (ROOT / "mapping/subsystem_decomposition.json").write_text(json.dumps(out, indent=2), encoding="utf8")
    print(f"Decomposed {len(rows)} subsystems ({out['with_linked_differential_reports']} with linked differential reports)")

if __name__ == "__main__":
    main()
