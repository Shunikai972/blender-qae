# W2 — Graphes, Geometry Nodes et compositor

Référence épinglée : Blender 5.2.2 LTS (d13f752e3b9c). Périmètre A3 : aether_nodes et aether_compositor, aucun changement de GPU/rendu/matériaux Gemini. La première vague avait obtenu 65/65 cas ciblés et 522 comparaisons champs/zones. Ce ne sont pas 587 classes complètes.

## Bancs

Depuis la racine AETHER, bootstrap habituel, deux jobs et cible isolée :

```powershell
cargo test --offline --jobs 2 --target-dir target/codex_w2_nodes -p aether_nodes -p aether_compositor --test codex_w2_nodes --test codex_w2_compositor
python tests/differential/verify_codex_w2_nodes.py
python tests/differential/verify_codex_w2_compositor.py
python tests/differential/verify_codex_w2_nodes.py --ledger-only
```

Le premier Python construit des graphes de modificateur Blender et soumet les mêmes données à l'entrée publique `eval_blender_node` et à l'API `catalog_graph::Graph` pour les groupes et zones. Le second rend des graphes de compositor Blender sur des images float 4×4 (HDR, alpha variable, RGB non nuls à alpha zéro, négatifs) en EXR 32 bits et compare les 64 composantes à un graphe CPU Rust.

`mapping/codex_w2_nodes_ledger.json` énumère 564 classes réelles du registre, dont 266 GEOMETRY. Il relie les rapports indépendants W1 (cas geometry et champs/zones et rapport initial) puis W2, sans assimiler le dispatch à une preuve. Les cas historiques W131 du compositing GPU sont séparés du chemin CPU W2. UNTESTED signifie sans observation trouvée dans les rapports explicitement indexés, pas absence de tout travail historique Gemini.

## Tranches

### 1 — Domaines des maillages

- Delete Geometry et Separate Geometry : champs de sélection POINT/EDGE/FACE, modes ALL, EDGE_FACE, ONLY_FACE, conservation des indices, des coins et des attributs de domaines, maillage avec arête et sommet libres.
- Store Named Attribute : vecteur/float/int/bool, quatre domaines, sélection bool constante ou champ, adaptation d'attribut, valeur entière au-delà de 2²⁴.
- Duplicate Elements : points/arêtes/faces, quantité et index, sortie vide. Le socket Domain explicite distingue la route historique (duplication de maillage entier) de la vraie sémantique du nœud.
- Split Edges : partition des coins en éventails via les arêtes non sélectionnées. Join Geometry : assemblage de quatre domaines, type commun, valeurs absentes, arêtes libres ; le DAG utilise le même noyau. Separate layers UV, shape keys, groupes, métadonnées et IDs spéciaux requièrent un traitement supplémentaire.
- Domain Size : résultats de chaque domaine.

### 2 — Graphes importés

`aether_nodes::catalog_graph::Graph::import` via un décodeur serde fourni explicitement par l'appelant, puis `evaluate`. L'interchange explicite comporte ports nommés typés, liens, littéraux, groupes et sorties multiples. Les zones Repeat et Foreach utilisent les mêmes corps Graph, budget partagé et profondeur bornée ; Foreach réel extrait l'élément du domaine choisi, passe son ID d'itération si déclaré et assemble la géométrie produite. Validation : liens invalides, cycles, schéma et types, erreurs propagées. Ce n'est pas encore un importateur .blend complet, un modèle exhaustif de tous les sockets dynamiques, ou une évaluation lazy des champs Blender. Foreach expose ici Main intact + géométrie générée ; les items scalaires main/génération complexes restent à étendre.

### 3 — Compositor logique CPU

Le nouveau `CompNodeKind::BlenderColor` possède des paramètres explicites selon Blender (et conserve les conventions historiques différentes) : Invert color/alpha, Bright/Contrast en pourcentages, Exposure, AlphaConvert, SetAlpha apply/replace, AlphaOver normal/disjoint/conjoint et alpha straight/premultiplied. Le DAG refuse ambiguïtés de liens et images invalides/oversized. Ces tests ne couvrent pas encore l'alignement automatique de domaines image, toutes les nodes, les effets Grease Pencil ou la parité temps réel.

## Résultats

