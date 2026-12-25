# Reprise AETHER après la vague 82

Blender 5.2.2 LTS, d13f752e3b9c, démarrage en arrière-plan avec paramètres usine. Rust stable 1.100.1, cible x86_64-pc-windows-gnu. Les exemples Rust utilisent les bibliothèques du workspace. Les sondes temporaires Blender sont supprimées dans un bloc finally.

## Vérifications

Le décompte initial de Cargo a donné 112 tests. Les 199 cas conservés des vagues antérieures incluent deux tests rejoués pour les exporteurs TRS et USDC. Ils ne sont comptés qu’une fois.

| Vague | cargo test --workspace --quiet | Script dans tests/differential | Cas réussis | Cumul des rapports |
|---|---:|---|---:|---:|
| 78 | 112/112 | verify_wave78.py | 3/3 | 202/202 |
| 79 | 114/114 | verify_wave79.py | 5/5 | 207/207 |
| 80 | 122/122 | verify_wave80.py | 2/2 | 209/209 |
| 81 | 122/122 | verify_wave81.py | 2/2 | 211/211 |
| 82 | 124/124 | verify_wave82.py | 1/1 | 212/212 |

Chaque ligne correspond à un cycle réussi, code 0 pour Cargo, le script de la vague et `python tools/aether_mapper.py`. Le contrôle final a rejoué les scripts 74 et 75 (1/1 chacun), puis 78 à 82, soit 15 cas sur 15. Il reste 197 cas historiques non rejoués. La commande `cargo run --bin aether --quiet -- demo` a réussi, sans lancer les démos 2 et 3. Le script `python tools/audit_operators.py` produit [l’inventaire statique](../mapping/wave82_operator_audit.json).

Pour rejouer dans PowerShell 5.1 depuis la racine du dépôt, avec les fichiers temporaires sous tests, utiliser le bloc suivant.

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
$env:PYTHONDONTWRITEBYTECODE = '1'
$env:PYTHONUTF8 = '1'
$env:TMP = "$PWD\tests"
$env:TEMP = $env:TMP
cargo test --workspace --quiet
if ($LASTEXITCODE) { throw 'Cargo' }
foreach ($wave in 74,75,78,79,80,81,82) {
    python "tests/differential/verify_wave$wave.py"
    if ($LASTEXITCODE) { throw "Vague $wave" }
}
python tools/aether_mapper.py
if ($LASTEXITCODE) { throw 'Mapper' }
python tools/audit_operators.py
if ($LASTEXITCODE) { throw 'Inventaire' }
```

## Étendue des vérifications

- **V78** — Huit sommets référencés par les faces, écarts de volume et de surface nuls. Le groupe et le reroutage déplacent un sommet de 42,5 unités sur deux axes.
- **V79** — LZ4 à correspondances, scène USDC avec translation intégrée aux points. Le fichier de la vague 75 passe de 5 368 à 4 984 octets. FBX anime un LimbNode à 24 i/s aux images 1, 13 et 25. EXR lit 608 pixels RGBA half ZIP sans écart, sur deux blocs dont le dernier est partiel. Le fichier de référence est régénéré par save_render. Ogawa reprend le schéma statique, les noms et les transformations du gabarit ref_multi_uv_522.abc. Les échantillons de positions, indices, bornes locales, UV et normales sont réécrits. Les empreintes de l’archive et les bornes globales ne sont pas recalculées. VDB écrit des feuilles de coordonnées 0 à 511 dans un seul nœud supérieur, sans compression. Chaque essai emploie un chemin temporaire unique et le maillage obtenu a 772 sommets et 768 faces.
- **V80** — Simulation semi-implicite, vitesse portée par l’attribut velocity. Repeat applique échelle et décalage. Foreach traite les points. Les zones ne rejouent pas un sous-graphe arbitraire. Les splines sont ouvertes et uniques, le déplacement de surface utilise le sommet le plus proche de la racine, l’interpolation mélange deux guides de même taille. Le différentiel couvre Bézier et Repeat. Les autres cas ont des tests Rust. Dessin GpDrawing sur une image, douceur du contour et mode de profondeur conservés en métadonnées. Data accepte le texte ou les octets, jusqu’à 16 Mio, pour OBJ, PLY ASCII, STL binaire ou ASCII et CSV numérique avec x,y,z.
- **V81** — [Audit des onze fonctionnalités](AUDIT_WAVE81.md). Seule la propagation sélective des transformations passe à PARITY_VERIFIED.
- **V82** — text.new, insert, jump, select_line, select_all, duplicate_line et delete. Les blocs sont propres à la session, limités à 32 blocs de 1 Mio chacun. Le paramètre buffer désigne le bloc, par défaut le dernier créé. Les positions retournées comptent les caractères Unicode. Le test différentiel compare le contenu après neuf opérations. Il ne valide pas toute l’interface de l’éditeur. Aucun accès aux fichiers, au presse-papiers ou à un interpréteur dans ces sept opérateurs.

Le taux de routage ne mesure pas l’équivalence de comportement. Les 383 routes non déclarées par operator.describe nécessitent une revue avant exposition. Les entrées historiques de plusieurs modules n’enregistrent parfois qu’une modification.
