# Opérateurs natifs : mutations et audit
Référence : Blender 5.2.2 LTS, build d13f752e3b9c. Ce dossier n'affirme pas la parité des 2 499 opérateurs. L'index RNA factory-startup a été relu sur le binaire Blender installé.

## Résultats mesurés R1 (lots disjoints, avant correction du refus brush.asset_revert)
- Rust intégré : **10 passés, 0 échoué, 0 ignoré**. Le contrôle par stdin/stdout a ensuite obtenu une erreur pour gain="invalid" et relu huit poids de 0,25 inchangés (6 messages, non ajouté au total Blender).
- **42/42 EXACT_MATCH** sur neuf IDs, dont trois refus et cinq fixtures à graine fixe. Aucun écart structurel ; erreurs absolue et relative maximales sur les états finaux : **0** ; état initial également identique. Ce résultat porte uniquement sur les fixtures représentées, sans revendication de parité complète des neuf opérateurs.
- Noyaux antérieurs, sur le même jeu : **4/42** reproduisaient le résultat et le statut, contre **42/42** par le nouveau dispatch. Douze cas historiques avaient une divergence de structure ; écart numérique maximal historique de 1. Les 42 appels historiques ne sont pas 42 tests supplémentaires.
- Sur ce passage, temps médian de l'opération : Blender 0,207 ms ; Rust/MCP 0,066 ms. La construction des fixtures et le démarrage des processus sont exclus ; ces micro-fixtures ne constituent pas une estimation de débit.
- Catalogue : ensembles RNA et registre AETHER identiques, **2 499**. operator.describe annonce **2 201 IMPLEMENTED**, **238 UNSUPPORTED**, **60 DISCOVERED**. Ainsi 2 439 ont un routage (dont 238 refus) ; **2 201 n'est pas un nombre d'opérateurs prouvés en parité**. Pour ce lot : 9 avec preuve différentielle partielle, 1 faux succès observé (brush.asset_revert), 1 approximation géométrique identifiée (text.to_3d_object), 2 190 autres déclarés implémentés mais non vérifiés indépendamment ici. Le classement historique de ces 2 201 inclut 25 entrées de scripts/console sous sandbox.
- Les commandes de test Rust, de comparaison Blender/Rust et d'audit complet se sont terminées avec code **0**. Preuve détaillée : mapping/codex_operators_parity_report.json et mapping/codex_operator_audit.json. L'audit ne lance aucune commande découverte arbitrairement.

## Contrat et contexte supporté

Neuf opérateurs existants sont corrigés avant le dispatch des vagues historiques. Ils travaillent en Rust sur le maillage source de l'objet courant fourni par son nom. Aucune commande externe, aucun fichier, aucun droit MCP ni nouveau backend Python n'est accessible via ces routes.

| Opérateurs | Comportement couvert | Contexte ou limite |
|---|---|---|
| mesh.uvs_rotate / mesh.uvs_reverse | Permutation des **coins UV** par face sélectionnée sur le calque actif. La rotation par défaut est à droite ; use_ccw inverse le sens. Pas de création de calque, de mutation des autres calques ni de révision factice. | faces ou sélection d'édition enregistrée ; uv_layer obligatoire s'il y a plusieurs calques. Un maillage par appel ; pas de multi-object edit. |
| object.vertex_group_levels | Clamp de (poids + offset) × gain, avec offset=0, gain=1 ; affectations existantes seulement. | active_group ou groupe courant AETHER connu, ALL possible. |
| object.vertex_group_quantize | floor(poids × steps + 0.5) / steps, steps entier 1..1000, défaut 4. | ACTIVE ou ALL, sommets optionnels. |
| object.vertex_group_invert | auto_assign et auto_remove valent true par défaut ; absence de poids et valeur zéro sont **distinctes**. | ACTIVE/ALL, masque explicite de sommets ou objet entier. |
| object.vertex_group_clean | limit par défaut 0, comparaison inclusive et keep_single. | Si un nettoyage ALL doit conserver le dernier parmi plusieurs membres à égalité, l'ordre historique d'affectation par sommet n'est pas conservé par l'IR : refus plutôt qu'un choix arbitraire. |
| object.vertex_group_normalize | Maximum sur les sommets concernés du groupe actif seulement ; autres groupes inchangés. | Mode Object ou masque edit fourni ; poids nuls inchangés. |
| object.vertex_group_normalize_all | Sommes **par sommet** et non maxima par groupe. Préserve les groupes verrouillés du moteur et lock_active (true par défaut) ; le singleton déverrouillé passe à 1 même avec un poids initial nul. | ALL ; pas de filtre dépendant des os/rig. Pas d'ajout de membres absents. |
| object.shape_key_clear | Conserve blocs, noms, géométrie et offsets ; remet les poids à 0 ou au point le plus proche des limites. L'ancienne vague supprimait tous les blocs. | Les bornes de curseur importées ne sont pas stockées dans ShapeKey : fournir slider_bounds pour les bornes personnalisées. |