W2 R2 : **49/49 Geometry Nodes**, 7 EXACT_MATCH et 42 NUMERICAL_MATCH (max 9,5368 × 10⁻⁸, tolérance 10⁻⁶). **13/13 compositor**, 13 NUMERICAL_MATCH (max 1,5268 × 10⁻⁷, tolérance 2 × 10⁻⁶). 6/6 tests Rust nodes et 3/3 tests Rust compositor réussis.

R1 GN comportait trois échecs Join : le socket multi-input Blender avait les deux entrées dans l'ordre inverse du contrat de l'API native. R2 connecte précisément les mêmes contenus dans le même ordre de socket ; une assertion sur les `multi_input_sort_id` Blender garantit cet ordre. Il ne s'agit pas de trier ou d'ignorer l'ordre des sorties, ni de modifier le seuil. Le binaire identique est réemployé. L'intégralité du rapport R1 est conservée dans `mapping/codex_w2_nodes_parity_report_R1.json` (SHA-256 `408fb3757dc21997f44200b74a9b6eed1a80929057505ee26a02f9ae78364fbd`).

Rapports R2 :
- `mapping/codex_w2_nodes_parity_report.json`, SHA-256 `aff1a2dacabf48a21b1a440c218e5cfebedbd4f02b601345136de470ee47e985`; SHA-256 exécutable `6caf050448dc84ee447ecb1ac97f253e7076e1c948e325d9b60a1b0ffeff57c4`.
- `mapping/codex_w2_compositor_parity_report.json`, SHA-256 `8679501c4915696b442bd241efe1d3dd8d115b646fe87ddb8aebe9c0f339bbd3`; SHA-256 exécutable `d4a25af33a86841a48882423ca98b8b0926f3b18f82fc930d3096fb02f11a5e9`.
- Ledger : `6873e62e28df82f7580b3e2048fee407cbefb3b06fae04a3b142b2197f7fb5aa` ; 38 GEOMETRY partiellement vérifiées, 218 GEOMETRY non observées dans les rapports indexés, 10 contextes requis ; 7 COMPOSITING partielles, 83 non testées ; 1 SHADER partielle (preuve GPU historique), 99 non observées. Les autres catégories n'ont pas encore été vérifiées par ce registre. Aucune revendication de maîtrise complète de classe.

## Restes ouverts

Triangulation n-gones, Dual/Extrude/Subsurf creases, merge, metadata layers complexes, types Blender absents du modèle partagé, attributs et instances hiérarchiques, sorties spécifiques de courbes/hair/volume, capture et ensembles de géométrie hétérogènes, cache Bake multi-session et invalidation, graphe import .blend et opcodes complets, composants non-maillage/GP, image-domain mapping et scheduler composite. Les prochains travaux devront progresser par expériences ciblées après cette tranche, sans changer l'acceptation des anciens cas.


## R3 — Courbes, n-gones et bake persistant

Le banc `python tests/differential/verify_codex_w2_nodes_r3.py` observe 30 configurations de champs sur deux splines (ouverte et cyclique, Poly et Catmull-Rom, résolutions distinctes), quatre triangulations de n-gones concaves et les cinq phases de bake. Les sorties de champs sont capturées sur le domaine Blender demandé ; les valeurs Catmull-Rom sont observées aux offsets des points de contrôle. Les requêtes Points of Curve distinguent un index relié explicitement de l'entrée implicite Index, qui place la sélection dans un autre contexte. Les offsets d'une spline ouverte peuvent sortir de la spline tout en retournant une position valide dans le composant ; le bit Is Valid Offset est alors faux.

La triangulation native projette le polygone selon l'axe dominant de sa normale de Newell, teste les intersections et les dégénérescences, applique le découpage en oreilles. Beauty privilégie la qualité des oreilles (approximation de la stratégie de Blender) ; le contrôle conserve la topologie de frontière, sens de chaque triangle, aire, nombre de triangles/arêtes, couverture projetée et attributs entiers/de coins. Il ne revendique pas l'identité des diagonales internes.

`catalog_graph::BakeStore` capture les sorties typées d'un graphe sous une identité graph/node/révision/frame, conserve la valeur malgré mutation des entrées jusqu'à delete, et importe/valide une archive serde via un codec du demandeur. Aucun accès arbitraire au système de fichiers dans le noyau. Le banc de référence utilise une véritable node Bake avec Geometry et Integer. Blender écrit .blob et .json, retourne FINISHED, enregistre puis rouvre son .blend. Le processus Rust sérialise un snapshot dans le répertoire temporaire, puis un second processus l'importe. La suppression Blender retourne FINISHED et le résultat redevient live (Count 37→99, géométrie déplacée de x=1→9). Pas de revendication d'instruction .blob Blender ni d'interpolation multi-frame complète.

