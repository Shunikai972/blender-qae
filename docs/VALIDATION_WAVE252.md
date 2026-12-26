# Validation Vague 252 — `Wireframe` `use_pixel_size` & `MathClamp` (`MINMAX`/`RANGE`)

- **Référence Blender** : `5.2.2 LTS` (commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, `use_adaptive_sampling = False`, EXR `OPEN_EXR` 32 bits `Raw`, filtre `BOX 1.0`).
- **Crate** : `aether_render` (`#![forbid(unsafe_code)]`, Vulkan / `wgpu 24.0.5`, AMD Radeon RX 6600).
- **Rapport JSON** : [wave252_parity_report.json](../mapping/wave252_parity_report.json)
- **Harness** : [wave252_wireframe_px_clamp.rs](../crates/aether_render/examples/wave252_wireframe_px_clamp.rs), [verify_wave252.py](../tests/differential/verify_wave252.py)

## Implémentations (`pathtrace.rs`, `tree.rs`)

1. **`Wireframe` `use_pixel_size = true` (`upstream/blender/intern/cycles/kernel/svm/wireframe.h:54-78`)** :
   - Ajout du paramètre `px_w: f32` à `shade(...)` calculé par intersection exacte des différentielles de rayons caméra `(jx + 2/w, jy)` et `(jx, jy - 2/h)` avec le plan `(pos, n)` projetées orthogonalement à `wi = -rd`, puis moyennées.
   - Sockets optionnels `"Size"` et `"Use Pixel Size"` sur `K::Wireframe`.
2. **`MathClamp` modes `MINMAX` / `RANGE` (`upstream/blender/intern/cycles/kernel/svm/clamp.h:14-27`)** :
   - Suppression de la restriction `if min <= max`, sockets optionnels `"Min"`, `"Max"`, `"Mode"` (`0.0 = MINMAX`, `1.0 = RANGE`).
   - `MINMAX` préserve `min(max(val, min), max)` (retourne `max` si `min > max`), `RANGE` échange les bornes si `min > max`.

## Résultats (`8/8 PASS`)

| Cas | Aether | Blender 5.2.2 LTS | `max_abs` | Tol. | Statut |
|---|---:|---:|---:|---:|---|
| `wire_px_near` | `0.084366` | `0.081421` | `0.002945` | `0.02` | PASS |
| `wire_px_far` | `0.102295` | `0.100815` | `0.001480` | `0.02` | PASS |
| `wire_px_tilted` | `0.049438` | `0.042404` | `0.007034` | `0.02` | PASS |
| `clamp_minmax_ok` | `0.700000` | `0.700000` | **`0.000000`** | `1e-4` | PASS |
| `clamp_minmax_inv` | `0.300000` | `0.300000` | **`0.000000`** | `1e-4` | PASS |
| `clamp_range_inv_mid` | `0.500000` | `0.500000` | **`0.000000`** | `1e-4` | PASS |
| `clamp_range_inv_lo` | `0.300000` | `0.300000` | **`0.000000`** | `1e-4` | PASS |
| `clamp_range_inv_hi` | `0.800000` | `0.800000` | **`0.000000`** | `1e-4` | PASS |
