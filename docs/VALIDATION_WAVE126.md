# Vague 126 — import de données

## Formats

- `crates/aether_io/src/blosc.rs` décode les blocs Blosc1 v2 LZ4 et Zstandard. Il prend en charge les flux séparés, les blocs bruts, la permutation des octets et des bits et les décalages de blocs hors ordre. La taille maximale fournie par l’appelant reste contrôlée. Les fichiers de test ont été produits par C-Blosc. Le décodage Zstandard utilise `ruzstd`.
- `import_exr_tiled_level` lit un niveau de mipmap OpenEXR en mode ROUND_DOWN ou ROUND_UP. Le test construit une chaîne 4×2, 2×1, 1×1 et vérifie aussi le rejet du niveau suivant. Les pixels RGBA sont rangés du bas vers le haut, comme dans le lecteur initial.
- `import_exr_deep` lit des échantillons HALF et FLOAT en lignes ou en tuiles, pour les compressions NONE et ZIPS. Les pixels suivent l’ordre du fichier. Le pixel i utilise `offsets[i]..offsets[i+1]` dans chaque canal. Les quatre images de référence comportent des pixels vides et des bords de tuiles incomplets. Les canaux UINT, les parties multiples et les niveaux deep supplémentaires sont refusés.
- `import_fbx_scene` conserve les contraintes, leur type, leurs identifiants, leurs liens OP, le poids et l’activation. Un FBX 7.4 synthétique vérifie ces propriétés. Le solveur de contraintes FBX reste à faire.
- `import_usdc_composition` extrait les sélections et références, puis résout les types des primitives des variantes actives et des références internes directes. Les ressources externes restent des métadonnées. Les couches imbriquées et les dictionnaires personnalisés ne sont pas composés.

## Vérification

Depuis la racine, lancer `cargo test -p aether_io --quiet`, puis `python tests/differential/verify_wave126.py`. Le script utilise le module USD livré avec Blender 5.2.2 et crée deux scènes temporaires. La primitive référencée suit le choix de variante dans les deux cas. Voir le [rapport détaillé](../mapping/wave126_parity_report.json).

Les tests historiques 109, 114, 118, 121 et 122 ont été rejoués. Les comparaisons OpenVDB concernent les caches que Blender produit. Les autres codecs sont contrôlés par les fichiers de référence de [tests/fixtures126](../tests/fixtures126). Le script de génération n’est requis que pour les recréer.
