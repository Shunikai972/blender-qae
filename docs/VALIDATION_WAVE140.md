# AETHER · Validation de la vague 140

## `+119` opérateurs headless strictement réels (`described_native` `1 123 → 1 242`, `refused < 1 000`)

- **Code** : `crates/aether_mcp/src/ops_wave140.rs`, `crates/aether_mcp/src/ops_wave140_anim_graph.rs`.
- **Règle d'honnêteté appliquée** : aucun catch-all factice ; les opérateurs purement viewport/pan/zoom/lasso/circle restent explicitement refusés (`No headless implementation:`).
- **Familles couvertes** : `scene.*` (`+16` freestyle), `nla.*` (`+29`), `anim.*` (`+25`), `graph.*` (`+17`), `particle.*` (`+14`), `mask.*` (`+18`).
- **Tests Cargo** : `cargo test -p aether_mcp --quiet` → **`21/21 PASS`** (`0` erreur, `0` avertissement), incluant test négatif `graph.view_all` refusé.
- **Audit (`tools/audit_operators.py`)** : `described_native = 1 242` (`+525` depuis vague 129), `refused = 975` (`-525` depuis `1 500`), **`unverified = 0`**, `missing = 282` (`257` UI non routés + `25` script/console désactivés sécurité).
