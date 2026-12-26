# Validation Vague 257 — `ShaderNodeObjectInfo`, `VectorDisplacement` & `Displacement` vectoriel

- **Référence Blender** : `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Backend** : `wgpu 24.0.5` Vulkan (AMD Radeon RX 6600)
- **Rapport JSON** : `mapping/wave257_parity_report.json` (`9/9 PASS`, `0` échec)
- **Exemple / Test** : `crates/aether_render/examples/wave257_objinfo_vdisp.rs`, `tests/differential/verify_wave257.py`

## Modifications

1. **`crates/aether_materials/src/shader_graph.rs`** : variante additive non cassante `ShaderNodeKind::ObjectInfo` (`svm/geometry.h:89-125`, `aether_materials --lib` `4/4 PASS`).
2. **`crates/aether_render/src/gpu/pathtrace/tree.rs` & `pathtrace.rs`** :
   - `GpuObjectInfo` + `render_gpu_shader_trees_hdr_object_info` emballant `10` floats (`location.xyz`, `color.rgba`, `object_index`, `material_index`, `random`) à la fin de `tex_rgba` (zéro binding supplémentaire, zéro changement cassant), lus par `OBJECT_INFO_WGSL` à la demande.
   - `VECTOR_DISPLACE_WGSL` (`svm/displace.h:148-195`) pour `K::VectorDisplacement` (`TANGENT` / `OBJECT` / `WORLD`) avec **signe de bitangente Cycles vérifié** (`tangent * dp.x + normal * dp.y - bitangent * dp.z`, confirmé sur UV normal, `flip_u` et `flip_v` dans Blender 5.2.2 LTS ; `NormalMap` `W240` intact `13/13 PASS`).
   - `K::Displacement` vectoriel quand `Midlevel`, `Normal` ou `Scale` est câblé (`normal * (height - midlevel) * scale`).
   - **`105/105`** variantes `ShaderNodeKind` compilées WGSL dans `all_shader_node_variants_compile_wgsl`.

## Résultats différentiels (`9/9 PASS`, `tol = 1e-4`)

| Cas | Aether | Blender 5.2.2 LTS | Erreur max abs |
| --- | --- | --- | --- |
| `oi_location` | `[0.575, 0.4, 0.7]` | `[0.575, 0.4, 0.7]` | `1.19e-8` |
| `oi_color` | `[0.25, 0.6, 0.9]` | `[0.25, 0.6, 0.9]` | `2.38e-8` |
| `oi_alpha` | `0.7` | `0.7` | `1.19e-8` |
| `oi_obj_idx` | `3.0` | `3.0` | **`0.0`** |
| `oi_mat_idx` | `2.0` | `2.0` | **`0.0`** |
| `vdisp_tangent` | `[0.5375, 0.35, 0.65]` | `[0.5375, 0.35, 0.65]` | `2.38e-8` |
| `vdisp_world` | `[0.5375, 0.65, 0.35]` | `[0.5375, 0.65, 0.35]` | `2.38e-8` |
| `disp_vec` | `[0.5, 0.3, 0.5]` | `[0.5, 0.3, 0.5]` | `1.19e-8` |
| `oi_random_passthrough` | `0.42` | `0.42` (entrée explicite `GpuObjectInfo`) | **`0.0`** |

## Régressions

- `verify_wave240.py` (`NormalMap` + `RadialTiling` + `AO`) : **`13/13 PASS`**.
- `aether_render --all-features --lib` : **`36/36 PASS`** (`11,07 s`, `0` avertissement).
