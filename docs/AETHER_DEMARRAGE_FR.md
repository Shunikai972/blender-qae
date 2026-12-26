# AETHER + Blender officiel — démarrage local

AETHER ne remplace pas Blender 5.2.2 : Blender exécute la géométrie, les matériaux, les simulations et le rendu. AETHER donne à l’agent des données structurées et des opérations bornées, en complément des images. Le moteur Rust existant reste conservé. Aucune parité native de 100 % ni perfection artistique automatique n’est revendiquée.

## 1. Ouvrir le serveur MCP local

Depuis le dossier le dépôt :

```powershell
.\tools\start_aether_mcp.ps1
```

Construire au préalable avec `cargo build --locked --bin aether`. Cette commande sert le protocole MCP STDIO ; le client MCP doit la lancer et lui parler. Pour configurer un client, utiliser l’exécutable `target\debug\aether.exe`, argument `mcp-stdio`, dossier de travail = racine AETHER. Le descripteur [`AETHER_MCP_LAUNCH.json`](AETHER_MCP_LAUNCH.json) contient les chemins absolus sur ce PC. Aucun réglage client n’est modifié automatiquement.

Option HTTP locale (uniquement loopback) :

```powershell
.\tools\start_aether_mcp.ps1 -Transport http -Port 8787
```

Endpoint `http://127.0.0.1:8787/mcp`. Ne pas exposer ce serveur au réseau. STDIO est le mode à privilégier pour un client local.

## 2. Essai sur une copie sauvegardée

Les opérations ci-dessous ne modifient jamais le fichier source. Choisir un `.blend` situé dans l’espace AETHER (copie de travail) ou essayer `tests/ref_cube_522.blend`.

- Découvrir les outils et requêtes avec `blender.perception.methods`, `tools/list` (pagination).
- Capturer la scène et les éléments avec `blender.perception.capture`, en demandant `scene.list`, `mesh.page`, `mesh.qa`, `curves.page`, `material.trace`, `particles.page` et les requêtes pertinentes. Lire les paramètres exacts avec `methods`.
- Rendu réel + coordonnées : `blender.perception.render_review` avec `spec.object_name`, une vue, `target_mask:true`, `surface_pixels:[[80,60]]` pour une image 160×120. Puis examiner position, UV, normale, profondeur et les candidats face/strand. Les candidats ne constituent pas une preuve d'identité universelle.
- Pour des valeurs réelles de matériau, ajouter `shader_probes` avec le slot, le nom exact du nœud et `input_identifier`, par exemple `Roughness`. La mesure AOV est conditionnée au matériau et à l’objet réellement présents au pixel.
- Seule une session jetable `session_open` avec `allow_repair:true` autorise les corrections signées et bornées. Examiner les données avant/après, puis `session_export_copy` avec `confirm_copy:true`; le résultat est un nouveau fichier `.blend` local. Rouvrir et vérifier. Les images flottantes modifiées nécessitent un empaquetage explicite vérifié avant export.

## 3. Connexion à Blender ouvert

Archive d’extension testée : `target\aether_live_perception_1_0_8.zip`.

L’installation/activation dans le Blender habituel reste une action volontaire : dans Blender, installer l’archive depuis les préférences des extensions, ouvrir le panneau AETHER, lancer le pont **lecture seule**, copier le JSON local de connexion et le transmettre uniquement au client MCP local. Appeler `blender.perception.live_connect`, puis `live_capture`. Le token est temporaire et privé. Les corrections live nécessitent une activation explicite distincte. Aucune sauvegarde de scène n’est automatique. Les rendus et exports avancés de ce guide sont effectués dans un processus Blender jetable, pas dans la scène GUI active.

## 4. Ce qui a été réellement validé

- Blender 5.2.2 officiel, tests Rust et échanges MCP STDIO/HTTP.
- Maillages, faces/sommets, courbes/cheveux, UV, matériaux, images, particules, instances, formes animées, défauts de géométrie et comparaison avant/après.
- Rendu Cycles PNG réel, masque d’objet, données de surface au pixel, rapprochement d'une face ou d'un brin (avec limites explicites), évaluation AOV de certaines entrées shader.
- Correction ciblée puis export d’une nouvelle scène, réouverture et contrôle numérique/visuel, sans toucher au fichier original. L’archive a également été installée et activée dans un profil Blender isolé du projet, puis lue après redémarrage : pont lecture seule, opérateurs démarrage/arrêt, timer enregistré et authentification locale vérifiés en arrière-plan avec callback pompé. Le timer GUI automatique et l’activation dans le profil habituel de l’utilisateur, puis un actif de production, restent à effectuer.

Détails : [`AETHER_AGENT_WORKFLOW.md`](AETHER_AGENT_WORKFLOW.md), [`AETHER_HYBRID_PERCEPTION.md`](AETHER_HYBRID_PERCEPTION.md). Les preuves et signatures se trouvent dans le manifeste `target\mistral_supervisor\AETHER_HYBRID_RELEASE_MANIFEST_1_0_8.json`.

Voir également [les régressions reproductibles](../tests/hybrid/README.md) et [le prompt Astra](PROMPT_ASTRA_PERCEPTION.md).
