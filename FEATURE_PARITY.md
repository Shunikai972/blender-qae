# Parité fonctionnelle — AETHER

> 26/12/2026 — La mission actuelle utilise Blender officiel et une couche de perception AETHER hybride. Les chiffres ci-dessous décrivent exclusivement le port natif historique. La validation de la couche hybride ne fait pas passer les fonctionnalités natives restantes en PARITY_VERIFIED. Voir [détails](docs/AETHER_HYBRID_PERCEPTION.md).


> **Consolidation `W290` + Codex `A–D` (2026-12-26)** · **27/27 crates verts** (`599/599` défaut, `629/629` `--all-features`, `aether_nodes --lib` `18/18`, `aether_dna --lib` `11/11`, `demo` `RC=0`, Vulkan viewport `RC=0`) · **`199` rapports non-Codex : `2 124/2 124 PASS, 0 FAIL`** (`158` `wave*` = `1 028/1 028` + `41` `w27*`–`w29*` = `1 096/1 096`) · `mapping/progress.json` : **`160 PARITY_VERIFIED / 40 TESTED`** (sur `200` fonctionnalités globales suivies) · Opérateurs (`wave84_operator_audit.json`) : **`2 499` runtime, `2 439` routés (`65/77` modules), `2 225` natifs décrits, `214` refusés, `60` manquants GUI/OS/réseau/extensions, `0` non vérifiés**.

- **Cycles & EEVEE GPU Vulkan (`aether_render` + `aether_materials`)** : `Principled BSDF` 32/32 sockets, `W275` (`13/13`), `W281` (`16/16`), **`W286` (`38/38`, `max_err = 9.748e-5`)**. Seul `ShaderNodeScript` (OSL) est `BLOCKED`. Viewport Vulkan + garde CSRF (`tests/verify_viewport.py` **`RC=0`**).
- **Nœuds procéduraux (`aether_nodes`)** : `564/564` dispatchés ; `FunctionNode*` (`55/55`) & `TextureNode*` (`36/36`) vérifiés (`W272`/`W278`) ; `W284` (`82/82 PASS`, `48 PARITY_VERIFIED`, `2 TESTED`, `3 PARTIAL`, `1 CONTEXT_REQUIRED`, `1 BLOCKED` inexistant) ; `W285`+`W290` (**`51/51 PASS, 0 FAIL`**, `32/34 PARITY_VERIFIED` à `3.532e-7`, `2 TESTED`, **`0 PARTIAL`**).
- **Compositeur (`aether_compositor`)** : `W271` (`96/96`, `62/87` standalone) + Codex C (`92` nouveaux cas + `18` régressions).
- **BMesh / Sculpt / Physique / Volumes** : `W276` (`28/28`), `W279` (`45/45`), `W280` (`13/13`) + Codex B (`57` cas diff : `Surface Nets 3/3`, tissu CG `+3 Pa : 1.70e-6 m³` / `-3 Pa : 4.08e-7 m³`, Bevel `48/48` `1.487e-7 m`).
- **DNA / `.blend` / I/O** : `W273` (`122/122`), `W280` (`37/37` + `17/17`), Codex A (`94` tests Rust, `44` assertions), **`W289` (`scene110` corrigé : `6/6` phases Blender exit `0`, `0` warning, `44/44` exact)**.
- **Animation / VSE / Audio / Rigging** : `W282` (`76/76`), `W283` (`12/12`), **`W287` (`235/235`)**.
- **MCP & autonomie** : **`W288`** (`21/21` ops ledger PASS, `79/79` tests Rust, headless sans Blender validé, sécurité `8/8` stdio + `18/18` Rust).
- **Parité intégrale Blender 5.2.2 LTS NON revendiquée** : voir la liste honnête des écarts restants et blocages environnementaux dans [PROJECT_STATE.md](PROJECT_STATE.md).
