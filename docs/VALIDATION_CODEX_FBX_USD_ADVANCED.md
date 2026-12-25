# FBX et UsdSkel : campagne différentielle avancée

**R2 : 77/77 mesures sur le corpus décrit et 5/5 tests Rust ciblés. Cela ne constitue pas une parité globale.**

## Reproduire sur la machine de référence

Depuis la racine AETHER avec le bootstrap PowerShell du brief :

~~~powershell
cargo test --target-dir target/codex_fbx_usd -j 2 -p aether_io --test codex_rigs
python tests/differential/verify_codex_fbx_usd_advanced.py
~~~

La sonde utilise le binaire Rust natif compilé dans la cible ci-dessus, des fichiers interchange réels et une instance d'usine de Blender. Les données temporaires sont confinées sous tests/ puis nettoyées. Un échec ou une différence de taille n'est pas assimilé à un écart nul. Les nombres et tableaux complets sont enregistrés dans mapping/codex_fbx_usd_advanced_parity_report.json après exécution. Le temps par métrique correspond au coût de l'import + évaluation de sa fixture (il ne faut pas sommer les métriques d'une même fixture).

## Chemins exercés

- L'export USDA avancé accepte une pose de repos TRS locale, calcule les matrices de bind mondiales, transpose seulement pour la représentation USD et écrit les translations, les quaternions, les échelles et les poids morphologiques aux temps demandés. La déformation native de contrôle applique les morphs relatifs avant la peau linéaire et normalise les influences positives.
- Cas USD : 2 os, arborescence 5 os, chaîne 10 os. Import de vraies scènes avec deux clés relatives et deux matériaux ; comparaison des poses au repos et aux images 1, 4 et 9 ainsi que des sommets évalués dans l'espace du squelette. Les cas 5 et 10 ont quatre influences par sommet.
- FBX : lecture des pivots et décalages de rotation/échelle, prérotation et postrotation inversée, transformation géométrique séparée (non héritée), six ordres d'Euler, matrices dans l'espace source puis conversion des axes et unités. La transformation observée est reconstruite à partir de quatre points affinement indépendants réellement importés, pas de propriétés supposées présentes.
- Les courbes FBX gardent les identités stack et layer. L'échantillonnage aux ticks entiers distingue clé exacte, interpolation constante, constante-suivante et linéaire. Les tangentes non prises en charge ne sont pas remplacées silencieusement par une droite. Les images 2 et 6 non-clés du rig exporté sont comparées en plus de ses clés. Les UV avec couture, indices de faces/matériaux, couleurs et normales de coins sont exercés sur le binaire.
- USDC : bindings de meshes distincts avec héritage, compression des poids de joints (entiers ou table/index) et composition d'une référence externe au rig avec résolveur borné à l'actif fourni. La comparaison de la composition porte sur les types de prims, pas sur l'ensemble des opinions composées.

## Références et limites