Le contexte vertices désigne un ensemble explicite, pas la réinterprétation d'un rayon, d'une position de souris ou d'un mode d'édition implicite. Ne pas passer de paramètres inconnus : ils sont refusés. Les sous-ensembles issus d'une armature, la symétrie en Weight Paint et la synchronisation multi-objet restent hors contrat.

## Répéter depuis la racine AETHER (après bootstrap PowerShell)
~~~powershell
cargo test -p aether_mcp --test codex_operators --target-dir target/codex_operators
python tests/differential/verify_codex_operators.py
python tools/codex_operator_audit.py
~~~
L'audit complet exige le même exécutable SHA-256 et les mêmes sources de dispatch que le rapport différentiel. Les modes facultatifs --reference-checkpoint et --source-only créent une preuve partielle marquée NOT_TESTED/NOT_PROBED si le build n'a pas encore eu lieu ; ils n'écrasent pas une validation complète.

Les deux scripts créent chacun un répertoire temporaire privé sous tests. La sonde Blender impose version et hash et ne lit/charge aucun projet utilisateur. L'option --reference-only du différentiel exécute seulement Blender ; --inventory-only de l'audit n'interroge que le registre RNA de Blender.

Pour les mesures différentielles, le même maillage complet, les deux calques UV, les mêmes groupes creux et sélections sont fournis aux deux moteurs. Blender applique bpy.ops en mode réellement adapté (Object ou Edit). Rust passe par MCP JSON-RPC tools/call → operator.execute, puis on lit les valeurs du **maillage muté**, et non un indicateur dans la réponse. Les états initiaux sont aussi comparés, y compris les curseurs personnalisés des shape keys, afin qu'une fausse égalité finale ne vienne pas d'entrées différentes. Le test de transport séparé envoie six messages sur stdin à la même fonction serve_stdio que la CLI, relit la scène après une mutation de poids et un appel invalide et ne compte pas comme un cas Blender. Le contrôle complémentaire « historical_kernel » appelle explicitement le noyau précédent, en donnant priorité à Wave142 pour levels. Il n'est pas un test supplémentaire. Les comparaisons portent sur la topologie ordonnée, les coordonnées, tous les calques/coins, les membres manquants de chaque groupe et les poids/offsets de shape keys. La tolérance de 1e-6 ne s'applique qu'aux valeurs numériques ; divergences de structure, absence de membre ou statut d'erreur échouent sans tolérance.

## Sources et limites de l'audit
- UV : upstream/blender/source/blender/editors/mesh/editmesh_tools.cc (EDBM), bmesh/operators/bmo_utils.cc (cycle/reverse), blenkernel/intern/customdata.cc (couche active).
- Poids : editors/object/object_vgroup.cc (défauts RNA, sous-ensembles et mutations), blenkernel/intern/deform.cc (BKE_defvert_normalize_ex).
- Shape keys : editors/object/object_shapekey.cc (shape_key_clear_exec).
- Le JSON d'audit contient une ligne par ID de l'union entre bpy.ops et mapping/operators.json, la réponse réelle de operator.describe, les littéraux dans les sources, tests et anciens rapports et les cas vérifiés ici. La présence d'un littéral, d'un pseudo-backend rust_native ou d'un historique IMPLEMENTED_AND_TESTED n'est jamais comptée comme preuve différentielle. Les appels dynamiques peuvent n'avoir aucun littéral. Les contrôles explicites de refus ne sont pas des implémentations géométriques.

Les faux positifs matériels trouvés comprennent notamment l'ancienne suppression des clés au lieu de leurs poids, l'ancien mauvais axe de normalisation et brush.asset_revert qui affirme reverted=true sans modifier de brosse. Le faux succès est reproduit dans l'audit R1 ; sa correction ciblée est décrite ci-dessous (validation R2 distincte). Le texte en prismes du convertisseur text.to_3d_object reste une approximation, pas de la typographie Blender. Ne pas confondre les neuf routes corrigées, les cas différentiels et le nombre d'opérateurs inventoriés.

