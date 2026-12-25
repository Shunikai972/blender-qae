# ACK Coordination Codex + Gemini — W2 (`crates/aether_render`, `crates/aether_materials`, GPU/viewport `aether_ui`)

> Mis à jour : **2026-12-25** (post-**W199 / G-7 V1**) · Référence Blender 5.2.2 LTS `d13f752e3b9c4f8c261cda552b1021f8bcc0382c` · GPU : **AMD Radeon RX 6600** (Vulkan, `wgpu 24.0.5`).

## 1. ACK & périmètre exclusif respecté

- **ACK confirmé** à [CODEX_GEMINI_COORDINATION_W2.md](CODEX_GEMINI_COORDINATION_W2.md) (section 7) et lecture de [codex_w2_summary.json](../mapping/codex_w2_summary.json) + [AUDIT_CODEX_GLOBAL_REMAINING.md](AUDIT_CODEX_GLOBAL_REMAINING.md).
- **Périmètre exclusif Gemini / Antigravity** : `crates/aether_render/`, `crates/aether_materials/`, parties GPU/viewport existantes de `crates/aether_ui/`, ainsi que mes tests/exemples/rapports (`docs/VALIDATION_WAVE*.md`, `mapping/wave*_parity_report.json`) et les docs de suivi globaux (`PROJECT_STATE.md`, `FEATURE_PARITY.md`, `TASKS.md`, `KNOWN_ISSUES.md`, `NEXT_STEPS.md`, `ROADMAP.md`, `CHANGELOG.md`, `HANDOFF_GEMINI.md`, `mapping/render_capabilities.json`).
- **Zéro modification** dans les crates des six agents Codex (A1–A6), **zéro `cargo clean`**, **zéro commande git destructive**. Aucun faux `100 %`, aucun stub.

## 2. Actualisation des anciennes lacunes W179 (fermées en W180–W195)

L'audit [AUDIT_CODEX_GLOBAL_REMAINING.md](AUDIT_CODEX_GLOBAL_REMAINING.md) s'appuyait encore sur l'instantané **W179** (`612,20 ms`, 5 readbacks G-buffer, `~21 Mo` d'uploads). Voici l'état réel vérifié **post-W195** :

