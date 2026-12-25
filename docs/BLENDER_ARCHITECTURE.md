# Architecture Blender de référence — AETHER

- **Dépôt officiel** : `https://projects.blender.org/blender/blender.git`
- **Version exécutable locale** : `5.2.2 LTS`
- **Tag / describe Git** : `v5.2.2`
- **Commit Git verrouillé** : `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`
- **Date du commit** : `2026-09-14 17:14:06 +0200`
- **Date d'analyse** : `2026-12-24T22:42:24.029895+00:00`

## Volumes mesurés sur le dépôt réel

- Fichiers analysés (sous-dossiers cibles) : **18,503**
- Fonctions extraites (`source/blender/` + `intern/`) : **64,099**
- Structures / classes / enums extraites : **12,310**
- Opérateurs (`bpy.ops`) : **2,499**
- Modificateurs (`Modifier.type`) : **83**
- Nœuds (`Node` subclasses) : **564**
- Structures RNA (`bpy.types`) : **4,012**
- File handlers I/O : **10**
- Fichiers de tests détectés sous `tests/` : **2,312**

## Système de coordonnées et valeurs par défaut (introspection réelle)

```json
{
  "handedness": "right_handed",
  "up_axis": "+Z",
  "forward_axis": "-Y",
  "unit_system": "METRIC",
  "scale_length": 1.0,
  "length_unit": "METERS"
}
```

```json
{
  "fps": 24,
  "frame_start": 1,
  "frame_end": 250,
  "render_engine": "BLENDER_EEVEE",
  "resolution_x": 1920,
  "resolution_y": 1080,
  "view_transform": "AgX"
}
```

## Principaux sous-systèmes (classés par lignes de code)

| Sous-système | Fichiers | Lignes | Crate Rust cible | Licence dominante |
| --- | ---: | ---: | --- | --- |
| `source/blender/editors` | 1198 | 810,723 | `aether_ui` | GPL-2.0-or-later |
| `source/blender/blenkernel` | 569 | 377,151 | `aether_scene` | GPL-2.0-or-later |
| `intern/cycles` | 936 | 234,297 | `aether_cycles` | Apache-2.0 |
| `source/blender/makesrna` | 132 | 199,771 | `aether_rna` | GPL-2.0-or-later |
| `source/blender/blenlib` | 502 | 195,459 | `aether_core` | GPL-2.0-or-later |
| `source/blender/nodes` | 698 | 158,804 | `aether_nodes` | GPL-2.0-or-later |
| `source/blender/draw` | 698 | 158,236 | `aether_eevee` | GPL-2.0-or-later |
| `source/blender/gpu` | 703 | 151,048 | `aether_render::gpu` | GPL-2.0-or-later |
| `extern/bullet2` | 439 | 140,400 | `aether_core` | UNKNOWN |
| `scripts/addons_core` | 317 | 132,769 | `aether_core` | GPL-2.0-or-later |
| `extern/quadriflow` | 237 | 118,511 | `aether_core` | UNKNOWN |
| `source/blender/python` | 207 | 91,881 | `aether_python` | GPL-2.0-or-later |
| `scripts/startup` | 128 | 87,144 | `aether_core` | GPL-2.0-or-later |
| `source/blender/freestyle` | 526 | 86,482 | `aether_render` | GPL-2.0-or-later |
| `source/blender/bmesh` | 146 | 83,201 | `aether_bmesh` | GPL-2.0-or-later |
| `extern/mantaflow` | 130 | 69,855 | `aether_physics` | UNKNOWN |
| `source/blender/windowmanager` | 80 | 62,337 | `aether_ui` | GPL-2.0-or-later |
| `tests/python` | 303 | 62,173 | `aether_python` | GPL-2.0-or-later |
| `source/blender/io` | 310 | 61,774 | `aether_io` | GPL-2.0-or-later |
| `source/blender/modifiers` | 109 | 59,481 | `aether_modifiers` | GPL-2.0-or-later |
| `intern/ghost` | 148 | 59,472 | `aether_gpu` | GPL-2.0-or-later |
| `source/blender/blenloader` | 40 | 56,388 | `aether_io` | GPL-2.0-or-later |
| `source/blender/makesdna` | 113 | 51,106 | `aether_dna` | GPL-2.0-or-later |
| `extern/audaspace` | 362 | 50,855 | `aether_audio` | UNKNOWN |
| `source/blender/geometry` | 117 | 44,037 | `aether_geometry` | GPL-2.0-or-later |
| `source/blender/imbuf` | 160 | 40,589 | `aether_textures` | GPL-2.0-or-later |
| `extern/ufbx` | 5 | 39,232 | `aether_core` | UNKNOWN |
| `scripts/modules` | 112 | 37,397 | `aether_core` | GPL-2.0-or-later |
| `source/blender/compositor` | 350 | 36,430 | `aether_compositor` | GPL-2.0-or-later |
| `intern/libmv` | 178 | 28,612 | `aether_core` | UNKNOWN |

## Limites documentées de l'extraction automatique

- Regex C/C++ structural scanner may miss templated return types, multi-line attribute-decorated signatures, and macro-expanded functions (e.g., BKE_*, RNA_def_*, BM_* macros).
- extern/ third-party libraries are inventoried at file/SPDX/module level; internal symbols inside extern/ are excluded from functions.json to keep the database focused on Blender application code.
- Dynamic Python/RNA registrations and compile-time #ifdef variants (WITH_CYCLES, WITH_OPENVDB, WITH_USD, WITH_AUDASPACE, etc.) cannot be resolved purely statically; runtime bpy introspection from Blender 5.2.2 LTS is merged to compensate.
- Per-file function extraction caps at 400 matches per file to prevent runaway regex matches on generated tables.
- Clang AST and tree-sitter passes remain separate from the MSVC compilation database. See mapping/blender_build.json.
