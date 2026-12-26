# AETHER : BMesh, continuité des données du bevel (R2)

Référence réelle : Blender 5.2.2 LTS, d13f752e3b9c. Cas différentiels produits par l'exécutable Windows de Blender avec `bmesh.ops.bevel` et par le noyau Rust, sans entrée Blender simulée, sans appel Python dans le noyau. Aucune dépendance ajoutée.

## API et corrections

- `crates/aether_bmesh/src/bevel.rs` garde la signature `bevel_mesh`. La nouvelle entrée `bevel_mesh_with_edge_data` accepte `BevelEdgeDataOptions { mark_seam, mark_sharp }`.
- `codex_bevel_flags.rs` préserve les couches booléennes `uv_seam` et `sharp_edge` alignées avec les indices réels d'arêtes. Leur provenance géométrique est conservée sur les arêtes d'origine reconstruites et les deux bords des bandes de bevel. Une couche absente reste absente; longueur ou type invalide donne une erreur. Les deux options prolongent indépendamment les marques au long des profils entre deux arêtes originellement marquées, pour les fans fermés.
- R1 signale un défaut historique du bevel de boucle : les sommets de ses profils se superposaient et les faces de bande s'effondraient. Le raisonnement des jonctions supposait à tort que les arêtes successives sélectionnées partageaient toutes un même plan. R2 porte le glissement sur la seule arête intermédiaire admissible, selon `good_offset_on_edge_between` et `offset_on_edge_between` de `bmesh_bevel.cc`; les deux profils d'une soudure à deux arêtes reçoivent le plan de projection commun de `move_weld_profile_planes`. Pour le cube de test, la base à z=-1 retrouve les deux rangées distinctes à (±0.8, ±0.8, -1) et (±1, ±1, -0.8), ainsi que les vrais profils arrondis intermédiaires.
- R1 manque aussi la continuité d'un contour sharp à l'extrémité d'une bande. R2 transpose la règle du rebuild BMesh : les segments créés entre deux anciennes arêtes de contour ne reçoivent cette marque que si les deux anciennes arêtes la portaient.

## Méthode de validation

Quatre sélections d'arêtes d'un cube (toutes, une terminale, trois au même coin, boucle de la base), trois nombres de segments (1, 2, 3), quatre couples d'activation (false/false, true/false, false/true, true/true), total : 48 cas. Offset=0,2 m, profil=0,5, mode OFFSET, clamp overlap activé, faces lissées. Les marques seam et sharp ne concernent pas les mêmes arêtes. Les correspondances géométriques doivent être bijectives à 10⁻⁵ m en position, avec un maximum de distance symétrique sur les sommets. La topologie des faces sans ordre ni orientation et les ensembles d'arêtes marquées sont comparés exactement sur la bijection ainsi obtenue. Aucune tolérance augmentée pour R2. Les données R1 sont conservées.

Le rapport est volontairement borné à ces entrées : pas de parité générale pour toutes les géométries, les modes d'offset et profils personnalisés, les onglets ARC/PATCH, UV, normales de coins personnalisées/harden_normals, ni les fans ouverts/non-manifold. Aucun branchement dans l'éditeur de production ou Gemini n'est modifié. Le script ne prétend pas mesurer l'apparence du lissage des faces.

## Verdict mesuré

| Sélection | Configurations | Max. erreur sommet (m) | Résultats |
|---|---:|---:|---|
| all | 12 | 8.97107105e-08 | 12/12 |
| single | 12 | 1.2143403e-07 | 12/12 |
| corner | 12 | 1.2143403e-07 | 12/12 |
| loop | 12 | 1.48725705e-07 | 12/12 |

R1 : 24/48 ; R2 : **48/48**, aucun avertissement Cargo. Tests unitaires frais du crate : **11/11**.

Rapport R1 : mapping/codex_bevel_edge_data_R1_diagnostics.json. Rapport R2 : mapping/codex_bevel_edge_data_parity_report.json.

Reproduction sur la cible exclusive :

```powershell
python tests/differential/verify_codex_bevel_edge_data.py
cargo test --locked --offline -j1 --target-dir target/codex_geom_phys -p aether_bmesh --lib
```