**39/39** mesures réussies : 24 exactes, 11 numériques, 4 QUALITY_COMPARISON (erreur max 3,57792 × 10⁻⁷). **17/17** tests Rust (5 R3, 6 W2 et 6 W1 Geometry). Le rapport `mapping/codex_w2_nodes_r3_parity_report.json` a SHA-256 `08e9f83f4bf0fb100a548eb1e06a94102889af97d4039e019e17b0d58137138e`, binaire SHA-256 `b0514827319860d51918417d4844b1f577e552600d81c5eacb1b2c7312fbe938`. Le nouveau ledger (SHA-256 `4805a66fd7355e4cb18484b9f02bdfecd288a127d8e0d657ce0edfe8ce79a53b`) compte 54 classes GN PARTIAL,203 UNTESTED,9 CONTEXT_REQUIRED, toujours aucune complète. La preuve concerne ces modes choisis et non tous les types de courbes/hair, les n-gones auto-intersectants ou non planaires, les caches de simulation complets et le modèle d'items arbitraire de Blender.

## R4 - Fonctions déterministes, listes typées et Boolean contrôlé

`aether_nodes::eval_blender_node` exécute les 18 opérations Integer Math, les neuf Boolean Math, les opérations bit32, Float To Int selon son mode, les comparaisons float/int/vecteur/texte, Random Value (float/int/bool/vecteur) et Hash Value selon les types testés. Les champs réels sont observés sur un point Blender, et les paramètres sont traités à la précision Blender ; l'hachage Lookup3 de texte utilise bien les octets UTF-8 non signés (test de chaîne non-ASCII, deux graines). Les fonctions texte incluent longueur, inversion, trim, casse, slice, recherche, correspondance, remplacement et conversions string/nombre avec base/décimales/padding. Pour une sortie texte, la preuve est une réelle comparaison STRING EQUAL dans Blender, exactement égale au résultat natif, avec une seconde comparaison distincte qui doit être fausse (le mesh Blender ne stocke pas directement cet attribut chaîne). Le banc n'émule pas les valeurs attendues dans Python.

`CatalogValue::List { element, values }` ajoute un vrai type sérialisable préservant le type d'une séquence vide. Contenu homogène, limite 100 000 items et budget 4 millions de coût, validation de graphes et archives Bake ; JSON des variants existants inchangé. Split String respecte les items vides, List Length/Get Item, Field to List (Index et constante), Filter List et Sort List (groupes, sélection, inversion). Les 11 cas utilisent de vrais graphes Blender, List Get Item et une mesure par index, ou des comparaisons texte correspondantes ; aucun encodage en premier morceau ou concaténation comma. La sémantique Closure to List, les champs généraux, les menus/format dynamiques et les lists de types supplémentaires ne sont pas prouvés.

La route Mesh Boolean (catalogue et NodeTree) appelle désormais l'API CSG checked de l'agent 1. Les erreurs d'opérandes ouverts/non-valides sont propagées, sans succès vide. Huit configurations W1 rejouées sur ce noyau : topologie, aire/volume, composantes et domaine limité (critères géométriques, non identité d'indices). Rust vérifie séparément le refus explicite d'une surface ouverte.

**193/193** Function EXACT_MATCH, **11/11** List EXACT_MATCH, **8/8** Boolean QUALITY_COMPARISON (écart max 2,3841858265e-8), **6/6** tests Rust R4. Rapports sur Blender 5.2.2 d13f752e3b9c :
- `mapping/codex_w2_nodes_r4_parity_report.json` SHA-256 `9aa01d19e57046573629ecdec81e03edf7accce50333afd4821f2b731bfae42c`
- `mapping/codex_w2_lists_parity_report.json` SHA-256 `288c6a01e3f790cb45f51f555b748a1fb1af8f62755450ba3317b506356805a4`
- Binary fonctions/listes SHA-256 `57c43f5a291f25870abcaedf5db3e2f7d0cde9ee41d651ecc62f0df383678f21`
- `mapping/codex_w2_boolean_regression_report.json` SHA-256 `338528eb6dc0a8aa1346f49eef35e55e930fc545fc32ed5d14fa90c54d2ea9a1`, binary SHA-256 `eff865911904ae6056de4abb9873fff8b8fcc842db64d96f09f6ed556a3809fe`
- Ledger SHA-256 `856034d95e4711ab8647648bc0a988e0697b99c0f16779dc406c04c90cc18a6d` : 18 FUNCTION PARTIAL, 37 UNTESTED ; 59 GEOMETRY PARTIAL, 198 UNTESTED, 9 CONTEXT_REQUIRED, 7 COMPOSITING PARTIAL, 83 UNTESTED, 1 SHADER PARTIAL. Aucun compteur de classes intégralement maîtrisées.

