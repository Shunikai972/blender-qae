# Bloc C : post-traitement du matte Keying

## Fonction et limites
`codex_context::key_post::keying_with_postprocess` accepte les images RGBA f32 de la plaque, de la couleur clef et des masques core/garbage, les reglages de Keying et `PostSettings { blur_size, dilate_size }`. Le parcours anterieur `codex_context::keying` reste disponible. Les deux utilisent la meme fonction de composition/despill. Le resultat conserve les sorties Image, Matte, Edges.

Ordre CPU trace dans Blender v5.2.2, `node_composite_keying.cc` : ajuster les niveaux et les masques, flouter le matte, dilater/eroder, puis recalculer la couleur a partir du RGBA ORIGINAL et du matte final. Les contours sont calcules AVANT les effets spatiaux. Le flou observe utilise Box separe en deux passes, rayon = taille / 2, bord etendu (l'infobulle parle pourtant de gaussien). Taille 1 : pas de changement. La morphologie emploie le maximum (dilatation) ou minimum (erosion) sur un disque, pas sur un carre. Le cercle est tronque aux bords de l'image.

L'API rejette explicitement une taille de flou >512, un rayon morphologique absolu >256 ou une estimation du travail >512 millions d'echantillons ; elle ne simule pas des requetes hors budget. Le pre-flou specifique a la chrominance et le feathering des contours restent non portes. Il ne s'agit pas de l'ensemble du noeud Keying.

## Verification independante
`python tests/differential/verify_codex_key_post.py` realise les images de reference via le Blender 5.2.2 LTS local (hash d13f752e3b9c), en arriere-plan et reglages usine, et execute l'exemple Rust `codex_key_post` par Cargo. Image synthetique 16 x 16 : fond vert, diagonale, deux points excentres, HDR, couleurs et alphas fractionnaires, masques core/garbage. Huit couples (flou, dilatation) : (0,0), (1,0), (2,0), (5,0), (0,1), (0,-2), (4,2), (3,-1). Pour chaque reglage : trois sorties EXR f32, tous pixels et canaux ; seuil absolu 3e-6. Le verificateur constate aussi que les regles actives modifient reellement le matte et que les contours restent identiques. Le PNG/viewport n'est pas utilise comme oracle.

## Contexte toujours requis
Track Position a un noyau valide sur marqueurs fournis, mais il faut resoudre le clip et ses pistes dans l'hote. MovieClip (decoder/selection de frame), MovieDistortion (calibration), PlaneTrackDeform (observations et homographie), Stabilize (solution de suivi), StringToImage (polices et rasterisation) et Viewer (surface de sortie de l'hote) ne doivent pas etre presentes comme des traitements autonomes valides. Defocus non garanti pour tous les types de diaphragme ou la reponse Z physique. Les profils OCIO de vue et LUT AgX/Filmic ne sont pas couverts par six matrices lineaires. Denoise guide deja present n'est pas OIDN ; le rapport de disponibilite du runtime Cycles ne prouve pas une integration Rust du denoiser.

## Resultat execute
Le vrai binaire Cargo codex_key_post a obtenu 24/24 (huit reglages x trois sorties, 6 144 pixels RGBA), ecart maximal 0,0 sur le jeu verifie, seuil 3e-6. Les trois sources du rendu natif (Image, Matte et Edges) sont comparees independamment. Resultat : mapping/codex_key_post_parity_report.json. Les 23 tests unitaires et 3 tests integration de la crate sont passes, et cargo check --all-targets est sorti sans avertissement. Pas de parite etendue au preblur chroma ni aux diverses fonctions de feathering.
