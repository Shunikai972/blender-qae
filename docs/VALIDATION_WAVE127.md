# Vague 127 — matériaux GPU et débruitage

Les API sont dans `aether_render::gpu::pathtrace` avec la fonctionnalité Cargo `vulkan`.

- `render_gpu_pathtrace_materials` accepte des images RGBA8 de tailles différentes et des graphes de couleur. Chaque triangle conserve son indice de matériau après le tri BVH. Le tampon contient les images contiguës et les coordonnées se répètent dans la seule image sélectionnée.
- `render_gpu_shader_trees` prend un arbre par objet et une image optionnelle par arbre. Le compilateur suit les liens depuis la sortie, vérifie les dépendances et produit du WGSL à partir de valeurs typées. Le code rejette cycles, entrées incompatibles et valeurs non finies. Il ne concatène aucun identifiant fourni par la scène.
- Les 100 variantes de `aether_materials::ShaderNodeKind` figurent dans un test de génération validé par Naga. Un autre test compare tous les pixels de deux rendus Vulkan. Les cas de parité avec Cycles sont limités au [rapport 127](../mapping/wave127_parity_report.json) et aux tests antérieurs. Les BRDF, les volumes et les sorties de hauteur restent simplifiés. Le relief et le déplacement ne modifient pas la géométrie.
- `aether_render::oidn::denoise_srgb_rgba8` appelle un utilitaire C++ local lié à Intel Open Image Denoise. L’échange passe par des tubes binaires, le chemin du programme est fourni explicitement. Cette dépendance native est facultative. Le filtre CPU travaille en sRGB 8 bits et préserve l’alpha. Le test mesure une erreur quadratique moyenne de 345,6226 avant filtrage et 10,4850 après filtrage sur une plage grise bruitée de 96×96. Les entrées HDR, albédo et normales ne sont pas encore raccordées.

## Commandes

```powershell
cargo test -p aether_render --features vulkan --quiet
python tests/differential/verify_wave117.py
python tests/differential/verify_wave123.py
python tests/differential/verify_wave127.py
& ./tools/build_oidn.ps1
cargo run -p aether_render --quiet --example verify_oidn
```

Le test 127 lit trois pixels linéaires d’une image EXR calculée dans Cycles et vérifie les mêmes coordonnées sur le GPU avec deux images et deux objets. L’écart maximal par composante vaut 0,0009804 pour une tolérance de 1/255 + 0,000001.
