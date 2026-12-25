# Validation Codex des formats 3D

Le script `python tests/differential/verify_codex_io.py` contrôle la version et le hash du Blender local, crée les fichiers sous un répertoire temporaire dans `tests`, puis les efface. L’exemple `crates/aether_io/examples/codex_io.rs` effectue les lectures et écritures natives. Les résultats se trouvent dans `mapping/codex_io_parity_report.json`. La comparaison exige des tailles identiques et une erreur absolue au plus égale à 10⁻⁶.

## Alembic Ogawa

Le panneau de deux triangles contient UVMap et Detail, chacune contrôlée aux six coins. Les couches suivantes passent par `.arbGeomParams`, avec indices et ordre des coins inversé selon le changement de repère. Tint est une couleur RGBA par sommet exportée aux coins et comparée après import dans Blender. Le champ flottant heat est contrôlé à la relecture Rust. Blender ne l’expose pas dans ce trajet d’import de maillage, il ne bénéficie donc pas d’un statut différentiel. La relecture des couleurs ramène les coins aux sommets et ne représente pas les discontinuités de couleur sur un sommet partagé.

Les fichiers de polylignes et de points ont chacun deux images à 24 Hz, avec trois puis quatre positions. Les longueurs des polylignes sont également contrôlées. La propriété native des identifiants est `.pointIds`. L’ancien nom `.ids` reste lisible. Un essai avec ce seul ancien nom faisait échouer le chargement du schéma IPoints dans Blender. Les identifiants non consécutifs et les doublons font l’objet d’un test Rust distinct. L’export de flux est limité à une forme par fichier, 1 à 255 échantillons non vides et des polylignes ouvertes. Il ne sérialise pas de splines rationnelles.

## OpenVDB

Le module OpenVDB intégré à Blender écrit puis relit deux arbres de profondeur 5/4/3, float et vec3s. Six coordonnées par grille couvrent le fond non nul, une coordonnée négative, des voxels distants d’un million d’unités, une tuile de côté 8 et une tuile racine de côté 4 096. Les valeurs et l’état actif sont comparés. La lecture sparse utilise trois feuilles par grille, sans allouer la boîte englobante. Les fichiers générés utilisent le masque actif et Blosc1, comp=6.

Le chemin dense est contrôlé séparément avec `tests/ref_smoke_522.vdb`, comp=4, en comparant les 512 valeurs de densité et les 512 vecteurs de vitesse aux valeurs du lecteur intégré à Blender. Aucune fixture Blosc2 ou v3 n’a été validée. La nouvelle API sparse accepte les arbres float32 et vec3s avec UniformScaleMap et les versions de fichier 224 et 225. Elle borne l’entrée à 256 Mio, les feuilles à 8 192 et les tuiles stockées à 262 144. Les demi-flottants du cache de fumée utilisent le lecteur dense existant.

## FBX et USD

Le banc ouvre les fichiers produits par Rust avec les importateurs natifs de Blender, puis inspecte les données et les poses évaluées. Pour chaque format, les mesures portent sur la relation Root → Tip, les matériaux Clay et Gold affectés par face, les poids unitaires des quatre sommets, les quatre déplacements de la forme Lift et les translations locales des deux os aux images 1 et 3.

En FBX, la matrice locale applique l’inverse de PostRotation. La sonde compare la première colonne de la rotation avec PreRotation de 35° et PostRotation de 15° autour de Z. Les matrices de pose et les canaux sont mesurés séparément pour un enfant connecté. Blender importe la variation de 0,25 sur Y et verrouille la tête de l’enfant au bout du parent. Une seconde armature dont les os sont déconnectés vérifie la translation effective. L’écart de 0,25 serait visible si on assimilait les canaux à la pose connectée.

Le nouvel export USD écrit de l’USDA avec SkelRoot, Skeleton, SkelAnimation, BlendShape et GeomSubset. Les poses de repos sont limitées aux translations, dans l’ordre parent avant enfant. Les rotations animées en quaternion sont écrites, mais les rotations non triviales ne font pas partie du test USD. Les matériaux vérifiés concernent les affectations, sans comparaison du rendu. Le banc ne démontre ni les variantes USDC, ni tous les ordres Euler, ni le réimport Rust d’un rig USD complet.
 
## Résultats

Les 21 comparaisons passent. L’écart absolu maximal de 7,027830462025264 × 10⁻⁸ concerne la colonne de rotation FBX. Sur le cache de fumée, les 512 densités et 512 vecteurs sont égaux aux valeurs lues par Blender. Le contrôle des tuiles et des coordonnées distantes passe pour les deux types de grille. La séquence Alembic passe d’une polyligne de trois points à deux polylignes de deux points.