## Points de reprise précis
1. Éviter la perte de données sur object.shape_key_remove (ancienne branche : dernier bloc supprimé indépendamment du contexte). Avant de la remplacer, fixer un oracle avec bases relatives non triviales, verrouillage des clés, sélection multiple et all/apply_mix ; comparer coordonnées finales, relations de clés et index actif, pas seulement leur nombre.
2. brush.asset_revert : la correction ciblée remplace le faux succès par un refus explicite (voir R2). Une future réimplémentation de restauration exige une provenance de la brosse et une sauvegarde réellement restaurable ; aucun chemin libre vers les fichiers d'assets.
3. object.shape_key_mirror requiert une correspondance géométrique/topologique des sommets et la clé active. Une simple négation de X dans les offsets n'est pas cette correspondance.
4. Si l'IR acquiert l'ordre des appartenances par sommet, vérifier clean(ALL, keep_single=true) avec insertion volontairement désordonnée sur plusieurs groupes tous sous la limite. Sans cet ordre, le refus protège l'information.
5. Les durées enregistrées concernent uniquement ces fixtures (jusqu'à 24 sommets), pas un benchmark de grille millionnaire. Avant toute promesse de débit, chronométrer de grands groupes épars en distinguant le coût du masque de sélection et les nouvelles affectations demandées par auto_assign.




## R2 - Correction du faux succès brush.asset_revert
L'ancien code Wave139 retournait toujours "reverted:true", y compris quand aucune brosse active n'existait. Blender 5.2.2 brush_asset_revert_poll exige un Paint actif, une brosse et un asset éditable provenant d'une bibliothèque non locale ; l'opération réelle restaure un ID de cette bibliothèque. AETHER ne modélise pas cette provenance ni la sauvegarde restaurable. La seule correction honnête est donc de **refuser**, même si une brosse volatile a été nommée dans le moteur. Aucun accès aux assets, fichiers ou scripts n'est ajouté.

Diff contrôlé hors compilation :
- tools/audit_operators.py : ajout d'une classification explicite après le calcul des exclusions historiques.
- crates/aether_mcp/src/route_index.rs : insertion triée d'une entrée UNSUPPORTED, sans autre modification du catalogue ; la garde existante de lib.rs refuse avant Wave139.
- crates/aether_mcp/src/ops_wave139.rs : le dispatcher historique direct refuse aussi, sans fausse mutation.
- mapping/wave84_operator_audit.json : seule la classification brush.asset_revert et ses trois compteurs sont changés. Résultat statique attendu : 2 200 IMPLEMENTED, 239 UNSUPPORTED, 60 DISCOVERED ; 2 439 routes incluant les refus.
- Nouveau test Rust : cas moteur sans brosse et cas brosse volatile active, describe, vraie enveloppe tools/call, ancien dispatcher direct, état de brosse et de scène inchangé.

Les deux rapports R1 sont archivés byte-for-byte, hors glob de rapports agrégés, sous mapping/codex_operator_r1_evidence/ :
- codex_operator_audit.json SHA-256 5e7e44e6741d7fbc76b08f5d709dc1192eeb366ec82af76ff4157079df43dc7b.
- codex_operators_parity_report.json SHA-256 71c7648726d3362ccc42d6ef67f4df2d695f42b1172af272ca1cfd26b43b9cf8.

**État R2 au moment de ce correctif : NOT_TESTED** (sources et classement statique seulement, aucun lien lancé). Le test négatif sera validé au prochain build autorisé. Le nouvel audit doit vérifier conjointement poll Blender = false, erreur MCP, absence de réponse structurée de succès, état inchangé, classification UNSUPPORTED et rust_native_available=false ; cette preuve de refus n'est pas une nouvelle parité algorithmique ni un 43e cas différentiel. Le script différentiel maintient les mêmes 42 expériences et ajoute le SHA de Wave139 à son verrou de provenance.

## R2 — résultat de la revalidation intégrée

Les onze tests Rust du lot figurent dans les 181 tests intégrés réussis. Rejeu du banc : 42/42 EXACT_MATCH, RC0 ; audit runtime RC0, inventaires 2499/2499, 2200 déclarés IMPLEMENTED, 239 UNSUPPORTED et 60 DISCOVERED. Le refus `brush.asset_revert` est `REFUSAL_NEGATIVE_VERIFIED`, état inchangé, Blender poll false. Les autres 2190 déclarations IMPLEMENTED ne sont pas prouvées indépendamment par ce lot. SHA rapport `572be53773b254afc43073857193354b2e5ea57f0be81df9f65d64f1e7d66fb8`, SHA audit `d3b0d9ac61359c92913bf0083158959681a5646c2c5061cff697e71441eae9d4`.
