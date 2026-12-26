# AETHER – Mistral Nano / supervision Astra, lot modal BMesh R1

Référence : Blender 5.2.2 LTS, d13f752e3b9c. Nano a proposé les patches Rust et les tests, Astra a contrôlé les différences et exécuté les validations indépendantes. Pas de nouvelle dépendance.

- Avant : 6/9 tests modal, trois régressions reproduites (index invalide, cache de normales absent, dépassement flottant).
- Après : 11/11 unitaires BMesh + 9/9 intégrations modal, code retour 0, aucun avertissement Rust dans le journal.
- 12/12 comparaisons face à Blender natif : 4 scènes géométriques distinctes, 3 variantes du cache Rust chacune. Le cache Blender est toujours valide. Topologie et cycles de faces exacts, 12 sommets, 3 faces, Euler 1. Erreur maximale de position 1.5078914922217507e-7 m (seuil 1e-6), aire 1.1920928955078125e-7 m² (seuil 1e-5).
- `modal_w2.rs` : validation des arêtes avant accès, rejet des sorties non finies, normale de face calculée localement par Newell (ne dépend plus du cache).
- `tools/mistral_worker.py` : worker local sur tunnel SSH, staging uniquement, scope explicite, diff, SHA, sauvegarde et refus des bases modifiées. Test réel 11/11 gardes, modification CRLF conservée. Aucun accès automatique au shell. Ne pas appliquer en concurrence sur les mêmes fichiers.

Reproduction : `cargo test --locked --offline -j1 --target-dir target/mistral_supervisor/build -p aether_bmesh --lib --test codex_w2_modal`; `python tests/differential/verify_mistral_modal_knife.py`.

Cette preuve est bornée à ces opérations, pas à tout BMesh ni à la parité globale Blender.

## Empreintes
- `6951269f433d2c3ebdd1ac09d3a6bfa943f07f0268b3800c43834343014f0b10` `crates/aether_bmesh/src/modal_w2.rs`
- `fd98681205a3aa6155c828e4aaac7961810248d6478e1763db394a7554a8566f` `crates/aether_bmesh/tests/codex_w2_modal.rs`
- `eaa99c129477d4e0653def6d2d70bdc6b08d16f04edb40eda57e9291043eb77d` `crates/aether_bmesh/examples/mistral_modal_knife.rs`
- `9a346b5cfb3e50ce8b738538df6552a4b1dd4c1e86cf96a8c122087b1b31356c` `tests/differential/verify_mistral_modal_knife.py`
- `46f33d08fd337f77a6b4cca4b13c6f25f251874f5930f8deea14daa778f4e592` `mapping/mistral_modal_knife_parity_report.json`
- `080495933ccf8ce5f10a0e9aabb2d3fa4a6288e2c8be5d50e4359aad7bd98d25` `target/mistral_supervisor/modal_baseline.log`
- `b039a16ff668f19d1002c9216eb71334a4723f57c2e75252c345b308e2414157` `target/mistral_supervisor/modal_after.log`
- `0a41258ea36fceded219b4f772ba1ecc31cbf4a9b7984ad36ef00e2fe7794612` `target/mistral_supervisor/knife_differential.log`
- `eb1efbca50c74ab9db1a463154a14248a17362c1afe83875688fbd3d508ad4e8` `target/mistral_supervisor/jobs/probe_20261226/probe_report.json`
