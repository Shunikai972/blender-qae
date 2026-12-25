# Problèmes connus et périmètre restant — AETHER

> Vague 166 · **`0`** échec Cargo (`193/193` défaut, `208/208` `--all-features` propre `target/clean_verify`, `0` avertissement) · **`0`** échec différentiel (`471/471` sur `80` rapports) · **`0`** blocage environnemental.

1. **`238` opérateurs encore refusés (`UNSUPPORTED`)** : actions interactives/modales dépendant d'une souris/UI/viewport/drag/lasso/XR/menus/décodeurs vidéo/éditeur externe (`wave83_routes` **`2/2 PASS`** vérifie que chacun refuse proprement sans muter la scène).
2. **`60` opérateurs non routés (`INVENTORIED_UNROUTED`)** : téléchargements réseau/marketplace (`asset.*_download`, `extensions.package_install/repo_sync*`), installeurs/associations OS, captures d'écran OS, eyedroppers, glisser-déposer et barres de défilement.
3. **Rendu avancé** : `Sheen`/`Toon`/`Anisotropic`/`Hair`/`Burley SSS` sont alignés sur Cycles (`W161` `6/6`) ; restent le transport Fresnel interne du `RANDOM_WALK` SSS par défaut, le MIS multi-rebonds / tous les sous-lobes Principled BSDF, ainsi que la volumétrie multi-passes et le débruitage temporel EEVEE Next dans l'UI live.
4. **Formats I/O** : `ref_smoke_522.vdb` (`Tree_float_5_4_3_HalfFloat` Blosc1 `density` + `velocity`) et le décodage `.knots` synthétique Alembic sont validés (`W162`) ; restent Blosc2 / OpenVDB v3 (Blender 5.2.2 LTS utilise Blosc1) et l'absence de `.knots` non vides dans les exports `.abc` de Blender 5.2.2 LTS.
5. **Remesh** : `object.quadriflow_remesh` utilise honnêtement `apply_remesh_voxel` (`method: "voxel_remesh_fallback"`).
6. **Bridge opt-in** : `blender_adapter/aether_bridge.py` conservé uniquement pour comparaison explicite (`blender.compare_cube_bevel` / `use_blender_bridge=true`).
