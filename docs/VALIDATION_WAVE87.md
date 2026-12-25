# AETHER · Validation de la vague 87

Référence Blender 5.2.2 LTS, tag `v5.2.2`, révision `d13f752e3b9c`. Mesures dans [wave87_parity_report.json](../mapping/wave87_parity_report.json).

## Évolutions livrées (pur Rust, `#![forbid(unsafe_code)]`, **zéro gabarit `.blend`**)

- **`crates/aether_dna/src/writer/scene_full.rs`** : écrivain autonome complet `export_full_blend_scene` appuyé uniquement sur le dictionnaire SDNA `blender522.sdna` (134 572 octets) :
  - Collections nommées (`GR` + `CollectionChild` tous émis immédiatement sous la collection maître),
  - Hiérarchie parent/enfant (`Object.parent` résolu avant émission),
  - Matériaux PBR autonomes (`MA` : `r/g/b/a`, `metallic`, `roughness`, tableau `Mesh.mat` + `totcol`),
  - Caméras (`CA`, `OB_CAMERA=11`, `lens`, `sensor_x`, `ortho_scale`, `clipsta/clipend`, `Scene.camera`),
  - Lumières (`Lamp` SDNA Blender 5.2.2, `energy_new`, `OB_LAMP=10`, `POINT`/`SUN`/`SPOT`/`AREA`),
  - Piles `ModifierData` éditables en direct (`Bevel`, `Subsurf`, `Mirror`, `Solidify`, `Array`),
  - Sortie brute ou compressée Zstd (`wrap_zstd_raw_frame`).
- Correction critique de format `.blend` : les blocs `DATA` `CollectionChild` doivent tous précéder les blocs ID `GR` enfants afin d’être rattachés à la collection maître.
- **`crates/aether_dna/examples/scene87.rs`** & **`tests/differential/verify_wave87.py`**.

## Tests round-trip Blender 5.2.2 LTS (`2 / 2 PASS — 0 FAIL`)

| Contrôle | `full_raw.blend` | `full_zstd.blend` |
|---|---|---|
| `fps` | `30` | `30` |
| `collections` | `["Props", "Rig"]` | `["Props", "Rig"]` |
| Parent / monde (`Orb` enfant de `Hero`) | `[1.0, 0.0, 3.0]` | `[1.0, 0.0, 3.0]` |
| Source `Hero` vs évalué Blender (`Bevel`+`Subsurf`) | `[8, 6]` → `[170, 168]` | `[8, 6]` → `[170, 168]` |
| Modificateurs éditables | `HeroBevel (BEVEL)`, `HeroSub (SUBSURF)` | `HeroBevel (BEVEL)`, `HeroSub (SUBSURF)` |
| Matériaux | `ArmorGold (m=0.9, r=0.25)`, `CrystalBlue (m=0.1, r=0.1)` | identiques |
| Caméra active | `MainCam` (`lens=35.0`) | `MainCam` (`lens=35.0`) |
| Lumière | `KeySun` (`SUN`, `energy=4.5`) | `KeySun` (`SUN`, `energy=4.5`) |

Relecture Rust confirmée via `BlendFile::from_bytes` (`2` maillages extraits).

## Limites connues

- Les arbres de nœuds `ShaderNodeTree`/`GeometryNodeTree`, armatures, actions/FCurves, contraintes, ShapeKeys et NLA ne sont pas encore intégrés dans `export_full_blend_scene` (les exporteurs spécialisés `writer_rig`, `writer_anim`, `writer_combined` conservent leurs gabarits jusqu’à migration).
