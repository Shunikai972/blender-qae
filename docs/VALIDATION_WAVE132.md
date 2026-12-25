# AETHER · Validation de la vague 132

## Formats & persistance : USDC externe récursif, FBX pivots/contraintes, Blosc ZLIB et OpenEXR deep multipart/UINT/RLE/subsampled

- **Référence Blender** : Blender `5.2.2 LTS`, commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c` (hash `d13f752e3b9c`).
- **Tests Cargo** : `cargo test -p aether_io --quiet` → **`44/44 PASS`**.
- **Suite différentielle** : `python tests/differential/verify_wave132.py` → **`4/4 PASS`**.
- **Rapport JSON** : [mapping/wave132_parity_report.json](../mapping/wave132_parity_report.json).

## Évolutions livrées

- `crates/aether_io/src/usdc_composition.rs` : support de `subLayers`, `payload`/`payloads`, suivi `custom_dicts`/`unresolved_assets` et résolveur récursif borné sans accès disque ambiant (`resolve_usdc_composition`, ordre LIVRPS, protection anti-cycles, profondeur max 8). Vérifié sur de vrais fichiers `.usdc` générés par Blender 5.2.2 LTS (`pxr.Usd.Stage`).
- `crates/aether_io/src/fbx_import.rs` : parsing de `PreRotation`, `PostRotation`, `RotationPivot`, `ScalingPivot`, `RotationOrder` ; chaîne locale exacte `fbx_bone_local_matrix` ; solveur de contraintes `evaluate_fbx_constraints` (`Position`/`Point`, `Rotation`, `Parent`, `Aim`, `Scale` pondérées `weight/100`).
- `crates/aether_io/src/exr_deep.rs` : lecteur `import_exr_deep_multipart` (`0x1000` multipart, `deepscanline` / `deeptile`, compression `NONE` / `RLE` / `ZIPS`, canaux `UINT` / `HALF` / `FLOAT`, rejet strict des sous-échantillonnages deep interdits par OpenEXR) et lecteur `import_exr_subsampled_scanline` (ex. `4:2:0`).
- `crates/aether_io/src/blosc.rs` : ajout du codec Blosc1 `BLOSC_ZLIB` (`0x40`) réutilisant `crate::zlib_decompress`.
- `crates/aether_io/examples/wave132_io.rs` et `tests/differential/verify_wave132.py` : contrôles différentiels et rejets d'entrées corrompues sur tous les parseurs binaires.
