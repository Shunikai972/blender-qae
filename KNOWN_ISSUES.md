# Problèmes connus et périmètre restant — AETHER

## Limites de la couche hybride actuelle

Le port Rust historique n’est pas 100 % équivalent à Blender. Les 36 requêtes de perception sont bornées et ne couvrent pas universellement tous les shaders/semantiques/liaisons. Une association par proximité n’est ni un ID rendu de face/brin, ni une source garantie. AOV = valeur de graphe échantillonnée, pas preuve de contribution à la BSDF finale. Export copie n’embarque pas implicitement les dépendances externes ; les images sales doivent être empaquetées explicitement. Les opérations live sont en lecture seule par défaut ; activation GUI et test d’un actif de production sont encore à vérifier. Aucune sauvegarde de source automatique.


> Vague 254 (`crates/aether_render/` + `crates/aether_materials/`) · **`0`** échec `aether_render --all-features --lib` (`36/36 PASS`, `0` avertissement) · **`0`** échec `aether_materials --lib` (`4/4 PASS`) · **`0`** échec différentiel AETHER (`953/953` sur `148` rapports) · **`1`** blocage environnemental rendu (`OSL` : `oslc` / `liboslexec.dll` absents).

1. **Audit workspace `cargo test --workspace --offline` (`W260`)** : **26/27 crates verts** (`0` avertissement après ajout des `58` gardes `required-features = ["vulkan"]` + `aether_io` optionnel dans `crates/aether_render/Cargo.toml`). **`3` tests d'intégration `aether_mcp` obsolètes** face aux contrats stricts Codex A6 (à mettre à jour sans affaiblir les gardes) : `wave83_routes.rs:28` (`image.open_images` implémenté mais encore `UNSUPPORTED` dans `wave84_operator_audit.json`), `wave96_operator_verify.rs:18` (`EDIT` mode requis pour `mesh.bisect`/`loopcut_slide`), `wave98_all_families.rs:20` (`SCULPT` mode requis pour `sculpt.dynamic_topology_toggle`). `codex_w2_operators` passe **`27/27`**.
2. **Stabilité AMDVLK / WGSL (W210–W238)** : verrou `vulkan_submit_lock()` ; helpers procéduraux à la demande hors `procedural.wgsl` et découpés par dimension (`12`/`3`/`4`) avec boucles `loop` uniques 3 canaux (évite l'OOM AMDVLK `create_compute_pipeline`, W236) ; pas de récursion WGSL (`voronoi_2d_mode`, W224) ; pas de builtin `sinh()` (`MATH_VECTOR_EXTRA_WGSL`, W231) ; éviter le mot réservé `meta` (`sparse_points.rs`, W220) ; grands cercles et quads `OVERLAY_WGSL` analytiques déroulés.
3. **Notes Cycles exactes (W216–W237)** : `svm/sky.h:59` ne normalise pas `dir` ; `svm/voronoi.h:989` divise `Position` par `params.scale` ; `colorband.cc:475-547` évalue `ColorBand` et `colorband_hue_interp` de droite à gauche ; `svm/image.h:33-35` applique `sRGB -> Linear` **après** filtrage (`W230` `0.0`) ; `EnvironmentTextureNode` force `EXTENSION_REPEAT` (`shader_nodes.cpp:592`, W236) ; `node_shader_tex_sky.cc:327` désactive `Vector` quand `sun_disc=True` (W235) ; `svm_math_gamma_color` retourne `1.0` pour `gamma=0` et préserve les canaux négatifs (W237).
4. **Note `OSL` (`BLOCKED` environnement)** : `oslc` et `D:\msys64\ucrt64\bin\liboslexec.dll` absents sur Windows GNU.
5. **Note Blender 5.2.2 LTS (W208)** : toujours émettre les 4 canaux `Vector.X/Y/Z/W` dans les EXR MultiLayer.
6. **Opérateurs (`W166`)** : `238` opérateurs modaux/GUI/XR/vidéo refusés + `60` OS/réseau/marketplace non routés.
7. **Bridge opt-in** : `blender_adapter/aether_bridge.py` conservé uniquement pour comparaison explicite (`use_blender_bridge=true`).

> Mise à jour du 26/12 : extension 1.0.8 installée et pont GUI lecture seule réel testé sur un cube dans le profil habituel. Test sur actif de production toujours à faire.
