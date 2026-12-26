# AETHER hybride — validation finale du 26 décembre 2026

## Résultat

- Blender officiel 5.2.2 LTS, source verrouillée `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`.
- **651 tests Rust réussis, 0 échec, 0 ignoré** sur 104 binaires de test (`cargo test --workspace --lib --tests --bins --locked --offline -j1`), retour 0. Démo native 18 étapes réussie.
- 36 requêtes internes de perception documentées, via MCP local STDIO et HTTP loopback. Réparations bornées et séparées des lectures.
- Extension 1.0.8 installée et activée dans un profil Blender isolé, redémarrage, opérateurs du pont et lecture/authentification testés. Aucun changement de l’installation officielle ni du profil Blender habituel ou des scènes utilisateur.

## Quelques preuves concrètes (scènes synthétiques, Blender réel)

| Domaine | Résultat mesuré |
|---|---|
| Géométrie | Sommet unique déplacé, sept autres préservés, nouvelle copie relue ; masque rendu 5 184→5 602 pixels. |
| Occlusion | Masque Cycles réel 5 184→3 888 pixels ; 1 296 pixels cachés par un obstacle. |
| Relief shader | Position inchangée sur le plan, angle normale shader/géométrique 0→8,57° au pixel central après bump. |
| Face | Pixel central du cube lié au candidat face 3, sommets [4,5,1,0] ; distance ~8,43e-8 unités monde. |
| Cheveux/cils | Pixel→brin 1→correction de ses trois points uniquement→copie→rendu relu ; autre brin préservé. Ambiguïté détectée sur brins coïncidents. |
| Texture float | Un pixel corrigé, trois préservés, tampon complet et métadonnées identiques après empaquetage et réouverture. |
| Shader réel | Roughness procédurale 0,616816 et 0,488083 à deux pixels ; autre matériau 0,75→0,40 après correction et réouverture ; premier matériau inchangé. |
| Animation/particules | Requêtes de géométrie évaluée par frame/restauration, anomalies de déformation, positions/vitesses/instances et paramètres d’émetteur bornés, tests réels. |

## Ce que cela signifie

L’agent dispose de données exploitables en complément de l’image, peut localiser une anomalie, agir uniquement sur une cible autorisée, vérifier le résultat et conserver une copie. Les candidats face/brin ne sont pas des passes ID universelles, la sémantique artistique n’est pas automatiquement résolue, et il faut valider sur un actif réel. L’ancien inventaire du moteur Rust reste 160/200 `PARITY_VERIFIED`, 40 `TESTED` : l’utilisation du moteur officiel ne constitue pas un portage natif à 100 %.

## Démarrer

- [`AETHER_DEMARRAGE_FR.md`](AETHER_DEMARRAGE_FR.md) : guide utilisateur.
- [`AETHER_MCP_LAUNCH.json`](AETHER_MCP_LAUNCH.json) : chemin de l’exécutable et protocole.
- [`AETHER_AGENT_WORKFLOW.md`](AETHER_AGENT_WORKFLOW.md), [`AETHER_HYBRID_PERCEPTION.md`](AETHER_HYBRID_PERCEPTION.md) : détail et limites.
- `target/mistral_supervisor/AETHER_HYBRID_RELEASE_MANIFEST_1_0_8.json` : preuves, fichiers et empreintes SHA256.

Étape utilisateur : activer volontairement le pont lecture seule dans son Blender habituel, puis essayer sur une copie d’un actif de production. Les tests de timer GUI automatique ne sont pas remplacés par les essais headless avec pompage manuel.

## Validation ultérieure dans le profil habituel

Le 26 décembre, le pont 1.0.8 a été installé et activé dans le profil Blender normal. Le client Rust a capturé huit sommets d’un cube via MCP et le timer GUI automatique ; token invalide et tentative de correction rejetés, signature de géométrie identique, fichier original inchangé. Le pont local en lecture seule a été laissé actif. Cette preuve ne porte pas sur un actif de production.

[Régressions reproductibles](../tests/hybrid/README.md) ; l’archive de l’extension peut être reconstruite avec `python tools/package_aether_extension.py`.
