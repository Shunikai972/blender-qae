# Validation Vague 258 — Fermeture des items `UNTESTED` `A2` (`assets.catalog_reload_overlays`, `rna.pointer_collections_enum_flags`)

- **Référence Blender** : `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Crates** : `crates/aether_scene/`, `crates/aether_rna/` (compatibilité `aether_mcp` vérifiée)

## Modifications

1. **`crates/aether_scene/src/asset_catalog.rs`** (`source/blender/asset_system/tests/asset_catalog_test.cc:820-882`) :
   - Ajout de `CatalogReloadReport` + suivi `unsaved` et `deleted` (`#[serde(default, skip_serializing_if = "is_empty")]`) sur `AssetCatalogService`.
   - Ajout de `has_unsaved_changes`, `deleted_catalog_ids`, `tag_has_unsaved_changes`, `update_catalog_path`, `delete_catalog_by_id_soft`, `reload_from_text`, et `mark_saved`.
   - Contrat Blender préservé : les tombstones supprimés restent supprimés après reload, les éditions en mémoire non sauvegardées gagnent avec diagnostic explicite dans `conflicts`, les entrées propres suivent le disque, et la priorité `first_loaded` est préservée.
2. **`crates/aether_rna/src/runtime.rs`** :
   - Ajout non cassant de `RnaPointer`, `RnaValue::{Null, Pointer, EnumFlags, Collection}`, `CollectionBinding<T>`, `register_collection`, `collection_items`, `collection_add`, `collection_remove`, et `read_pointer`.
   - Validation atomique des `POINTER` (`get_struct`), des `ENUM` drapeaux (`enum_items`), et des callbacks de collection avec `catch_unwind` + rollback complet en cas de panique.

## Résultats

- `cargo test -p aether_scene --lib --quiet` : **`4/4 PASS`** (`0.06 s`, `0` avertissement).
- `cargo test -p aether_rna --lib --quiet` : **`6/6 PASS`** (`0.21 s`, `0` avertissement).
- `cargo check -p aether_mcp --quiet` : **`EXIT 0`**.
