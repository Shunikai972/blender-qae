# JPEG baseline

API publique aether_io::codex_jpeg::{encode, decode}. RGB8 de haut en bas, dimensions 16 bits, qualité de 1 à 100. Le lecteur impose un plafond de pixels fourni par l'appelant. Le code utilise une DCT séparable, des tables de quantification et des codes de Huffman canoniques. Un test Rust couvre une image 17 × 11, la limite de pixels, une taille invalide et toutes les troncatures du flux de test.

Reproduction isolée, avec le module Rust du moteur compilé directement dans le binaire de test.

```powershell
rustc --edition=2021 -Dwarnings --test crates/aether_io/src/codex_jpeg.rs -o target/codex_io_dna/codex_jpeg_test.exe; if ($LASTEXITCODE -eq 0){ & target/codex_io_dna/codex_jpeg_test.exe }
rustc --edition=2021 -Dwarnings crates/aether_io/examples/codex_jpeg.rs -o target/codex_io_dna/codex_jpeg.exe
python tests/differential/verify_codex_jpeg.py
```

Deux fichiers 23 × 19 sont décodés chacun par Rust et Blender 5.2.2 en mode Non-Color. Pour le dégradé RGB encodé en Rust 4:4:4, l'écart maximal est de 2 niveaux sur 255, avec une limite de 3 niveaux pour un arrondi d'IDCT unitaire sur la luminance et la chrominance convertie (coefficient bleu 1,772). Pour le dégradé neutre encodé par Blender, l'écart maximal est de 1 niveau, limite 1. Ce contrôle compare les décodeurs, sans prétendre que la compression est sans perte.

Limites du décodeur : JPEG séquentiel 8 bits, une seule passe, gris ou YCbCr ordonné 1/2/3. Réplication des chromas sous-échantillonnés sans interpolation fine. Pas de progressif, CMYK, orientation EXIF, profils ICC ou codage arithmétique. Les codes de l'encodeur sont de longueur fixe par table, sans optimisation de taille.
