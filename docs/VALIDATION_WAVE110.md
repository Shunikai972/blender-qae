# VALIDATION_WAVE110 — `.blend` autonomes sans gabarit : `Drivers` (`AnimData.drivers`) et `GeometryNodeTree` (`NodesModifierData`)

- **Date** : 2026-12-24
- **Référence** : Blender `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Implémentation Rust (`#![forbid(unsafe_code)]`)** :
  - `crates/aether_dna/src/writer/scene_ext110.rs` (nouveau module) :
    - `emit_driver_blocks` : émission autonome `FCurve` (`flag = 3`, `extend = 1`, `auto_smoothing = 1`, `BezTriple[2]` linéaire `(0,0) → (1,1)`) + `ChannelDriver` (`flag = DRIVER_FLAG_RENAMEVAR = 16`, `type = DRIVER_TYPE_SUM = 2`) + `DriverVar` (`DVAR_TYPE_TRANSFORM_CHAN = 3`) + `DriverTarget` (`DTAR_FLAG_STRUCT_REF | DTAR_FLAG_ID_OB_ONLY = 3`, `idtype = ID_OB = 0x424F`).
    - `build_nodes_modifier_block` (`NodesModifierData`, `eModifierType_Nodes = 57`).
    - `emit_geometry_node_tree` : bloc ID `"NT"` `bNodeTree` (`NTREE_GEOMETRY = 3`, `GeometryNodeTree`), `bNodeTreeInterface` (`NodeTreeInterfaceItemType::Socket = 1`, `Socket_0`/`Socket_1`, chaînes placées dans le segment `DATA` post-`NT`), graphe `NodeGroupInput → GeometryNodeTransform(Translation=[0,0,1.5], Scale=[1,1,1]) → NodeGroupOutput`.
  - `crates/aether_dna/src/writer/scene_full.rs`, `writer.rs`, `lib.rs` : intégration dans `BlendFullScene` (`drivers`, `geo_node_trees`) et mise à jour des exemples `scene87`, `scene99`, `scene101` + ajout `scene110`.
- **Correctifs de parité détectés par le test live** :
  1. `NodeTreeInterfaceItemType::Socket = 1` (et non `0`).
  2. Chaînes `bNodeTreeInterfaceSocket` déplacées après le bloc ID `"NT"` pour résider dans sa `DATA map` (évite `strlen(NULL)` dans `decl::Custom::build`).
  3. `DriverTarget.flag = 3` (`DTAR_FLAG_STRUCT_REF | DTAR_FLAG_ID_OB_ONLY`) requis par `deg_builder_relations.cc:2070` pour relier `DriverSrc.TRANSFORM_FINAL → Driven.DRIVER`.
  4. `ChannelDriver.flag = 16` (`DRIVER_FLAG_RENAMEVAR`), `FCurve` avec `BezTriple[2]` linéaire et `AnimData.act_influence = 1.0`.
- **Résultats (`tests/differential/verify_wave110.py` → `mapping/wave110_parity_report.json`) : `2 / 2 PASS`** :
  - `ext110_raw.blend` : driver `SUM` valide (`2.25` à f1 → **`4.0`** à f25), `GeometryNodeTree` évalué (`geo_z = [1.0, 2.0]`), ré-enregistré par Blender et relu par `BlendFile::open`.
  - `ext110_zstd.blend` : identique (`2.25 → 4.0`, `geo_z = [1.0, 2.0]`), ré-enregistré et relu par `BlendFile::open`.
- **Tests Cargo** : `cargo test -p aether_dna --quiet` → **`7 / 7 PASS`** (`0` erreur, `0` avertissement).
