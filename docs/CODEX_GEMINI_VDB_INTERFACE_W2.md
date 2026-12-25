# W2 G-7 — Interface lecture seule OpenVDB native (A4 → Gemini)

Ce contrat sépare parsing/stockage sparse CPU (A4) des pages, bind groups, atlas et requêtes de rendu GPU (Gemini). Le rendu n'est pas modifié ici.

## Chemin public

```rust
use aether_io::vdb_dense::{read_sparse_grid, SparseStreamBudget};
let grid = read_sparse_grid::<1>(&archive_bytes, "density")
    .ok_or("unsupported, missing or non-affine density grid")?;
let stream = grid.affine_stream_view(SparseStreamBudget {
    max_tiles: 262_144,
    max_leaf_blocks: 8192,
    max_source_bytes: 64 * 1024 * 1024,
})?;
let stats = stream.stats();
let background = stream.background(); // &[f32; 1] dans cet exemple
let index_to_world = stream.index_to_world();
let world_to_index = stream.world_to_index();
for tile in stream.tiles() {
    // Les grandes tuiles restent en un enregistrement : origine i32 ×3,
    // côté 8/128/4096, active bool, value &[T;N].
    // Ne JAMAIS les développer en side³ voxels.
}
for leaf in stream.leaf_blocks() {
    // origine i32×3, masque &[u8;64], valeurs &[[T;N]], 512 voxels exacts.
    // Les valeurs inactives sont conservées; ne pas les remplacer par le fond.
}
```

- `SparseGrid<N,T>` contient le tree décodé. Float `N=1,T=f32`, Vec3s `N=3,T=f32`; variantes i32/i64/bool via les lecteurs spécialisés existants. `SparseAffineStream<'a,N,T>` emprunte la grille pendant tout usage; les références vers tuiles/blocs restent valides tant que la grille existe et n'est pas mutée. Pas de copie des payloads ni d'allocation de boîte dense. Le render convertit et uploade explicitement dans ses propres buffers; ne pas caster arbitrairement un struct Rust avec bool/references en WGSL, il ne s'agit pas d'une ABI GPU packed.
- `index_to_world` et inverse sont des matrices f64 **row-vector**, translation à la 4e ligne. Convertir mathématiquement vers la convention GPU souhaitée. Coordonnées des voxels indices i32 signés, aucune hypothèse de petites coordonnées ni de voxel_size uniforme; transforms cisaillées/non uniformes sont supportées. `read_sparse_mapped_grid` garde les frustums non affines, mais `affine_stream_view` les **refuse explicitement** jusqu'au support réel de la transformation non linéaire par le GPU (G-7 V1 affine seulement). Matrices singulières/non finies : refus.
- **Leaf 8×8×8** : ordre OpenVDB x-major, y puis z; offset `x*64+y*8+z`; bit actif = `mask[offset/8] & (1 << (offset%8)) != 0`. L'activité n'est pas équivalente à value ≠ background. Un voxel actif égal au fond reste actif. Un voxel inactif peut avoir une valeur différente du fond (notamment SDF intérieur) et doit être échantillonné correctement. Tuiles et feuilles ne se chevauchent pas dans un tree valide; absence de région = background, inactive. 
- Toutes les tuiles stockées sont exposées, y compris les tuiles inactives non-background; `active_regions()` existe toujours pour parcours uniquement actif avec side=1/8/128/4096 (pas expansion des tuiles); `sample(index)` donne l'oracle CPU (valeur, actif).
- Budget vérifié avant affichage/upload : max nombre de tiles, feuilles, octets logiques source. `stats.source_bytes` = valeurs CPU complètes + 17 octets/tile (origine/side/active) + 76 octets/leaf (origine/masque) + background + 2 matrices f64, metadata exclue; **pas une mesure ou promesse de VRAM** (alignement, atlas, hash table, copies et budget GPU sont à gérer chez Gemini). `active_bounds` inclusives en i64, aucun calcul de taille dense requis. Nombre de voxels actifs dans tuiles en u64 distinct du nombre d'enregistrements.
- Pour int64 et bool, préserver les bits dans le stockage source; le GPU densité/velocity V1 peut n'accepter que f32 plutôt que faire des conversions silencieuses. Aucune conversion point-cloud OpenVDB PointDataGrid vers fog revendiquée.

## Test de référence

Le banc `python tests/differential/verify_codex_w2_volumes.py --no-build` doit être lancé après compilation de l'exemple natif `cargo build --offline --jobs 2 -p aether_io --target-dir target/codex_w2_volumes --example codex_w2_volumes`. Il produit et relit de vrais fichiers Blender 5.2.2 d13f752e3b9c via OpenVDB, dont un voxel actif à x=-1 000 000, une feuille avec valeurs inactives distinctes, une tile 128 inactive et une tile racine active 4096³; contrôle counts et bounds contre le binding officiel, mask/payload et matrices inverse en Rust, refus budget et frustum. Les rapports n'exercent ni GPU ni page table ni le rendu, leur validation appartient à Gemini G-7.

**Résultat R4 RC0 réel.** Campagne VDB 107/107 (6 nouveaux contrôles stream), rapport `mapping/codex_w2_volumes_vdb_report.json`. Le binding OpenVDB confirme `activeVoxelCount=68 719 477 253`, `activeLeafVoxelCount=5`, bornes actives de `[-1000000,0,-32]` à `[8191,8191,8191]` pour les grilles scalar et vector. Natif : seulement 3 tiles et 2 leaves/1 024 valeurs de leaf, `source_bytes=4571` scalaire ou `12795` vecteur. L'énorme bounding box n'est jamais matérialisée. Vérification réelle des trois refus de budget (tiles, leaves, octets) et du rejet frustum, valeur/activation du voxel signé et masques, inverse affine. Ces chiffres ne sont pas un benchmark GPU.