## R5 - Matrices, rotations, couleurs et constantes typées

Le noyau natif `codex_w2/math.rs` ajoute 34 classes Function déjà enregistrées mais antérieurement non mesurées : Combine/Separate Matrix (16 sockets, y compris ligne 4), déterminant/inverse 4×4 et drapeau Invertible, multiplication/transposition, projection (division par |W|, y compris W négatif) vs transformation affine/direction, assemblage/décomposition TRS, Align Rotation/Euler avec pivots/facteur, Axes to Rotation, Euler/Quaternion/Axis Angle, rotations locales/globales, conversion des composantes, couleurs RGB/HSV/HSL (HDR inclus), constantes bool/int/string/vecteur 3D/couleur/rotation et retours ligne/tabulation. Les types/sockets invalides et valeurs non finies ne deviennent pas des valeurs par défaut. L'inverse singulière donne identité et Invertible=false selon Blender. Le cas projection W=0 non représentable renvoie une erreur native plutôt que de produire une valeur non finie.

La SVD native 3×3 utilise des rotations de Jacobi sur colonnes et fournit U, S et V complets, incluant la base d'espace nul. Quatre familles (pleine, rang 2, zéro, valeurs répétées) observées via 12 sorties réelles U/S/V. Contrôle de reconstruction U diag(S) V^T, orthogonalité, valeurs singulières et terminaison homogène des matrices ; non identité arbitraire du signe/de l'ordre des bases. Les quaternions de rotation sont comparés modulo antipodes, mais les sorties scalaires WXYZ de Rotation to Quaternion sont comparées directement. Les matrices et quaternions sont stockés par Blender sur de vrais attributs FLOAT4X4/QUATERNION ; les constantes texte sont validées par comparaison exacte, avec témoin distinct négatif.

**232/232** oracles comparés : 172 EXACT_MATCH, 48 NUMERICAL_MATCH (tolérance 3e-6), 12 QUALITY_COMPARISON (SVD tolérance 2e-5), erreur max 1,0485108393e-6. **12/12** tests Rust R5+R4. Les mêmes sources reconstruites conservent **193/193** Function R4 exactes, **11/11** List exactes, **8/8** Boolean qualité (écart max 2,3841858265e-8). Les rapports R4 initiaux sont archivés dans `mapping/*_R4_original.json` avec leurs SHA-256 inchangés.

Rapports nouvellement vérifiés :
- `mapping/codex_w2_nodes_r5_parity_report.json` SHA-256 `6c85c9b4dc084f1b763693d8de55d308313cd2b5b92fa8bbf48b991f8181b167`
- R4 fonctions `d7486d913888f42144be6fbf5857284e8ddcf648e7710e6d210ec39e50188fec`, list `5b3fd47cde9e3de866b615d77b18c0eed6b70e295d30fb9bbb3d4dbe78a46981`, Boolean `7cbdc19caf7c9bf91098fcee28662ba5d0c60fc20000274bf2433e2bc4b2d7b1`
- Binaire Function/List R4/R5 SHA-256 `69d081b00453ce0a471b718fb52af03e5c9089b04da297f59f7b73d6996ad412`, Boolean `31e30f73dcd1dc145324c7a30293a7f8282ecc6fe4d8b486fe1118f7fd338c95`.
- Ledger SHA-256 `05396a40f5348ea4fe214420f8b5392fa86f32f8977175038d20e0afabac0d91` : 52 FUNCTION PARTIAL, 3 UNTESTED (InputIntVector, InputMenu, FormatString), 59 GEOMETRY PARTIAL, 198 UNTESTED, 9 CONTEXT_REQUIRED, 7 COMPOSITING PARTIAL, 83 UNTESTED, 1 SHADER PARTIAL. Ces classes ne sont pas déclarées complètes ; la preuve est bornée aux types/entrées effectivement observés, notamment vecteurs 3D, pas les constantes int-vector ou menus dynamiques.

