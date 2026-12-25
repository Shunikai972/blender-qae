# Prochaines étapes — AETHER

> Vague 166 terminée (`193/193` défaut, `208/208` `--all-features` propre, `80` rapports `471/471 PASS`, `routed = 2 439/2 499`, `described_native = 2 201/2 499`).

1. **Rendu Cycles / EEVEE** : MIS multi-rebonds, `Sheen Tint` sur `PrincipledBsdf`, volumétrie multi-passes et débruitage temporel EEVEE Next dans l'UI live.
2. **Remesh natif quad** : remplacer le repli `apply_remesh_voxel` de `object.quadriflow_remesh` par un solveur de remaillage quad dédié si requis.
3. **Formats I/O** : codecs Blosc2 / OpenVDB v3 lorsque des vecteurs de référence seront disponibles, cas Alembic `.abc` multi-UV et `FBX`/`USD` avancés.
4. **Honnêteté de mesure** : ne jamais implémenter de faux stubs ni déclarer à 100 % absolu les `238` opérateurs modaux/GUI/XR/vidéo refusés et les `60` identifiants OS/réseau/marketplace non routés.
