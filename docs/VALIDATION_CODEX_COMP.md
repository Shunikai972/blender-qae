# Bloc C — compositeur CPU Blender 5.2.2 LTS

Les fonctions du module Rust public `aether_compositor::codex_context` consomment des images RGBA linéaires, des passes déjà résolues et des métadonnées fournies par le moteur. Ces API ne chargent pas une scène Blender et ne constituent pas une extension automatique de `CompNodeKind`. Les valeurs scalaires sont lues en R. Le rapport automatique `mapping/codex_comp_parity_report.json` fait foi uniquement pour les cas mesurés.

## Validation

- Référence locale Blender 5.2.2 LTS d13f752e3b9c, Cycles CPU, vue Raw, OpenEXR RGBA 32 bits, domaine 16 × 16, tous pixels et canaux. Le vérificateur rejette les dimensions, valeurs non finies et clés différentes.
- Tolérance absolue 3e-6 héritée des suites W271 pour les opérations en f32. Aucun seuil particulier pour le filtrage EWA ou les pics HDR.
- `cargo test --offline --target-dir target/codex_comp -p aether_compositor --lib`
- `cargo check --offline --target-dir target/codex_comp -p aether_compositor --all-targets`
- `python tests/differential/verify_codex_comp.py` dans l’environnement hors ligne de la mission. Le script écrit un script Blender dans un répertoire temporaire unique sous tests, puis le retire dans finally.

## Couverture et limites

- RLayers et SwitchView sélectionnent les passes et vues résolues par nom. ID Mask arrondit, compare puis applique SMAA en option. Cryptomatte classique et V2 partagent la sélection par identifiants flottants, deux rangs par passe, sorties Pick, Matte et Image. Le manifeste, le hachage des noms et la recherche des couches restent à la charge de l’appelant.
- SceneTime, Time et CurveTable existante, ImageCoordinates (uniformes, normalisées et pixels, décalage de fenêtre inclus), ImageInfo (transformation sans cisaillement, dimensions réalisées fournies), SequencerStripInfo (poignées et transformation fournies). Mask moyenne les masques déjà rasterisés. La rasterisation des splines reste hors périmètre implémenté.
- Image et OutputFile lisent et écrivent le profil EXR RGBA half scanline simple de `aether_io::exr`. Pas de sélection de slot, de transformation d’affichage ou de substitution de numéro de frame.
- Keying utilise saturation, balance, détection des contours, niveaux, masques garbage/core et despill. Les flous avant et après, la dilatation et le feathering restent à intégrer. KeyingScreen effectue l’interpolation gaussienne des positions et couleurs de marqueurs pré-échantillonnés.
- VecBlur applique les maxima par tuile, la dilatation des vitesses et le mélange profondeur/premier plan/arrière-plan de `node_composite_vector_blur.cc`. Defocus utilise le cercle de confusion par profondeur et le noyau bokeh fourni. Il manque l’érosion morphologique des rayons et la correction gamma. Rayon maximal de 512 px dans cette API.
- Denoise est un filtre bilatéral conjoint RGB guidé par albédo et normales, alpha préservé. Il est distinct d’OpenImageDenoise.
- Glare Sun Beams reproduit le décalage pseudo-aléatoire de `blenlib/intern/noise.cc`. Displace et Corner Pin utilisent une B-spline cubique ou le filtre EWA de `blenlib/intern/math_interp.cc`, table des poids comprise. Les gradients viennent des différences finies sur blocs 2 × 2 ou de la dérivée de l’homographie. Le nouveau champ `GlareParams::jitter` vaut zéro par défaut.
- CONTEXT_REQUIRED pour MovieClip, MovieDistortion, TrackPos, PlaneTrackDeform, Stabilize, StringToImage et Viewer. L’homographie de Corner Pin traite les quadrilatères fournis, sans accès automatique aux pistes ni aux clips.

## Colorimétrie

La configuration Blender `upstream/blender/release/datafiles/colormanagement/config.ocio` définit le blanc ACES pour AP0 (ACES2065-1, référence) et AP1 (ACEScg). Les transformations OCIO intégrées ACEScg_to_ACES2065-1 et la conversion ACES vers XYZ D65 sont nécessaires avant les matrices suivantes. Les lignes sont données en ordre RGB, pour un vecteur colonne XYZ D65. La conversion inverse utilise la matrice inverse. Ces données documentaires ne sont pas déclarées comme une implémentation OCIO.

| Espace linéaire cible | R | G | B |
|---|---|---|---|
| Rec.709 | 3.2409699, -1.5373832, -0.4986108 | -0.9692436, 1.8759675, 0.0415551 | 0.0556301, -0.2039770, 1.0569715 |
| P3 D65 | 2.4934969, -0.9313836, -0.4027108 | -0.8294890, 1.7626641, 0.0236247 | 0.0358458, -0.0761724, 0.9568845 |
| Rec.2020 | 1.7166512, -0.3556708, -0.2533663 | -0.6666844, 1.6164812, 0.0157685 | 0.0176399, -0.0427706, 0.9421031 |

Display P3 requiert en plus la courbe de transfert sRGB. AgX requiert les transformations de vue et tables associées. Aucune parité des looks AgX ou de la chaîne OCIO complète n’est revendiquée.