## R6 - Vecteurs dimensionnels exacts, items dynamiques, menus et format

Le modèle `CatalogValue` reçoit de manière additive Vec2/Vec4 float, IntVec2/IntVec3 signés i32 fixes et Menu avec identifiant sélectionné et définition ordonnée. Les valeurs 3D float historiques et leurs JSON restent compatibles ; les dimensions non représentables et types invalides sont refusés. Les ListElementKind et catalog_graph::Kind associés valident ces types dans les listes, graphes sérialisés et BakeStore, y compris les schémas de menus homogènes. Les tests natifs conservent 16777221 et les bornes i32 sans les convertir en float. Les consommateurs hors crate ont été audités (CLI main et wave86, matches à wildcard) ; aucune modification d'un crate externe.

`SocketItemCollection` ajoute une collection ordonnée d'items avec ID stable, prochain ID, item actif, Kind, métadonnées optionnelles type/domaine/structure et identifiants par côté explicites (Field_N/Grid_N, par exemple). Reorder ne modifie pas Wire.port, ne réutilise pas d'identifiant supprimé et garde l'item actif ; les mouvements hors limites sont des no-op. Ce noyau n'invente pas de contexte éditeur ; l'agent 6 doit raccorder les vrais nœuds/liaisons et valider les opérateurs.

Les graphes Menu/Format sont importés et évalués sur les vrais ports Item_N : MenuSwitch contrôle le schéma et les types des branches, renvoie la valeur sélectionnée et les sorties booléennes par ID. FormatString respecte ordre d'items, indices automatiques/explicites, noms, accolades échappées, formats communs (base, signe, largeur, précision, chemins # et chemins décimaux), et une seule largeur ou précision dynamique ; les syntaxes non prises en charge signalent une erreur précise. Blender 5.2.2 efface effectivement la sortie du cas combinant largeur et précision dynamiques ; le natif refuse ce cas explicitement. Les liens nommés du graphe et valeurs typées ne reposent plus sur un texte concaténé.

**42 observations Blender**, dont **34 contrôles validés** : 29 EXACT_MATCH, 4 QUALITY_COMPARISON (observation indirecte par vrai compositor CPU/EXR), 1 EXPECTED_REFUSAL, 0 échec. **8 CONTEXT_REQUIRED non comptés** : six liens GN int-vector explicitement invalides (leurs zéros ne sont pas un résultat), Vec4 via Store Named Attribute GN perd W (son entrée est Vector3), File Output Blender ne produit pas d'EXR pour un résultat 1×1 sans domaine spatial. En revanche IntVec2 dans Blank Image Size est réellement observé par le dataWindow EXR 7×5 ou 1×4 (clamp), Vec4 dans Blank Image Color par RGBA exact, IntVec3 par conversion explicite vers couleur float (16777221 devient 16777220 à cette conversion, pas dans le type natif). Aucun faux énoncé de parité du nœud compositor Blank Image natif ni de conservation de bits entiers au travers de la conversion float.

**35/35 tests Rust** (6 suites R6/R5/R4/R3/R2/W1), cinq exemples reconstruits. Les anciennes références sont toutes rejouées sur les mêmes sources : R5 232/232, R4 193/193 et List 11/11, Boolean 8/8, R3 39/39 et R2 49/49 ; les archives `*_preR6.json` préservent les rapports précédents à l'identique. La limitation R5 Dimension 2 non supportée est remplacée par une vraie Vec2 ; le test négatif cible désormais Dimension 5, aucun seuil différentiel modifié.

