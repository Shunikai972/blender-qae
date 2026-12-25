# VALIDATION_WAVE124

## Objectif
Décomposer les **`33` sous-systèmes généraux encore `TESTED`** (`mapping/features.json`) en inventaire atomique mesurable (Sections 17 & 19), sans aucune promotion artificielle.

## Fichiers créés
- `tools/decompose_subsystems.py`
- `mapping/subsystem_decomposition.json`

## Résultats (`python tools/decompose_subsystems.py` — EXIT `0`)
- **`33 / 33`** sous-systèmes `TESTED` mappés vers leurs dossiers réels `upstream/blender/source/blender/<name>/` (nombre réel de fichiers mesuré sur disque), crates Rust vérifiées existantes, rapports différentiels liés (`22 / 33` liés à au moins un rapport différentiel Blender 5.2.2 LTS), capacités atomiques couvertes, écarts non couverts et prochaine action concrète.
- Le score historique de `mapping/features.json` reste inchangé et honnête (`156/200 PARITY_VERIFIED`, `42 TESTED`, `1 IMPLEMENTED`, `1 BLOCKED`).
