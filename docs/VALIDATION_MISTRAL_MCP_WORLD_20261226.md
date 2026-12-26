# Mistral supervised validation — MCP world transforms (2026-12-26)

## Proven results

Native Rust CLI rebuilt twice after integrating MCP, Bpy and SDF fixes. Initial compilation rejected two missing match-arm commas in extended.rs; fixed only those two bytes, with a retained backup. First valid CLI SHA-256 `7f20dd1dc1975b5830cb4b723f98cdccecac95ec56af314e47f6315416eee9f1`; transport suite triggered a rebuild of aether_nodes and dependents. All four Blender differential suites were rerun against the final CLI SHA-256 `3e6c227e72836cc37502a0e17879748922b17529952389210bcfb9f67ee9efd2` without changing the executable during tests. Blender 5.2.2 LTS build `d13f752e3b9c` used as reference.

| Test | Result | Evidence |
|---|---:|---|
| Parent world / cycle rejection | 6/6 | mapping/mistral_parent_world_mcp_report.json |
| World routes | 9/9 | mapping/mistral_world_routes_report.json |
| Named scene exports GLB, USDA, FBX ASCII | 5/5 | mapping/mistral_scene_exports_report.json |
| Evaluated transforms / dimensions / area | 22/22 | mapping/mistral_evaluated_transform_report.json |
| Native MCP transport | 15 responses per transport, no unexpected errors | mapping/mistral_ai_mcp_parity_report.json |
| Geometry and Python Rust unit tests | 25 + 8 = 33/33 | target/mistral_supervisor/bpy_sdf_real_after.log |

Final native scaled/rotated child center (10,4,0), dimensions (6,4,8), surface 208 m² match Blender within test tolerance; original incorrect 24 m² and dimensions (2,2,2) are captured in preintegration evidence. Source bounds remain local, parenting cycles fail atomically, child/grandchild exported positions match the reference for GLB, USDA and ASCII FBX. All five scripts exited zero. Unit tests include previous geometry tests; no duplicate total claim.

## Reproduction and limits

`cargo test --locked --offline -j1 --target-dir target/mistral_supervisor/build -p aether_python -p aether_geometry --lib`

`cargo build --locked --offline -j1 --target-dir target/mistral_supervisor/build -p aether_cli --bin aether`

Run `tests/differential/verify_mistral_parent_world_mcp.py`, `verify_mistral_world_routes.py`, `verify_mistral_scene_exports.py`, `verify_mistral_evaluated_transform.py`, `verify_mistral_ai_mcp.py` with the project Python environment. The transport script may rebuild the executable; rerun the four Blender differential checks if its hash changes.

Baselines and first passing reports are saved separately in target/mistral_supervisor. This is scoped verification of tested operators, static exports, measurements, and transports. Not a claim of full Blender parity, full format conformance, rendering or animated/skinned export parity, or a full workspace test after these changes.