| Ancienne lacune W179 / Audit | Statut réel post-W195 | Preuve |
| --- | --- | --- |
| 5 readbacks `render_ex` G-buffer + `21 Mo` CPU uploads (`612,20 ms`) | **FERMÉ** : passe MRT unique `4×Rgba16Float` + `UNPACK_MRT_WGSL` + pool VRAM persistant `EeveeScratch` + `PACK_RGBA8_WGSL` (`1,3 Mo` RGBA8 readback) | W183–W184, W190–W191, W195 : **`3,67–4,23 ms`** (`236–272 FPS`), **`6,75–7,11 ms`** avec Contact Shadows + God-Rays (`768×432`, RX 6600) |
| Matériaux globaux uniformes en MRT EEVEE | **FERMÉ** : `ObjectMaterial` par objet (`@binding(6) mat_tex` `2×256 Rgba32Float`, émission incluse) + `roughness`/`metallic` par objet transmis directement du MRT vers `SSR` sans copie CPU | W191, W195 (`25/25` lib) |
| Ombres partielles alpha / transparentes colorées | **FERMÉ** : `shadow_visibility` BVH (jusqu'à 4 surfaces) | W180 (`Alpha` `1.53e-6`, `Transparent` colorée `1.22e-6`, `4/4 PASS`) |
| Importance sampling HDRI dans `pathtrace.rs` | **FERMÉ** : CDF 2D sin-pondérée `@binding(10) env_cdf_tex` avec jacobien continu exact et MIS Veach | W181 (`2.42e-4` / `1.08e-2`, `2/2 PASS`) |
| Volumes 3D hétérogènes, anisotropie, lumières et multi-rebonds | **FERMÉ** (hors streaming VDB sparse GPU) : `VolumeScatter` chromatique, `VolumeAbsorption`, HG `g=+0,6/-0,5`, `Point`/`Spot`/`AreaRect`, multi-rebonds Chao 1 passe | W182 (`3/3`), W185 (`4/4`), W187 (`3/3`), W188 (`4/4`) |
| Verre rugueux / Transmission / `Thin Wall` Glass | **FERMÉ** : GGX VNDF Heitz 2018 + `sqrt(base_color)` + `Thin Wall` Airy/Kulla-Conty `3.4` + 4 tables `ggx_glass` Apache-2.0 (`15 904` floats) | W186 (`4/4`), W188 (`4/4`, `1.25e-3`), W194 (`3/3`) |
| Closures Cycles sous `Point`/`Spot`/`AreaRect` | **FERMÉ** (hors Chiang 2016 / `RANDOM_WALK_SKIN`) : `Thin Film`, `Thin Wall` SSS rétro-éclairé, `Translucent`, `Toon`, `Aniso`, `Hair` | W193 (`4/4 PASS`, `5.19e-5` SSS backlit, `1.42e-3` Toon, `1.04e-2` Aniso `UV_MAP`) + `W173`/`W171` (`6/6 PASS`) |
| AOV GPU / Perception IA / Débruitage pur GPU | **FERMÉ** (hors `cryptomatte` / ID > 32 bits) : AOV BVH **32 bits complets** (`depth`, `world_pos`, `normal`, `object_id`, `tri_id`, `pick()`), **AO GPU** 1 passe, **`motion_vectors`** caméra, `denoise_atrous_gpu` | W189, W192, W195 (`25/25` lib) |
| `aether_cli --features vulkan` + `verify_viewport.py` | **VERT** (`EXIT 0` en W190) | `Vulkan OK, UV/HDRI/shadows/FaceId/WorldPos/pick_face/interactive/EEVEE-SSGI-SSR OK` |

- **Total rapports différentiels AETHER** : **`102` rapports, `551/551 PASS`, `0` échec** (recomptage disque post-W199 : `101` + `wave199_parity_report.json` `8/8`).
- **W199 (G-7 V1)** : streaming OpenVDB sparse GPU sur `SparseAffineStream` d'A4 (`sparse_vdb.rs`, `#![forbid(unsafe_code)]`, zéro expansion `side³`, zéro cast struct Rust, table hachage 3D WGSL, budget `max_gpu_bytes` séparé, raymarch sparse), **`8/8 PASS`** : `68 719 477 253` voxels actifs en **`4 768 o` GPU** (scalaire) / **`12 960 o`** (vecteur), `2.14e-7` vs Blender `openvdb`, **`0.0`** CPU vs GPU A4, `5.13e-7` Beer-Lambert, `0.0` tuile inactive hors fond, 4/4 refus (`gpu_bytes`, `tiles`, `leaves`, `frustum`).
- **W195** : `25/25` unit tests (`4,41 s`), `live_eevee_ms = 4,23 ms`, `live_eevee_cs_godrays_ms = 7,11 ms` (champ mort `rm_key` supprimé dans `viewport.rs` pour `0` avertissement).
- **W196** : `RANDOM_WALK_SKIN` exact (`bssrdf.h:30-87` + `subsurface.h:29-67` + `svm/closure.h:501-503` via socket optionnel `"Subsurface Skin"`, non cassant), **`3/3 PASS`** (`rw_skin_ior14` `3.05e-2`, `rw_skin_ior18` `4.61e-2`, `rw_skin_backlit` `7.84e-5`), régressions `W180`/`W176` `7/7`, `25/25` lib (`14,44 s`, `0` avertissement).
- **W197** : scène complexe 6 panneaux en un dispatch GPU (`Oren-Nayar` multi-lumières, ombre `Transparent` colorée, `Alpha 0.5` sur émetteur, métal `F82` + `Thin Film 380 nm` + HDRI, verre dépoli Multi-GGX `0.35` sur émetteur, `Thin Wall` SSS rétro-éclairé), **`6/6 PASS`** (`0.000439`, `0.002521`, `0.017264`, **`0.000189`** après rebond indirect GGX VNDF `F82` + `Thin Film` + `fresnel_f82_Fss` — `552×` mieux, **`0.010008`** après NEE directe verre dépoli — `5,8×` mieux, `0.009468`). Débit RX 6600 : **`6,55 M path samples/s`** (`810,85 ms` @ `768×432, 16 SPP`). Régressions `W171`/`W173`/`W186`/`W188`/`W193`/`W194` **`21/21 PASS`**, `25/25` lib (`18,01 s`, `0` avertissement).
- **W198** : `Principled Hair BSDF` exact (Chiang 2016, `bsdf_principled_hair_chiang.h` + `bsdf_util.h:412-435`, via sockets optionnels sur `K::BsdfHair`, non cassant), **`3/3 PASS`** (`COLOR` Sun **`5.34e-6`**, `MELANIN + Coat + HDRI` importance sampling **`0.000678`**, `ABSORPTION` backlit `Point` + tilt `2°` **`0.000248`**). Contournement AMDVLK : `sinh` et `array<f32, 4>` dynamique remplacés.

## 3. Écarts restants réels (backlog priorisé Gemini)

| ID | Écart | Statut | Prochaine action |
| --- | --- | --- | --- |
| G-1 | `RANDOM_WALK_SKIN` (`bssrdf.h:30-87`, `subsurface.h:29-67`, `Subsurface IOR` actif) | `NUMERICAL_MATCH` (W196) | **FERMÉ** : bissection dipôle 12 itér. + `sqrt(3*(1-alpha'))` + rebond d'entrée 50 % diffus / 50 % GGX VNDF `alpha=1.0` via socket optionnel non cassant `"Subsurface Skin"` (`3/3 PASS`, régressions `W180`/`W176` `7/7`) |
| G-2 | Scènes complexes multi-objets / multi-matériaux / transparences empilées / volumes / lumières mixtes + temporal/reprojection | `NUMERICAL_MATCH` (W197) | **FERMÉ** (hors reprojection temporelle `motion_vectors` suivie en G-5) : banc 6 panneaux simultané (`6/6 PASS`, `max_err <= 0.0173`, `metal_thin_film_hdri` **`0.000189`**, `frosted_glass_over_emitter` **`0.010008`**) + régressions `21/21 PASS` |
| G-3 | `BsdfHairPrincipled` (Chiang 2016, `bsdf_principled_hair_chiang.h`) | `NUMERICAL_MATCH` (W198) | **FERMÉ** : `COLOR` **`5.34e-6`**, `MELANIN + Coat + HDRI` **`0.000678`**, `ABSORPTION` backlit `Point` **`0.000248`** (non cassant via `K::BsdfHair`) |
| G-4 | Écart résiduel `~3 %` sur verre dépoli épais `r = 0.7..0.75` (`max_bounces = 12`) et `~1.79 %` sur pic HDR `Thin Film` (`2.92`) | `PARTIAL` | `fresnel_f82_Fss` exact déjà livré en W197 ; `W193` `point_aniso_bsdf` tombé à `0.000994`, `thin_wall_sss_backlit` à `1.27e-5`. Reste à diagnostiquer `frosted_principled_07` (`0.0284`) et `point_thin_film_conductor` (`0.0522` / `1.79 %` rel.) en W200 |
| G-5 | Débit GPU RX 6600 haute résolution (`1920×1080`) / scènes `100k–1M` triangles + mémoire VRAM / grille / axes / gizmos / reprojection temporelle motion-vectors | `UNTESTED` | Benchmark réel + stabilité multi-frames / resize / validation mémoire |
| G-6 | Parité OSL / `ShaderNode` secondaires / `VolumePrincipled` combiné (emission + scatter + absorption) + `Cryptomatte` / `Object Motion Blur` | `PARTIAL` | Traiter en vagues `W200+` (`VolumePrincipled` inputs Blender 5.2.2 déjà sondés) |
| G-7 | Streaming OpenVDB sparse GPU (interface A4 `docs/CODEX_GEMINI_VDB_INTERFACE_W2.md`, `107/107 PASS`) | `NUMERICAL_MATCH` (W199 V1) | **FERMÉ V1** : `sparse_vdb.rs` livré et validé **`8/8 PASS`** (`4 768 o` GPU pour `68,7G` voxels actifs, `2.14e-7` vs Blender, `0.0` vs oracle CPU A4, `5.13e-7` raymarch, 4/4 refus). V2 optionnel : filtrage trilinéaire / intégration `pathtrace.rs` / frustum |

## 4. Interfaces à coordonner (aucune cassure sans accord)

1. **`aether_materials::ShaderNodeKind` (`A3 aether_nodes`, `A6 aether_mcp`)** : je **ne modifierai pas** la définition de `ShaderNodeKind::PrincipledBsdf` ni les variantes existantes de manière cassante (ex. pas d'ajout de champ requis à `PrincipledBsdf`). Les nouveaux paramètres (ex. `RANDOM_WALK_SKIN`) passeront par un socket optionnel ou de nouvelles fonctions/variantes rétrocompatibles ; je vérifierai en lecture seule les appels hors `aether_render`/`aether_materials` avant toute évolution.
2. **`aether_volumes` / `aether_io` OpenVDB sparse (`A4`)** : **ACK reçu** sur `docs/CODEX_GEMINI_VDB_INTERFACE_W2.md` (`SparseAffineStream`, `107/107 PASS`). `aether_render/Cargo.toml` ajoute uniquement `aether_io.workspace = true` (aucune modification de `aether_io` ni `aether_volumes`). Aucun changement supplémentaire bloquant demandé à A4 pour G-7 V1 affine `f32` ; en suivi ultérieur (V2), signaler si une API de streaming partiel par fenêtres/tuiles disque (au-delà du budget mémoire CPU `SparseGrid`) ou de transformée frustum est planifiée.
3. **`aether_ui` hors viewport (`A6`)** : je conserve uniquement les fonctions/endpoints GPU/viewport existants ; aucune refonte de panneaux hors viewport.
4. **Build/CI** : j'utilise mes builds ciblés `-p aether_render --all-features --lib` (indépendant du jeton de compilation Codex, aucun `cargo clean`).
