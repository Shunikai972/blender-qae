# Validation Wave 198 — `Principled Hair BSDF` exact Cycles (Chiang 2016)

> Date : **2026-12-25** · Référence : Blender 5.2.2 LTS (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, Cycles CPU non adaptatif `BOX 1.0`, `Raw`, `2048 SPP`) · GPU : **AMD Radeon RX 6600** (Vulkan, `wgpu 24.0.5`).

## 1. Implémentation (`surface.kind == 16u`, interface `aether_materials` non cassante)

- Port fidèle de `upstream/blender/intern/cycles/kernel/closure/bsdf_principled_hair_chiang.h` + `bsdf_util.h:412-435` + `svm/closure.h:911-1003` dans [pathtrace.rs](../crates/aether_render/src/gpu/pathtrace.rs) et [tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs) :
  - Paramétrisations `COLOR` (`0`), `MELANIN` (`1`, avec `Melanin Redness` et `Tint`), `ABSORPTION` (`2`).
  - Lobes `R`, `TT`, `TRT` et résiduel `TRRT+` avec `Roughness`, `Radial Roughness`, `Coat` (`m0_roughness`), `IOR`, `Offset` (tilt cuticule) et `Hair H` (auto-dérivé de `cross(Ng, X) · Z` si non fourni).
  - Évaluation analytique/Soleil (`allows_back` étendu à `kind == 16u` pour `TT` rétro-éclairé) et échantillonnage par importance complet (`chiang_sample_trimmed_logistic` + poids `Ap_energy`).
  - **Zéro changement** de `aether_materials::ShaderNodeKind` (aucun risque de conflit avec Codex A1–A6) : déclenché via les sockets optionnels sur `K::BsdfHair`.
- **Contournements AMDVLK** : remplacement de `sinh(u)` par `(exp(u) - 1/exp(u))` et remplacement de `array<f32, 4>` indexé dynamiquement par `if / else if / else` (élimine le crash `0xC0000005` du compilateur SPIR-V RX 6600).
- **Constat source Blender 5.2.2 LTS (`bsdf.h:120-126`)** : sur un triangle (`!(sd->type & PRIMITIVE_CURVE)`), `bump_shadowing_term` rejette `dot(sd->N, wo) * dot(sd->N, sc->N) * dot(sc->N, wo) < 0` alors que `bsdf_hair_chiang_setup` pose `sc->N = Y = cross(X, wi)`. La fixture `c2` utilise donc un triangle unique aligné (`dPdu = p1 - p0 = +X`, cf. `geom/triangle.h:258`) avec la lampe `Point` rétro-éclairée à `(0.3, 2.0, 0.0)`, qui teste en plus l'asymétrie du tilt cuticule `2°`.

## 2. Résultats différentiels (`mapping/wave198_parity_report.json` — `3/3 PASS`)

| Test | Blender 5.2.2 LTS | AETHER Vulkan RX 6600 | Err. max | Tolérance | Statut |
| --- | --- | --- | ---: | ---: | --- |
| `cycles_vulkan_chiang_color_sun` | `[0.579033, 0.559083, 0.517159]` | `[0.579036, 0.559086, 0.517165]` | **`5.34e-6`** | `0.04` | PASS |
| `cycles_vulkan_chiang_melanin_hdri_coat` | `[0.172511, 0.097797, 0.028443]` | `[0.171834, 0.097449, 0.028063]` | **`0.000678`** | `0.04` | PASS |
| `cycles_vulkan_chiang_absorption_backlit_point` | `[2.831105, 1.144864, 0.227068]` | `[2.830858, 1.144764, 0.227049]` | **`0.000248`** | `0.04` | PASS |

## 3. Artefacts

- [wave198_cycles_chiang_hair.rs](../crates/aether_render/examples/wave198_cycles_chiang_hair.rs)
- [verify_wave198.py](../tests/differential/verify_wave198.py)
- [wave198_parity_report.json](../mapping/wave198_parity_report.json)