- R6 rapport `mapping/codex_w2_nodes_r6_parity_report.json` SHA-256 `80cc7b10a8fec5e3fd7848bd5bc1ca71ad09b9956a8c23bdb457308455037a54`, binaire `01386558c7c56bef2258bf93e6c6cc29b18e7a3d2c0533c59197ea1dac442160`.
- R5/R4/List rejoués SHA-256 `0a864b1bbaba29b9e65baf6c4919513b649f425980dbb4fc175d4b9417ed1ae2` / `22695e0b9d0935d4879ca67517456ace6f46304a1974dd2167fa360c1efa858d` / `3fd0c395bc55f2d83c86f6a9c07ff0d9912c2deaf8c8c1869f66209dd2d8c94f`, binaire commun `4ee9e9bf759338f49ad2b69c0b3dd4c71364a1b6c6e31ec562f14e1e99375dcb`.
- Boolean `ea1074a8645080613e14b13b9e9b694cb170bd117d26d3cbadc2e2a904afaef8` ; R3 `09586c49758addafbb82dfb07a828b18274e8238bc85b9759ab98a079529d519` ; R2 `5a53e8a98bd0d8f38d0a6697b635c0e81a01f28a5945202dceddc8525b2fe0a5`.
- Ledger SHA-256 `0ea3352976dcc28dda400f3102ca25dd47d0c8da587fe73770af7a172c1b2c84` : 55 FUNCTION PARTIAL (toutes les classes ont une mesure, pas toutes leurs variantes ni un taux de maîtrise), 60 GEOMETRY PARTIAL, 197 UNTESTED, 9 CONTEXT_REQUIRED, 7 COMPOSITING PARTIAL, 83 UNTESTED, 1 SHADER PARTIAL. Aucun FULL_MATCH de classe.

## R7 - Édition de maillage : champs de position, transformation, inversion et soudure

Le noyau natif `codex_w2/mesh_ops.rs` utilise le contexte de champs réel A2. Set Position évalue Position et Offset sur le maillage source puis applique uniquement sur la sélection. Position non connecté correspond au champ implicite Position ; le test constant connecte réellement FunctionNodeInputVector. Les adaptations face/point, vecteurs nommés, positions constantes, absence de sélection, géométrie libre et normales des faces sont mesurées. Les normales triangulaires/quad/n-gone suivent les opérations float32 correspondantes et le +Z de secours pour les faces dégénérées. Les caches de source analytique sont invalidés si la géométrie change.

Transform Geometry exécute TRS et matrice 4×4, translation, rotation quaternion/Euler, échelle négative/zero/non uniforme, cisaillement ; contrairement à Project Point, sa quatrième ligne n'entraîne pas de division perspective. Le vrai menu statique Components/Matrix est également traversé, avec contrôle d'identité du schéma. Les attributs et UV conservent leurs données. Flip Faces n'inverse que les faces sélectionnées, garde le premier coin et inverse les autres ainsi que corner attributes et UV ; compare le sens et l'ordre des indices réels.

Merge by Distance en mode All choisit les graines selon l'ordre d'index, sans fusion transitive (grille spatiale bornée) ; Connected suit la séquence réelle des arêtes et leurs centres de clusters mis à jour. Sélections et distances exactes/zero, groupe isolé et arête coïncidente, suppression de faces doublons, effondrement de coins contigus. La reconstruction utilise l'ascendance explicite A1 `edit_provenance::rebuild` puis mélange spécifique GN des attributs point/edge/face/corner (moyenne float/vecteur, i32 via double/arrondi, moitié des bools vraie). Les groupes d'arêtes et coins sont calculés depuis le remappage, non via plus proche voisin. Tests préservent les bits au-delà de 2^24, UV et matériaux/flags smooth ; aucun faux succès pour un polygone demandant une scission de boucle non contiguë (refus natif explicite, à traiter dans lot futur).

**46/46** véritables graphes comparés : 16 EXACT_MATCH, 30 NUMERICAL_MATCH (max 5,3644180e-7, tolérance fixée 3e-6). 27/27 tests Rust (lib + R7/R2/R3). Régressions sur mêmes sources : R3 **39/39**, R2 **49/49**. On a aligné l'ordre des arêtes **d'entrée** sur celui mesuré par Blender (nécessaire pour Connected) ; seuls les endpoints/attributs d'arêtes non orientés sont normalisés en sortie. Positions, indices, winding, tous domaines d'attribut observés, UV, matériaux, smooth et normales de faces comparés. Aucun claim composant curve/volume/instances ou champ arbitraire, topologie pathologique ou split non contigu.

