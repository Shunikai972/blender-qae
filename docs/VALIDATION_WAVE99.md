# VALIDATION_WAVE99 — `.blend` autonome sans gabarit : `bArmature`, `bAction` en couches/slots 5.2.2 et `Key` (ShapeKeys)

- **Blender de référence** : `5.2.2 LTS`, commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`
- **Date** : 2026-12-24
- **Implémentation Rust (`#![forbid(unsafe_code)]`)** :
  - `crates/aether_dna/src/writer/scene_rig_anim.rs` : génération pure Rust à partir du schéma SDNA embarqué (`blender522.sdna`), zéro fichier `.blend` gabarit :
    - `bArmature` (`OB_ARMATURE = 25`) + liste doublement chaînée hiérarchique `Bone` (`bonebase`, `childbase`, `parent`, `head`/`tail`/`arm_head`/`arm_tail`, `length`, `bone_mat`, `arm_mat`).
    - `bAction` en couches/slots Blender 5.2.2 (`ActionSlot.name`, `ActionLayer`, `ActionStrip`, `ActionStripKeyframeData`, `ActionChannelBag`, `FCurve`, `BezTriple`, `AnimData.slot_name`, `ID_OB = 0x424F`).
    - `Key` / `KeyBlock` ShapeKeys (`KEY_RELATIVE = 1`, `elemstr = [3, 4, 0]`, `elemsize = 12`, `Basis` + formes relatives liées via `Mesh.key`).
  - `crates/aether_dna/src/writer/scene_full.rs` : ajout de `armatures` et `actions` à `BlendFullScene`.
  - `crates/aether_dna/examples/scene99.rs` : générateur et relecteur round-trip.

## Round-trip Blender 5.2.2 LTS (`mapping/wave99_parity_report.json`)

- `tests/differential/verify_wave99.py` : **`2 / 2 PASS — 0 FAIL`** (`rig_anim_raw.blend` et `rig_anim_zstd.blend`).
- Pour chaque variante :
  - `rig`: 3 os (`Pelvis -> Spine -> Head`, `Head.tail.z = 2.9`) vérifiés dans Blender 5.2.2 LTS.
  - `shape_keys`: `Basis` + `Spike` (`value = 0.5`, `max_z = 2.5`).
  - `anim`: `HeroMove` évalué en direct aux images `1` (`[0,0,1]`), `6` (`[5,0,3]`), `11` (`[10,0,5]`), `16` (`x=6`), `21` (`x=2`).
  - `rust_reread`: fichier re-sauvegardé par Blender 5.2.2 LTS relu avec succès par `BlendFile::open`.
- Non-régression : `verify_wave87.py` **`2 / 2 PASS`**.
