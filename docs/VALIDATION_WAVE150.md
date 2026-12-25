# Validation Wave 150 — SSGI Vulkan, décodage `VtDictionary` USDC & `58` opérateurs viewport/layout

- **Référence Blender** : `Blender 5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Date** : 2026-12-24
- **Composants livrés (pur Rust, `#![forbid(unsafe_code)]`)** :
  1. **SSGI diffuse + cache de sondes irradiance L1 SH sur Vulkan GPU** ([ssgi.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu/ssgi.rs), [gpu.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu.rs)) :
     - Shader compute WGSL ray-marché en espace écran combiné à une sonde sphérique harmonique L1 (`ShIrradianceProbe::bake_from_samples`).
     - Testé en direct sur **AMD Radeon RX 6600 Vulkan** (`gpu_ssgi_red_bleed_and_sh_probe_on_vulkan`) : fuite rouge indirecte mesurée sur le sol proche par rapport au sol lointain (`> +0.1`), `aether_render --all-features` **`16/16 PASS`**.
  2. **Décodage récursif pur Rust des `VtDictionary` USDC (`tid=31`, `customData` & `references`)** ([usdc_composition.rs](file:///<AETHER_ROOT>/crates/aether_io/src/usdc_composition.rs), [wave150_usdc_dict.rs](file:///<AETHER_ROOT>/crates/aether_io/examples/wave150_usdc_dict.rs)) :
     - Supporte le véritable format `Sdf_CrateFile` (`u32 key_idx` + `i64 rel_off` vers le `ValueRep` final, avancement exact du curseur après les charges utiles hors-ligne, `tid=10` `String`, `tid=11` `Token`, `tid=31` `Dictionary` imbriqué).
     - Test différentiel [verify_wave150.py](file:///<AETHER_ROOT>/tests/differential/verify_wave150.py) ([wave150_parity_report.json](file:///<AETHER_ROOT>/mapping/wave150_parity_report.json)) : **`1/1 PASS`** contre un vrai fichier `.usdc` écrit par `pxr.Usd` dans Blender 5.2.2 LTS (`{"/World:customData": {"author": String("AETHER"), "nested": Dict({"flag": Bool(true)}), "version": Int(5), "weight": Double(0.75)}}`).
  3. **`58` opérateurs viewport/layout réellement stateful** ([ops_wave150.rs](file:///<AETHER_ROOT>/crates/aether_mcp/src/ops_wave150.rs)) :
     - `11 view2d.*`, `28 view3d.*`, `17 screen.*`, `1 text_editor.*`, `1 paintcurve.*`.
     - Durcissement effectué : `view3d.camera_to_view` met réellement à jour `location`/`rotation_euler` de la caméra active (ou renvoie `NotFound`), `view3d.camera_to_view_selected` recadre sur la boîte englobante monde évaluée, `screen.spacedata_cleanup` déduplique les espaces vides/doublons, `screen.redo_last` refuse l'absence d'opérateur précédent.
- **Audit opérateurs (`tools/audit_operators.py`)** : `routed = 2 329 / 2 499` (`93,2 %`), `described_native = 1 849` (`1 824` `IMPLEMENTED_AND_TESTED` + `25` `IMPLEMENTED_SANDBOXED_BPY`), `fully_routed_modules = 65 / 77`, `missing = 170`, `refused = 480`, `unverified = 0`.