- R7 `mapping/codex_w2_nodes_r7_parity_report.json` SHA-256 `a969151df1d400d23b9c16907fd2f98b1a034930252a73fe1705c33c1cf5215a`, binaire SHA-256 `0faf55fd85fdafeeb8f66675ed633194812b2c17deeac0dd9253c9ef98f2fb3b`.
- R3 rejoué SHA-256 `f9079277717b34546c557126bc4084cb42e15131551138a2e711c3c2be30de3a` ; R2 rejoué SHA-256 `f69e1b3985eccef26353675495943bb33cef6ee1d0e69b3028bb8abd811e1647`. Les rapports précédents sont préservés dans `*_preR7.json` avec leurs SHA-256 antérieurs.
- Ledger SHA-256 `a88c0709ab8117cd65fcfe4ceb679e7803653543847f97d19538d64058fe7147` : 64 GEOMETRY PARTIAL, 193 UNTESTED, 9 CONTEXT_REQUIRED, 55 FUNCTION PARTIAL ; aucun FULL_MATCH de classe.

## R8 - Extrusion de maillage en modes Vertices, Edges, Faces (Individual et Region)

Le noyau natif `codex_w2/extrude.rs` exécute la géométrie des trois modes depuis la sélection de domaine réelle et les champs Offset/Offset Scale évalués avant mutation. Offset non connecté utilise Normal ; les cas constants connectent effectivement un FunctionNodeInputVector. Les sommets, arêtes, faces et coins de sortie conservent une ascendance explicite ; les mélanges d'attributs utilisent les règles propres à l'extrusion (notamment union des booléens et flags sharp/smooth, matériaux de faces adjacentes, valeur par défaut si aucune ascendance), UV et métadonnées compatibles. Les arêtes libres, faces adjacentes, régions fermées et masques vides ou partiels sont traités. Une région fermée sélectionnée entièrement déplace ses sommets sans fabriquer des faces latérales artificielles ; les faces individuelles sont séparées. La présence de shape keys non évaluées avec extrusion effective est refusée explicitement au lieu de perdre leurs données. L'ancien alias Face Index reste valable uniquement pour Faces sans Selection et si l'index existe.

Les sorties Top et Side sont de vraies listes Bool typées, associées aux domaines observés (POINT / EDGE pour Vertices ; EDGE / FACE pour Edges ; FACE / FACE pour Faces). Les captures nommées explicites et les liens de ports Top d'un graphe importé vers Set Position ou Flip Faces ont été évalués. Le Blender de référence relie vraiment le champ anonyme Top à ces deux consommateurs puis capture séparément Top/Side sur leurs domaines. Le noyau natif ne prétend pas résoudre l'identité arbitraire d'attributs anonymes, tous champs différés, courbes, volumes ou instances.

**26/26** vrais graphes Blender comparés : 4 EXACT_MATCH, 22 NUMERICAL_MATCH (max 2,5331974e-7, tolérance fixée 3e-6). Positions, maillage complet, ordre des faces et winding, UV de coins, attributs de tous les domaines, indices matériaux et smooth, normales des faces, Top/Side et consommateurs aval. Seuls les endpoints et données d'arêtes non orientées sont canonicalisés ; ordre des arêtes source mesuré par Blender avant exécution. **22/22 tests Rust** lib/R7/R8 ; les deux exemples sont reconstruits RC0. Replay complet R7 sur ces mêmes sources **46/46** (16 exacts, 30 numériques).

- R8 `mapping/codex_w2_nodes_r8_extrude_parity_report.json` SHA-256 `24444bf452147029cc384d424cc45161133d41faacb011fca9f4df8f64fc21be`, binaire SHA-256 `c96e1dd9fcd4c6e434e1804bce8a84d9e6aea35a2380f63c14deea8e45fe3ae2`.
- R7 rejoué SHA-256 `1486dc37210bc6712453a8133de0ee9ac8ca4cd04be7ce70314e4bf0a64ebfdf`, binaire SHA-256 `e342cedf6be58abafba9d214a4801122d619c6aa2a94fab70e6329d58195f7f5`. Archive `mapping/codex_w2_nodes_r7_parity_report_preR8.json` conserve le SHA-256 R7 initial.
- Ledger SHA-256 `b9f70bf7cf3b713610f75aba91aa224616ee5ded9c0b9ac0fbc4b27275a21838` : 65 GEOMETRY PARTIAL, 192 UNTESTED, 9 CONTEXT_REQUIRED, 55 FUNCTION PARTIAL ; aucun FULL_MATCH de classe.
