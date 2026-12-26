# Bloc C : conversions lineaires et position de piste

Suite complementaire au rapport VALIDATION_CODEX_COMP.md. Elle ne modifie pas les seuils precedents.

## ConvertLinearSpace
Le noeud Rust de graphe `CompNodeKind::ConvertLinearSpace { from, to }` traite une entree `Image` RGBA f32. Les six valeurs typees de `codex_linear_space::LinearSpace` sont Rec709, P3D65, Rec2020, XyzD65, AcesAp0 et AcesCg. P3D65 et Rec2020 sont lineaires : aucune courbe sRGB, Rec.1886 ou PQ n'est appliquee. L'ancien noeud ConvertColorSpace/sRGB reste compatible. Pas de LUT AgX/Filmic, adaptation de vue, rendu HDR ecran ni lecture de fichier OCIO arbitraire.

Les matrices XYZ D65 vers les primaires Rec.709/P3/2020 viennent de `upstream/blender/release/datafiles/colormanagement/config.ocio`. AP0/AP1 partent des primaires ACES, de leur blanc (0.32168, 0.33767) et d'une adaptation Bradford vers le blanc D65 (0.3127, 0.3290). La matrice composee est calculee une fois par image en f64, puis les valeurs sont restituees en f32 sans ecretage. Un depassement non fini est une erreur. La conversion ne modifie pas l'alpha, meme pour du RGB HDR transparent.

Comparaison du graphe Rust reel a la sortie EXR f32 du noeud Blender Convert Colorspace CPU, image 16 x 16 contenant dix couleurs distinctes : primaires, noir/blanc, couleurs HDR et negatives, alpha 0/partiel/1. Verification 6 x 6 conversions dont 6 identites, des quatre canaux et de l'ensemble des pixels ; seuil absolu 3e-6 (meme critere matriciel que W271), egalite exacte pour alpha.

## Track Position
`codex_track_position::evaluate` recoit les marqueurs tries, la taille du clip a l'image evaluee, la premiere image scene du clip et le mode. Le code reproduit la recherche d'intervalle de BKE_tracking_marker_get (incluant le choix observe sur les lacunes), le premier marqueur actif, le decalage du clip et les quatre composantes de vitesse en pixels. Dans Blender 5.2.2, Relative Frame lit la valeur de la prise Frame comme image scene de reference, et non comme decalage relatif comme le suggere l'infobulle. Le calcul utilise un temps i64 pour eviter le debordement en bord d'intervalle i32.

L'API n'effectue ni decodage de film ni estimation de mouvement. Elle est appelable depuis Rust avec le contexte fourni et ne constitue pas un lecteur universel MovieClip. La validation cree une sequence PNG 32 x 16 et une piste dans Blender : marqueurs desactives, lacune entre les images clip 3 et 5, clip commencant a l'image scene 10. Les sorties X, Y, Speed XYZW du vrai noeud sont lues en EXR f32 ; quatre modes x huit images scene, y compris avant et apres les marqueurs. Ecart attendu nul car les coordonnees et dimensions choisies sont exactement representables. Pas de conclusion sur la stabilisation, MovieDistortion, le dessin de texte ou le tracking automatique.

## Reproduction (PowerShell 5.1, environnement hors ligne du cahier)
```powershell
cargo test --locked --offline -j 1 --target-dir target/codex_comp -p aether_compositor --lib --tests
cargo check --locked --offline -j 1 --target-dir target/codex_comp -p aether_compositor --all-targets
python tests/differential/verify_codex_linear_space.py
python tests/differential/verify_codex_track_position.py
```
Les verificateurs utilisent --background --factory-startup --python-exit-code 1 --python avec des scripts temporaires uniques sous tests/, retires dans finally. Option --reference-only puis --use-reference pour generer la reference pendant l'attente de Cargo. La reference en cache est liee au script, a la fixture et a l'horodatage du binaire de reference, dont le hash de build est controle dans Blender. Pour une verification completement fraiche, ne passer aucune option.

## Fichiers
- crates/aether_compositor/src/lib.rs : deux exports et branchement du noeud de graphe (ancien comportement conserve)
- crates/aether_compositor/src/codex_linear_space.rs et codex_track_position.rs : implementation + tests
- crates/aether_compositor/examples/codex_linear_space.rs et codex_track_position.rs : executables Rust pour le differentiel
- tests/differential/verify_codex_linear_space.py et verify_codex_track_position.py : references Blender et comparaisons
- mapping/codex_linear_space_parity_report.json et codex_track_position_parity_report.json : produits par le test, pas par l'API
- docs/VALIDATION_CODEX_COMP_LINEAR_TRACK.md : cette note


## Resultats mesures (26-12-2026, parcours manuel lie a la bibliotheque Cargo)
- Rust 1.100.1, x86_64-pc-windows-gnu. Les deux exemples publics sont lies avec -Dwarnings a la bibliotheque fraiche produite dans target/codex_comp, SHA-256 d78352b346914093e5a95cdf3c4b46457ab618383c0956c3a9d85f040fb5bc40. Le meme calcul Rust utilise par la bibliotheque et les points d entree publics est execute : aucun filtre simule.
- Espace lineaire : 36/36 couples, 9 216 pixels RGBA, pire ecart f32 de 2.384185791015625e-7, alpha exact. Le lecteur reconstruit le vrai float32 depuis la representation decimale Rust avant comparaison.
- Track Position : 32/32 cas, 192 valeurs numeriques, ecart maximal 0 exact.
- Le rapport historique de 18 cas a ete regenere par le verificateur Cargo deja actif, SHA-256 identique a la sauvegarde : 676694e87de7b9505edfc2453e18c5f98538f348deefe18147aa6692baa2add5 ; ecart max 1.5499754333347937e-6. Ces 18 cas sont des scenarios, pas une couverture complete de 18 types de noeuds.
- Les deux exemples lies directement ne remplacent ni cargo test ni cargo check --all-targets. Les deux rapports JSON mentionnent le chemin d execution (Cargo ou executable manuel et son hash).

## Confirmation par Cargo
Les deux verificateurs (references natives de cette execution, option --use-reference) sont repasses par cargo run --locked --offline -j1 : 36/36, ecart 2.384185791015625e-7 ; 32/32, ecart nul. Cargo test --lib --tests : 23 unitaires + 3 integrations, aucun echec ni ignore. Cargo check --all-targets : code 0, aucun avertissement dans les quatre journaux. Ces commandes incluent le nouveau module Keying dans le crate. Les mesures differentielles de Keying sont documentees a part.