Source locale Blender v5.2.2 : extern/ufbx/ufbx.c (transformation locale/géométrique, attributs de clés et matrices des clusters), source/blender/io/fbx (axes cible, unités et import), source/blender/io/usd/intern/usd_skel_convert.cc (rest/bind, animation et poids). Représentations USDC : [OpenUSD, Sdf_CrateFile](https://github.com/PixarAnimationStudios/OpenUSD/blob/release/pxr/usd/sdf/crateFile.cpp).

Ne pas extrapoler à toutes les combinaisons d'héritage non uniforme FBX, au mélange de couches, à toutes les tangentes cubic/weighted, à toute combinaison de cibles morphologiques animées FBX, au transfert de shaders, au dual quaternion, aux morphs in-between ni à une composition USD ou à un import animé de rigs depuis tous les USDC. Les deux voies d'import FBX (API historique os et nouvelle lecture de modèles) ont des périmètres différents ; la seconde ne prétend pas résoudre les contraintes. Les captures n'ont pas servi à ajuster une tolérance.

## Première mesure (R1, avant corrections)

Blender 5.2.2 LTS d13f752e3b9c a ouvert les fichiers générés : 51 comparaisons conformes sur 59, **8 écarts**. Les trois rigs USDA passent sur les matrices et sommets : respectivement moins de 1,43e-6 et 1,29e-6 au pire. Les six ordres FBX, la comparaison des clips aux images 2/6, les poids animés des deux morphs FBX, les deux tableaux d'UV, ainsi que l'association des 128 influences de chacun des deux meshes aux bons squelettes USDC sont mesurés.

Valeurs de départ conservées, avec les mêmes seuils :
- FBX .colors : 0,28413947. L'importeur FBX de Blender par défaut convertit une couleur sRGB byte en valeur linéaire RNA. Le canal alpha reste linéaire ; les couleurs USD restent linéaires flottantes.
- FBX .import_clip_vertices : 0,74263553. Le writer utilisait une identité comme Transform pour tous les clusters, y compris les bones décalés. La pose globale TransformLink n'est pas la matrice mesh-vers-bone. Cette anomalie affectait le skinning réimporté par Rust alors même que la scène ouvrait et que Blender évaluait correctement sa propre armature.
- Quatre mesures de normales de coin : 5,8412552e-5. Les valeurs d'archive libres ne sont pas directement les normales stockées par Blender. Sur les faces plates, Blender encode le vecteur dans une base de coin en deux entiers signés de 16 bits, puis le décode. La comparaison après correction utilise cette représentation évaluée ; les données originales sont gardées dans le mesh natif. Aucun accroissement de la tolérance 3e-5.
- Héritage FBX RrSs : 0,88225968 ; Rrs : 0,40710362. L'évaluation du graphe FBX et celle de sa projection en objets Blender sont deux opérations différentes. Pour un objet enfant non-bone, Blender compose le node_to_parent avec le parentage objet conventionnel, quelle que soit la convention de scale du fichier. La voie d'évaluation source reste accessible séparément.

## Dernière exécution native et Blender

Oracle : Blender 5.2.2 LTS, build d13f752e3b9c. Date UTC : 2026-12-25T01:29:38.837791+00:00. 77/77 mesures différentielles distinctes réussies (41 exactes, 36 numériques), 0 échouées. Seuils inchangés : 3e-5 pour les composantes géométriques, 1e-7 pour les poids statiques, égalité pour les identités/bindings. Les résultats R1 ne sont pas cumulés dans ce dénominateur.

| Cas R1 divergent | Avant | Dernière mesure | Statut |
|---|---:|---:|---|
| fbx2.colors | 0.284139469 | 1.1920929e-07 | NUMERICAL_MATCH |
| fbx2.import_clip_vertices | 0.742635526 | 1.18803494e-05 | NUMERICAL_MATCH |
| fbx2.normals | 5.84125519e-05 | 0 | EXACT_MATCH |
| order0_RrSs.mesh_world_matrix | 0.882259683 | 1.58610908e-07 | NUMERICAL_MATCH |
| order2_Rrs.mesh_world_matrix | 0.407103617 | 2.03737123e-07 | NUMERICAL_MATCH |
| usd10.normals | 5.84125519e-05 | 0 | EXACT_MATCH |
| usd2.normals | 5.84125519e-05 | 0 | EXACT_MATCH |
| usd5.normals | 5.84125519e-05 | 0 | EXACT_MATCH |

Au-delà des jeux 2, 5 et 10 : chaîne de sept articulations avec rotations autour de trois axes alternés et produits non commutatifs. Une scène Blender crée de vraies actions Blue/Gold, les exporte dans deux stacks FBX séparées et les réimporte ; ce scénario ne prouve pas le mélange de plusieurs layers. Une archive USDC issue de Pixar USD est relue par Rust : joints, blendShapes, TRS et poids à 1, 2,5, 4, 7 et 9, en incluant les quaternions interpolés, les vecteurs float et les scales half. La voie de lecture ne lance pas Blender ; celui-ci est uniquement l’oracle.

Plus grand écart accepté toutes métriques : 1.41018686e-05 (fbx2.clip_matrices).

Micro-mesure LBS Rust non optimisé, 32 joints × 8192 sommets × 4 influences : médiane 9.379 ms, min 8.311 ms, max 12.531 ms sur 7 évaluations. Cette mesure locale n’est ni un benchmark release, ni une comparaison de débit avec Blender.

Ce corpus ne certifie pas les tangentes FBX pondérées/cubiques, le mélange des layers, le transfert des shaders, tous les modes de skin, les morphs in-between, les normales de fans lisses, les binds FBX arbitrairement orientés à l’export, ni une résolution USD générale. Les coordonnées de sommets sont comparées en espace armature, les paramètres d’animation USDC en espace local de chaque joint. fbx_import::models::world conserve la sémantique du fichier ; blender_object_world vise spécifiquement la projection objet importée par Blender.

### Commandes et identité des binaires R2

- `cargo build -j 2 --target-dir target/codex_fbx_usd -p aether_io --example codex_rigs` : code 0, 53,51 s. SHA-256 de l’exécutable mesuré : `61cc6e5eeb0d86c0a5877866ae90bb1662b43e5a6c11b9a2f1273453d53d85e0`.
- `cargo test --profile dev -j 2 --target-dir target/codex_fbx_usd -p aether_io --test codex_rigs` : code 0, **5 réussis, 0 échoué, 0 ignoré**. Tests distincts : skinning et pivot avec poids non normalisés ; bind singulier/influence inconnue ; rotation invalide/canaux morphologiques absents ; format invalide ; interpolation FBX et rejet des tangentes non prises en charge.
- `python tests/differential/verify_codex_fbx_usd_advanced.py --no-build` : code 0, 4,953 s dans cette exécution. Cette option sert uniquement à utiliser l’exemple fraîchement compilé ; ne pas la choisir après modification des sources sans reconstruire.
- 3 944 scalaires numériques de référence au total, en plus des identités et relations textuelles. Il s’agit de **mesures** sur plusieurs sorties d’une même scène, pas de 77 scènes indépendantes.
- La mesure moitié-précision a été confrontée séparément au Pixar USD livré avec Blender : à t=7 entre les images 4 et 9, les deux termes pondérés doivent être convertis individuellement en demi-précision avant leur somme. Sur une expérience distincte de 768 composantes (graine 741), un unique arrondi final diffère pour 280 composantes. Cette exploration n’est pas comptée comme un test différentiel natif supplémentaire.

### Prochaine contre-épreuve FBX : fichier produit dans Blender

La sonde ci-dessous est préservée **en dehors** des 77 mesures : Blender a bien créé/exporté/réimporté le rig et mesuré une dérive maximale de 2,980232238769531e-7 sur les sommets, mais aucune comparaison Rust n’a encore été annoncée pour ce fichier. Trois connexions sont demandées dans la source ; après FBX, Blender garde J2/J4 connectés et restitue J1 non connecté. Ne pas annoncer une identité générale des indicateurs de connexion. Comparer les sommets en espace monde contre le fichier réimporté, puis étendre aux matrices de bind orientées. L’import FBX de Blender ajoute par défaut une image aux temps du fichier (`source/blender/io/fbx/importer/fbx_import_anim.cc`) ; pour cet export de scène (non all-actions), les images 1,2,4,6,9 de départ correspondent aux images 2,3,5,7,10 réimportées. Sans décaler la lecture, la fausse erreur atteint 0,1748259.

Exécuter le script via Blender en mode background, factory-startup, threads 1, python-exit-code 7 ; dernier argument : un dossier temporaire **vide** sous tests. Le script écrit simplement foreign.fbx et foreign.json dans ce dossier.

<details><summary>Oracle Blender reproductible pour la prochaine passe (pas une preuve Rust)</summary>

~~~python
from mathutils import Quaternion
from pathlib import Path
import math,sys,bpy,json
assert bpy.app.version[:3]==(5,2,2) and bpy.app.build_hash.startswith(b'd13f752e3b9c')
D=Path(sys.argv[-1]);bpy.ops.wm.read_factory_settings(use_empty=True)
sc=bpy.context.scene; sc.frame_start=1;sc.frame_end=9
ad=bpy.data.armatures.new("ImportedSkel"); arm=bpy.data.objects.new("RigFromBlender",ad)
bpy.context.collection.objects.link(arm);bpy.context.view_layer.objects.active=arm
arm.select_set(True);bpy.ops.object.mode_set(mode='EDIT')
desc=[(-1,(.2,.1,.05),(.48,.8,.42),.21,False),(0,(.48,.8,.42),(.7,1.3,.77),-.31,True),(1,(.7,1.3,.77),(1.2,1.9,.8),.07,True),(0,(-.2,.61,.41),(-.49,1.1,.83),-.38,False),(3,(-.49,1.1,.83),(-.62,1.4,1.3),.19,True)]
for i,(parent,head,tail,roll,connected) in enumerate(desc):
 b=ad.edit_bones.new('J%d'%i);b.head=head;b.tail=tail;b.roll=roll
 if parent>=0: b.parent=ad.edit_bones['J%d'%parent];b.use_connect=connected
bpy.ops.object.mode_set(mode='OBJECT')
me=bpy.data.meshes.new("ForeignGeo");me.from_pydata([(.1,.2,.4),(.85,.3,.2),(-.3,1,.6),(.2,1.15,.85)],[],[(0,1,2),(0,2,3)])
ob=bpy.data.objects.new("ForeignMesh",me);bpy.context.collection.objects.link(ob)
ob.parent=arm
for j in range(5):
 vg=ob.vertex_groups.new(name="J%d"%j)
 for i in range(4):
  if j!=(i+2)%5:vg.add([i],((j+i)%5+1)/sum((l+i)%5+1 for l in range(5) if l!=(i+2)%5),'REPLACE')
m=ob.modifiers.new('Skin','ARMATURE');m.object=arm
for f,x in ((1,0.),(4,.3),(9,.66)):
 sc.frame_set(f)
 for j,b in enumerate(arm.pose.bones):
  b.rotation_mode='QUATERNION'
  b.rotation_quaternion=Quaternion((j+1,2-j,0.75),x*(j+1)*.4)
  if not b.bone.use_connect: b.location=(x*.1,-x*.2,x*.07)
  b.scale=(1+x/8,1-x*.08,1+x*.03) if j==0 else (1,1,1)
  for p in ['rotation_quaternion','location','scale']:b.keyframe_insert(data_path=p,frame=f)
sc.frame_set(1)
def samples(ob,offset=0):
 out=[]
 for f in [1,2,4,6,9]:
  sc.frame_set(f+offset);dg=bpy.context.evaluated_depsgraph_get();o=ob.evaluated_get(dg)
  out.append([list(o.matrix_world@v.co) for v in o.data.vertices])
 return out
before=samples(ob)
sc.frame_set(1)
assert bpy.ops.export_scene.fbx(filepath=str(D/'foreign.fbx'),object_types={'ARMATURE','MESH'},bake_anim=True,bake_anim_use_all_actions=False,bake_anim_use_nla_strips=False,bake_anim_simplify_factor=0.,axis_forward='-Y',axis_up='Z',apply_unit_scale=True,add_leaf_bones=False)=={'FINISHED'}
bpy.ops.wm.read_factory_settings(use_empty=True);sc=bpy.context.scene
assert bpy.ops.wm.fbx_import(filepath=str(D/'foreign.fbx'))=={'FINISHED'}
ob=next(o for o in sc.objects if o.type=='MESH')
after=samples(ob,1)
print("ROUNDTRIP_SOURCE_DRIFT",max(abs(x-y) for a,b in zip(before,after) for v,w in zip(a,b) for x,y in zip(v,w)))
print("FIRST_POSES", [(aa[0],bb[0]) for aa,bb in zip(before,after)]);print("ACT_RANGE",[list(a.frame_range) for a in bpy.data.actions]);print("ACTIONS_REIMPORTED",[a.name for a in bpy.data.actions]); print("BONES_REIMPORTED", [(b.name,b.use_connect) for b in next(o for o in sc.objects if o.type=='ARMATURE').data.bones])
(D/'foreign.json').write_text(json.dumps(after))
~~~

</details>
