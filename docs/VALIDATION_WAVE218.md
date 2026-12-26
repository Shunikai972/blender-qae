# Validation Wave 218 — `TexNoise` RGB Color, `TexVoronoi` F1 RGB Color & `TexBrick` complet

- **Référence Blender** : `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, Cycles CPU, OpenEXR 32 bits, `BOX`, `use_adaptive_sampling = False`).
- **Implémentation** : helpers WGSL à la demande hors `procedural.wgsl` (`BRICK_EXTRA_WGSL`, `NOISE_COLOR_WGSL`, `VORONOI_COLOR_WGSL`) dans [tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs) et [pathtrace.rs](../crates/aether_render/src/gpu/pathtrace.rs) — préservation du cache AMDVLK et des signatures existantes (socket optionnel `"Output Mode"` pour RGB sur `TexNoise`/`TexVoronoi`, 8 sockets optionnels sur `TexBrick`).
- **Vérification différentielle** : [wave218_color_outputs.rs](../crates/aether_render/examples/wave218_color_outputs.rs) + [verify_wave218.py](../tests/differential/verify_wave218.py) → [wave218_parity_report.json](../mapping/wave218_parity_report.json) (**`4/4 PASS`, `tol = 5e-4`, `EXIT 0`**) :
  - `noise_color_rgb` : **`1.8e-5`** (`[0.498564, 0.513382, 0.560431]` vs `[0.498561, 0.513378, 0.560413]`).
  - `voronoi_color_rgb` : **`0.0`** bit-exact (`[0.828219, 0.736301, 0.688925]`).
  - `brick_custom_body` (mortier) : **`0.0`** bit-exact (`[0.9, 0.88, 0.8]`).
  - `brick_custom_interior` (corps de brique, `Mortar Smooth=0.25`, `Bias=0.2`, `Brick Width=0.4`, `Row Height=0.2`, `Offset=0.35/Freq=2`, `Squash=1.3/Freq=3`) : **`0.0`** bit-exact (`[0.548887, 0.34265, 0.42795]`).
- **Cumul nœuds/modes procéduraux Cycles (`W206 + W207 + W210 + W215 + W216 + W218`)** : **`43/43 PASS`**.
- **Régressions de jalon W218** :
  - `verify_wave197.py` : **`6/6 PASS`** (`EXIT 0`).
  - `verify_wave200.py` : **`4/4 PASS`** (`EXIT 0`, RX 6600 : `eevee_768x432_10f_avg_ms = 3,56 ms` / **`281,1 FPS`**, `aov_1080p_100k_ms = 1 201,98 ms`, `mv_1080p_100k_ms = 1 253,33 ms`).
  - `verify_wave208.py` : **`6/6 PASS`** (`EXIT 0`, OpenEXR MultiLayer + `CryptomatteV2`).
  - `cargo build --quiet -p aether_cli --features vulkan --bin aether` + `python tests/verify_viewport.py` : **`EXIT 0`**.
  - `cargo test -p aether_render --all-features --lib --quiet` : **`32/32 PASS` (`7,97 s`, `0` avertissement)**.
- **Recomptage disque exact post-W218** : **`115` rapports non-Codex, `629/629 PASS`, `0` échec**.
