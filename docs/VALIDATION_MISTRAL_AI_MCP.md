# AETHER – vérification MCP native, exécutant Nano / supervision Astra

Nouvelle compilation locale `cargo build --locked --offline -j1 --target-dir target/mistral_supervisor/build -p aether_cli --bin aether`. Code retour 0, aucun avertissement dans le rapport. Le binaire n'est pas réutilisé d'une ancienne passe.

`verify_mistral_ai_mcp.py` : vrai protocole JSON-RPC via STDIO et HTTP loopback. 15 réponses par transport (14 appels toolbox et initialisation), 30 au total ; 2 erreurs de requêtes volontairement invalides par transport, zéro échec inattendu. Vérifie la relation `inside` avec IDs stables et preuve géométrique, l'absence de doublon après refresh et le retrait après déplacement, le langage de requête signé/exposant et les noms Unicode échappés, volume 8, dimensions 2 par axe, sélection d'exactement 4 sommets, requêtes mal formées refusées sans mutation. Test purement natif, pas une comparaison Blender.

Le diagnostic de parenté distinct `verify_mistral_parent_world_mcp.py` reproduit un défaut de plus haut niveau : le centre enfant est X=12 dans Blender et `scene.inspect`, X=2 dans `geometry.get_bounds`, et `geometry.query` sélectionne 0 au lieu de 8 sommets. L'opérateur `object.parent_set` accepte une boucle et le `scene.inspect` suivant refuse la scène pour cycle. Ce rapport reste **FAIL**, non masqué. Cause probable localisée dans les chemins MCP qui utilisent `SceneObject.evaluate_world_mesh` sans contexte parent et la branche de mise à jour brute du parent au lieu de `Scene::set_parent`. La correction doit être coordonnée avec l'agent qui modifie déjà `aether_mcp`. Aucun PASS général de parité.

## Empreintes
- `2148052158639d6ae63301be6337d80a702e8c52d4ace3e769bbc0b0b758ac92` `tests/differential/verify_mistral_ai_mcp.py`
- `272fc823d2b505a1de00a7febf925cd48228e637de062a1118197c851f118be5` `mapping/mistral_ai_mcp_parity_report.json`
- `ad45e359346495b545bc14a0fed422ec8c289784c2cf251d7e493a199eb21fcb` `tests/differential/verify_mistral_parent_world_mcp.py`
- `fa6f921335435f4d76ad223f3cda27812f852b3d1c345ac47dc873c20c446228` `mapping/mistral_parent_world_mcp_report.json`
- `2248555374cefc461d2d409bfb633030df2bc403c74aa9d87c6bc12a1573de34` binaire de test `target/mistral_supervisor/build/debug/aether.exe`
