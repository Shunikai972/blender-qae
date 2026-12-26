# Bloc A — SDNA et images

## Reproduction

Depuis la racine Aether avec les variables de la mission et le cache Cargo local.

```powershell
cargo test --locked --offline -j 2 --target-dir target/codex_io_dna -p aether_dna -p aether_io --lib
cargo build --locked --offline -j 2 --target-dir target/codex_io_dna -p aether_dna --example codex_scene
cargo build --locked --offline -j 2 --target-dir target/codex_io_dna -p aether_io --example codex_png
python tests/differential/verify_codex_io_dna.py
cargo build --locked --offline -j 2 --target-dir target/codex_io_dna -p aether_io --example codex_io
python tests/differential/verify_codex_archives.py
```

Le script écrit son rapport après les assertions de Blender et la relecture Rust. Les exécutables Rust génèrent les fichiers. Le script Blender vérifie les objets, le parentage, les os, les poids, les UV, les deux matériaux et leur affectation, la shape key, la subdivision éditable, le monde, le nom de l'action et son évaluation à l'image 11. Rust relit le fichier recompressé et contrôle positions, UV, groupes et poids, index de matériau, nombre de matériaux et présence du monde, de l'action et du rig. Les valeurs de scène testées sont exactement représentables en binaire. Les images sont comparées en Non-Color, origine verticale inversée, avec une borne de 1,2e-7 correspondant à un epsilon float32 près de 1. Le test HDR porte sur les métadonnées et les valeurs RGBE brutes.

## Portée

- Les deux chemins autonomes partagent l'émission CD_MDEFORMVERT (type 2) dans Mesh.vdata et bDeformGroup dans vertex_group_names. Le lecteur suit les pointeurs via SDNA et protège la liste contre les cycles. L'attribut entier material_index est sur le domaine FACE. Le chemin complet accepte le World avec writer::export_full_blend_scene_with_world et rejette les parents absents et cycliques. Le dictionnaire blender522.sdna préexistant est intégré, sans scène modèle. Les implémentations de pose, objets, Animation, NLA, drivers, contraintes, Grease Pencil et arbres de nœuds de scene_full restent limitées aux variantes existantes. Aucune parité générale de réévaluation ni d'édition après réimport n'est revendiquée. Le Zstd du writer utilise des blocs bruts RFC 8878.
- Le lecteur utilise la largeur ID.name du schéma. Le writer mesh seul accepte 255 octets UTF-8 utiles dans name[258] (préfixe 2 + NUL). Le writer de scène complète lit désormais la largeur dans le SDNA ; les templates historiques gardent leur limite de 63 octets. Voir [validation des ID pleine largeur et des pointeurs de mesh](VALIDATION_CODEX_FULL_IDS.md). sdna_compat reconstruit les champs et pointeurs sans reproduire les migrations sémantiques de toutes les versions. Les anciens CustomData et les AttributeStorage modernes nécessitent des chemins distincts. Aucune conversion universelle des couches, identifiants ou action slots n'est promise.
- aether_io::image_codecs expose encode_png16/decode_png16, filtres adaptatifs et passes Adam7, gris/GA/RGB/RGBA 8 ou 16 en lecture et palette 8. Écriture RGB(A) 8 non entrelacée et 16 avec choix d'entrelacement. decode_hdr_with_metadata cumule les expositions et conserve le dernier gamma, sans altérer les pixels. TIFF classique par bandes 8 bits top-left chunky, gris ou RGB(A) non prémultiplié en lecture, brut/Deflate/LZW et prédicteur horizontal, RGB(A) brut ou Deflate en écriture. Pas de BigTIFF, de tuiles ni d'écriture LZW.
- Interfaces préexistantes pour Gemini dans aether_io::vdb_dense — read_sparse_grid::<1/3>, read_sparse_mapped_grid, read_sparse_f64, read_sparse_vec3i, SparseGrid::sample, active_regions, SparseAffineStream, write_sparse_archive et variantes avec instances ou points. Préserver le masque actif et les valeurs de fond. Aucun branchement à aether_nodes.
- Le périmètre FBX, USDC, Alembic, VDB et EXR reste à compléter et revalider. Le corpus existant des archives, relancé avec codex_io.exe dans un répertoire isolé, donne 21 PASS / 0 FAIL sur Blender 5.2.2 LTS d13f752e3b9c. Voir mapping/codex_archives_parity_report.json. Sur les axes FBX, erreur maximale 7,027830462025264e-8 pour une tolérance préexistante de 1e-6 (rotations en float32). Écart nul sur les autres mesures, dont densité et vitesse VDB aux coordonnées échantillonnées, courbes et points ABC sur deux images, UV et couleurs ABC, skinning, formes et animation FBX / USDA. Le test USDA ne valide pas USDC. Aucune nouvelle mesure EXR. Pour JPEG baseline, voir VALIDATION_CODEX_JPEG.md. AVIF, JPEG2000, WebP et FFmpeg sans port Rust natif dans ce bloc.
