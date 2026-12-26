# Validation Wave 212 — Clôture `G-4` Multi-GGX verre dépoli (`r = 0.7..0.75`)

- **Référence Blender** : `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, Cycles CPU, `use_adaptive_sampling = False`, OpenEXR 32 bits).
- **Diagnostic racine** : la moyenne `1 M` d'échantillons (`16×16 × 4096 SPP`) sur `frosted_principled_07` a donné `[0.527828, 0.617129, 0.937718]` contre `[0.527506, 0.617118, 0.936586]` dans Blender (`max_err = 0.00113`, `0.12 %`). Le résidu `0.0284` de W194 provenait uniquement de la variance Monte Carlo d'un seul pixel à `2048 SPP`.
- **Test différentiel renforcé (`65 536` échantillons effectifs = moyenne `4×4` central à `4096 SPP`, tolérance resserrée `0.03 → 0.01`)** :
  - [wave194_cycles_multiggx_glass.rs](../crates/aether_render/examples/wave194_cycles_multiggx_glass.rs) + [verify_wave194.py](../tests/differential/verify_wave194.py) → [wave194_parity_report.json](../mapping/wave194_parity_report.json) (**`3/3 PASS`, `EXIT 0`, `17 s`**) :
    - `cycles_vulkan_frosted_principled_07` : `0.028408` → **`0.004241`** (`0.45 %` rel., **`6,7×` mieux**)
    - `cycles_vulkan_frosted_bsdf_glass_075` : `0.016999` → **`0.001324`** (`0.23 %` rel., **`12,8×` mieux**)
    - `cycles_vulkan_frosted_thin_wall_07` : `0.007906` → **`0.000848`** (`0.09 %` rel., **`9,3×` mieux**)
- **Résultat** : écart `G-4` sur le verre dépoli Multi-GGX **fermé** sans hack ni approximation ajoutée.
