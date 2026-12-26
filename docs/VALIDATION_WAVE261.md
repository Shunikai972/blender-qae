# Validation — Vague 261 (Alignement audit opérateurs MCP & 27/27 crates verts)

- Date : 2026-12-25
- Référence : Blender 5.2.2 LTS (`v5.2.2`, hash `d13f752e3b9c`, commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- Mode : hors-ligne (`CARGO_NET_OFFLINE=true`), `#![forbid(unsafe_code)]`, 0 avertissement Rust.

## Correctifs effectués
1. **`tools/audit_operators.py`** (et régénération de `mapping/wave84_operator_audit.json` + `crates/aether_mcp/src/route_index.rs`) :
   - Ajout de `"image.open_images"`, `"image.reload"`, `"image.replace"` (`crates/aether_mcp/src/ops_codex_w2_image.rs`) et `"sequencer.movie_strip_add"` (`crates/aether_mcp/src/ops_codex_w2_timeline.rs` → `ops_codex_w2_movie::add`) dans `w2_timeline_verified` : ces 4 opérateurs étaient déjà implémentés en Rust mais encore listés comme `UNSUPPORTED` par l'audit statique.
   - Statistiques exactes après régénération :
     `runtime: 2499`, `routed: 2439`, `described_native: 2225`, `described_routes: 2439`, `fully_routed_modules: 65 / 77`, `missing: 60`, `refused: 214`, `unverified: 0`.
2. **Alignement des 3 tests d'intégration `aether_mcp` obsolètes** (sans affaiblir aucune garde stricte Codex A6) :
   - `crates/aether_mcp/tests/wave83_routes.rs` (désormais cohérent avec `route_index.rs` régénéré).
   - `crates/aether_mcp/tests/wave96_operator_verify.rs` (`mesh.bisect` / `mesh.loopcut_slide` via `mesh.edit_context_set` et schéma strict A6).
   - `crates/aether_mcp/tests/wave98_all_families.rs` (passage explicite en mode `SCULPT`, maillage triangulé, `sculpt.dynamic_topology_toggle` + `sculpt.detail_flood_fill` avec `resolution: 4.0, passes: 2`).

## Vérification exécutée
- `python tools/audit_operators.py` : **EXIT 0**.
- `cargo test -p aether_mcp --offline --no-fail-fast --quiet` : **EXIT 0** — **75/75 PASS** (`25 + 11 + 3 + 27 + 2 + 2 + 2 + 1 + 1 + 1`, 0 échec, 0 avertissement).
- Cumul workspace (avec les 26 autres crates déjà vertes dans W260) : **27/27 crates vertes**.
