# Validation Wave 231 — `svm_vector_math` & `svm_math` étendus (25 opérations Cycles)

> Date : **2026-12-25** · Référence : **Blender 5.2.2 LTS** (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`) · GPU : **AMD Radeon RX 6600** (Vulkan, `wgpu 24.0.5`).
> Code source de référence : `upstream/blender/intern/cycles/kernel/svm/math_util.h:15-209`, `util/math_base.h:449-616` et `util/math_float3.h:496-564`.

## 1. Implémentation

- [crates/aether_render/src/gpu/pathtrace/tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs) :
  - `MATH_VECTOR_EXTRA_WGSL` (`vec_math_eval`, `math_op_eval`, `safe_pow_c`, `safe_fmod_c`, `safe_flmod_c`, `wrap_c`, `smoothmin_c`, `compat_sign_c`, `safe_norm_c`) : 20 ops `ShaderNodeVectorMath` et 19 ops `ShaderNodeMath` (sans builtin `sinh()`, compatible AMDVLK).
  - Câblé à la demande via les sockets optionnels `"Op"` sur `K::VectorMathDot` et `K::MathAdd` (100 % rétrocompatible).
- [crates/aether_render/src/gpu/pathtrace.rs](../crates/aether_render/src/gpu/pathtrace.rs) : injection conditionnelle `extra_mv`.
- Exemple & banc différentiel : [crates/aether_render/examples/wave231_math_vector_math.rs](../crates/aether_render/examples/wave231_math_vector_math.rs) et [tests/differential/verify_wave231.py](../tests/differential/verify_wave231.py) (décalage **`+10.0`** sans écrêtage via `MixColor ADD` + **25 graphes en 1 seul dispatch Vulkan** sur quads contigus `[2i-1, 2i+1]` lus au centre `i*8+4`, exécution totale **`16 s`** vs `7m28s`).
- Rapport JSON : [mapping/wave231_parity_report.json](../mapping/wave231_parity_report.json).

## 2. Résultats différentiels vs Blender 5.2.2 LTS (OpenEXR 32 bits, `tol = 5e-4`)

| Catégorie | Cas vérifiés | Erreur max | Statut |
| --- | --- | --- | --- |
| `ShaderNodeVectorMath` (11) | `vm_project`, `vm_reflect`, `vm_refract`, `vm_faceforward`, `vm_mul_add`, `vm_distance`, `vm_snap`, `vm_modulo`, `vm_wrap`, `vm_sign`, `vm_power` (`(-2)^3+10 = 2.0`) | **`0.0`** (tous `11/11`) | PASS |
| `ShaderNodeMath` (14) | `m_sinh`, `m_cosh`, `m_tanh`, `m_arcsin`, `m_arccos`, `m_arctan`, `m_inv_sqrt`, `m_trunc`, `m_floored_mod`, `m_wrap`, `m_compare`, `m_smooth_min`, `m_smooth_max`, `m_log_base` | **`0.0`** (tous `14/14`) | PASS |

**Total W231 : `25/25 PASS` (25/25 à `0.0`!), `0` échec** (`EXIT 0`). Cumul des nœuds/modes Cycles (`W206–W231`) : **`174/174 PASS`**.
