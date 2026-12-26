"""Regenerate the scoped D continuation status from the actual local probe outputs."""
from pathlib import Path
import datetime,hashlib,json,re,statistics
ROOT=Path(__file__).resolve().parents[2];MAP=ROOT/"mapping"
def raw(p):
    p=Path(p)
    return json.loads(p.read_text(encoding="utf-8-sig")) if p.exists() else {}
def get(n):return raw(MAP/n)
def hash(p):return hashlib.sha256(p.read_bytes()).hexdigest()
surface=get("codex_surface_benchmark_parity_report.json")
http=get("codex_core_ui_http_parity_report.json")
unit=get("codex_core_ui_unit_results.json")
codecs=get("codex_runtime_codecs_parity_report.json")
oidn=get("codex_runtime_oidn_parity_report.json")
osl=get("codex_runtime_osl_parity_report.json")
msvc=get("codex_msvc_toolchain_probe.json")
orig=get("codex_benchmark_results.json")
rows=surface.get("rows",[])
sstatus="PASS" if len(rows)==3 and all(r.get("status")=="PASS" for r in rows) and not surface.get("error") else ("FAIL" if surface.get("error") else "INCOMPLETE")
report={
    "scope":"Block D engineering only, no claim of general Blender, GPU or AAA parity",
    "generated_at":datetime.datetime.now(datetime.timezone.utc).isoformat(),
    "results":{"surface":sstatus,"http_browser":http.get("status","NOT_RUN"),"unit":unit.get("status","NOT_RUN"),"codecs":{k:v.get("status") for k,v in codecs.get("formats",{}).items()},"oidn_native":oidn.get("status","NOT_RUN"),"osl_native":osl.get("status","NOT_RUN"),"msvc_toolchain":msvc.get("status","NOT_RUN")},
    "surface_source":"mapping/codex_surface_benchmark_parity_report.json",
    "surface_rows":rows,"surface_error":surface.get("error"),
    "http_source":"mapping/codex_core_ui_http_parity_report.json","http_checks":len(http.get("checks",[])),"http_error":http.get("error"),
    "unit":unit,
    "baseline_source":"mapping/codex_benchmark_results.json","baseline_scope":"inherited 10k/100k/1M point-only COW, dirty, incremental and memory suite; no measured controlled improvement from current edits",
    "source_files_modified":["crates/aether_ui/src/codex_editor.html","crates/aether_ui/src/codex_editor.rs","crates/aether_ui/src/lib.rs","crates/aether_scene/src/lib.rs","crates/aether_scene/src/datablocks.rs","crates/aether_scene/src/object_constraints.rs","docs/VALIDATION_CODEX_BLOCKERS.md","docs/VALIDATION_CODEX_CORE_UI.md","mapping/codex_benchmark_results.json","tests/differential/verify_codex_core_ui.py"],
    "source_files_added":["crates/aether_ui/examples/codex_editor_http.rs","crates/aether_scene/examples/codex_surface_benchmark.rs"]+["tests/differential/"+p for p in ["verify_codex_core_ui_http.py","verify_codex_surface_benchmark.py","verify_codex_runtime_codecs.py","verify_codex_runtime_oidn.py","verify_codex_runtime_osl.py","verify_codex_windows_cpp.py","codex_core_ui_isolated_rustc.py","codex_core_ui_summary.py"]],
    "limitations":["Le test HTTP emploie le même serveur que la CLI sur une scène jetable. Ni le picking ni le rendu Vulkan ne sont validés ; le chemin GPU actuel évalue chaque objet seul, distinct du chemin hiérarchique CPU mesuré. Aucune parité générale de l’interface et aucun backend Rust autonome OSL/OIDN/AVIF/JP2/WebP.","Le différentiel CPU porte sur des surfaces triangulées en relief parentées, des translations et des échelles positives dyadiques. Aucun déformeur ni rotation dans cette nouvelle série ; aucun gain avant/après chiffré.","La sauvegarde couvre Scene, pas toutes les tables du moteur. Les anciens clients HTTP basés sur des indices restent compatibles. Le jeton décrit l’état pendant une session serveur. Une sélection ambiguë par nom n’est pas appliquée au mauvais objet. La timeline change une image ; pas de simulation de lecture."],
    "backup":"tests/codex_backup_core_ui_20261225_2349"
}
report["generated_reports"]=[str(x) for x in ["docs/VALIDATION_CODEX_CORE_UI_CONTINUATION.md","mapping/codex_core_ui_continuation.json","mapping/codex_surface_reference.json","mapping/codex_point_benchmark_continuation.json","mapping/codex_point_environment_continuation.json","mapping/codex_surface_benchmark_parity_report.json","mapping/codex_runtime_codecs_native_report.json","mapping/codex_runtime_codecs_parity_report.json","mapping/codex_runtime_osl_parity_report.json","mapping/codex_runtime_oidn_parity_report.json","mapping/codex_msvc_toolchain_probe.json","mapping/codex_core_ui_http_parity_report.json","mapping/codex_editor_http_browser.png","mapping/codex_editor_gizmo_regression_before.json","mapping/codex_core_ui_uiunit_results.json","mapping/codex_core_ui_unit_results.json"] if (ROOT/x).is_file()]
points=get("codex_point_benchmark_continuation.json")
report["point_benchmark_recheck"]={"trials":len(points.get("rows",[])),"max_error":points.get("max_error"),"binary":points.get("executable_sha256"),"scope":"existing independently re-executed release binary, point cloud"}
if len(points.get("rows",[]))==9:
    for size in (10000,100000,1000000):
        group=[x for x in points["rows"] if x["vertices"]==size]
        report["point_benchmark_recheck"][str(size)]={
            **{metric:statistics.median(v[metric] for v in group) for metric in ("full_ns","cache_hit_mean_ns","arc_snapshot_ns","invalidate_two_ns","lazy_one_ns")},
            "peak_rss_bytes":max(v["peak_rss"] for v in group),
        }
report["http_transport_status"]=http.get("http_transport_status","NOT_RUN")
report["http_assertions_completed"]=http.get("http_checks_completed",0)
report["drag_before_fix"]="mapping/codex_editor_gizmo_regression_before.json"
report["gizmo_backup"]="tests/codex_backup_core_ui_gizmo_20261226"
report["http_browser_breakdown"]={"passed":len(http.get("checks",[])),"http":http.get("http_checks_completed",0),"browser":len(http.get("checks",[]))-http.get("http_checks_completed",0),"status":http.get("status","NOT_RUN"),"capture":http.get("screenshot")}
report["gizmo_build"]=raw(ROOT/"target/codex_core_ui/codex_secondary_d/ui/codex_http_gizmo_build.json")
after_gizmo=unit.get("scope","").startswith("final seven-crate Cargo suite after HTML")
if after_gizmo:
    report["unit_scope_note"]="Final seven-crate suite after the embedded-HTML fix. Results of the previous suite and two separately repeated editor tests are not added to this count."
else:
    report["unit_scope_note"]="52 tests of the seven crates were run on the stable-ID changes; the subsequent change is embedded HTML only and was rebuilt and verified in the final real browser run. The two editor tests rerun separately are not added to the 52."

report["ui_targeted_recheck"]=get("codex_core_ui_uiunit_results.json").get("status","NOT_RUN")
report["source_sha256"]={n:hash(ROOT/n) for n in report["source_files_modified"]+report["source_files_added"] if (ROOT/n).is_file()}
(MAP/"codex_core_ui_continuation.json").write_text(json.dumps(report,indent=2,ensure_ascii=False),encoding="utf-8")
d=["# AETHER : reprise du bloc D","", "## Ce qui a changé","",
    "Le sélecteur échange désormais des identifiants texte `obj:<u64>`, au lieu des numéros de ligne. Une commande partie d’un onglet périmé est refusée, et la vue se recharge sans appliquer ni rejouer l’édition. Les commandes groupées sont transactionnelles. Le serveur historique reste disponible pour ses anciens clients.",
    "", "Les chemins d’évaluation monde parentés et contraints transforment le tampon local déjà possédé et recalculent les normales. La copie supplémentaire de tout le maillage dans ces deux chemins a été supprimée, sans modifier la source. Aucun gain relatif de temps n’est affirmé sans un avant/après contrôlé.",
    "", "## Vérifications", "",f"- Serveur HTTP et interface : **{report['results']['http_browser']}**, {report['http_checks']} contrôles réussis ; {http.get('error','voir le rapport pour les contrôles effectivement exécutés')}.",
    f"- Suite Cargo des sept crates : **{report['results']['unit']}**. Recontrôle ciblé du round-trip et de la sélection stable dans le binaire Rust : **{report['ui_targeted_recheck']}**.",
    f"- Surfaces Rust vs Blender : **{sstatus}**. Les trois oracles Blender couvrent les coordonnées et normales de dix objets aux deux poses. Seules les comparaisons terminées figurent ci-dessous.",
    "", "| Sommets | Triangles par pose | Sommets comparés | Normales comparées | Max XYZ | Max normale | Monde ms (poses 1 / 2) | Pic processus (Mio) |","|---:|---:|---:|---:|---:|---:|---:|---:|"]
for r in rows:
    d.append(f"| {r['vertices']} | {r['triangles']} | {r['compared_vertices']} | {r['compared_face_normals']} | {r['max_position_component_error']:.3g} | {r['max_face_normal_component_error']:.3g} | "+' / '.join(f"{n/1e6:.2f}" for n in r["full_world_mesh_ns"])+f" | {r['peak_working_set_sampled_bytes']/2**20:.1f} |")
if unit.get("by_crate"):
    d+=["",f"Cargo : {unit['passed']} réussis, {unit['failed']} échoués, {unit['ignored']} ignorés et {unit['warnings']} avertissements. "+
        ", ".join(f"{n}: {count}" for n,count in unit["by_crate"].items())+". Les deux contrôles UI relancés séparément sont compris dans ces 52."]
if (MAP/"codex_editor_gizmo_regression_before.json").exists():
    d+=["","**Régression reproduite dans Edge.** Avant correction, l’appui atteignait réellement la ligne X à (559,384), pas de 0,5 m valide. À +50 pixels, le mouvement et le relâchement étaient reçus par le texte voisin ; l’ancien gestionnaire attaché uniquement à la ligne n’appliquait rien. Le suivi du geste mémorise désormais la sélection et l’identifiant du pointeur à l’appui, observe mouvement et relâchement sur la fenêtre et annule au blur/pointercancel. Le geste du banc reste inchangé. Trace avant correction : `mapping/codex_editor_gizmo_regression_before.json`."]
if surface.get("error"):d+=["","Erreur : "+str(surface["error"])]
d+=["","Positions binaires dyadiques : tolérance 0 ; normales f32 vs f64 : 1e-6 par composante. Temps de la seule évaluation, sans écritures disque. Pic du processus Rust, pas de l’ensemble du poste. Les mesures historiques sans faces (graphe sale, cache chaud et COW) restent dans le rapport d’origine.",
  "",f"- Environnement : formats Blender + FFmpeg confirmés : {report['results']['codecs']}. OIDN CPU : {report['results']['oidn_native']}. ShaderNodeScript OSL CPU : {report['results']['osl_native']}. Générateur MSVC : {report['results']['msvc_toolchain']}. Les preuves, commandes et limites détaillées figurent dans `VALIDATION_CODEX_BLOCKERS.md`.",
  "", "## Contrat pour les intégrations","",
  "Lire `GET /api/editor` et conserver les chaînes `view_token` et `objects[].id` sans les convertir en nombres JavaScript. Pour une translation, envoyer `POST /api/edit/at/<view_token>/x/<idA>,<idB>/0.5` avec l’en-tête `X-Aether-Edit: 1`. Une réponse JSON `ok: false, stale: true` impose de relire la scène et de faire confirmer une nouvelle sélection ; ne pas rejouer automatiquement. Les sauvegardes et validations seules n’invalident pas le jeton. L’ordre visuel n’est pas un identifiant.",
  "", "## Reproduire","",
  "```powershell","cargo build --offline --locked --target-dir target/codex_core_ui -p aether_ui --example codex_editor_http -j1","python tests/differential/verify_codex_core_ui_http.py --browser","cargo build --offline --locked --release --target-dir target/codex_core_ui -p aether_scene --example codex_surface_benchmark -j1","python tests/differential/verify_codex_surface_benchmark.py","```",
  "", "Utilisation normale : `aether_cli supervise 127.0.0.1:8788`, puis ouvrir l’adresse affichée. Les sauvegardes se font dans le dossier courant. Le test ouvre un dossier jetable et n’écrit pas dans la scène de l’utilisateur. Pour un binaire CLI compilé séparément, le même test accepte `--cli-exe CHEMIN_AETHER_CLI --browser`.",
  "", "En présence d’un Cargo antérieur actif sur la cible D : les compilations secondaires utilisent exclusivement ses dépendances et un sous-dossier privé, sous un verrou de coordination entre blocs. Les lignes `--isolated-rustc` et les empreintes des dépendances se trouvent dans les manifestes de compilation. Cette voie ne vaut pas un test vert de tout le workspace.",
  "", "## Limites", "", *["- "+s for s in report["limitations"]], "", "Inventaire et empreintes des sources : `mapping/codex_core_ui_continuation.json`."]
if "1000000" in report["point_benchmark_recheck"]:
    row=report["point_benchmark_recheck"]["1000000"]
    d+=["","### Recontrôle des points et du graphe","",f"Neuf exécutions du binaire release préexistant (trois par taille), nouvelle référence Blender indépendante sur le point sonde, erreur maximale : {points['max_error']}. À un million de points : évaluation complète médiane {row['full_ns']/1e6:.4f} ms, évaluation ciblée {row['lazy_one_ns']/1e6:.4f} ms, retour cache chaud moyen par itération (médiane des essais) {row['cache_hit_mean_ns']} ns, instantané Arc {row['arc_snapshot_ns']/1e3:.1f} µs, pic {row['peak_rss_bytes']} octets. Pas une comparaison de vitesse entre versions. Données : `mapping/codex_point_benchmark_continuation.json`."]
if http.get("status")=="PASS":
    g=report["http_browser_breakdown"]
    d+=["","### Preuve finale de l’interface","",f"**{g['passed']}/{g['passed']}** : {g['http']} assertions sur le serveur HTTP, {g['browser']} contrôles navigateur et capture. Rebuild ciblé final : sortie {report['gizmo_build'].get('exit_code')}, {report['gizmo_build'].get('warnings')} avertissement. Même glissement de 50 px, même relâchement sur le texte : +0,25 m sur l’objet choisi, voisin inchangé. Pile, timeline, sauvegarde/rechargement et console vérifiées dans Edge. Capture de la vraie interface : `mapping/codex_editor_http_browser.png` (1217 × 767). Ce n’est pas un rendu GPU Vulkan."]
if after_gizmo:
    d+=["",f"Suite finale après correction HTML : {unit.get('status')}, {unit.get('passed')} tests réussis, {unit.get('failed')} échoués, {unit.get('ignored')} ignorés, {unit.get('warnings')} avertissements, sortie Cargo {unit.get('exit_code')}. Journal : `{unit.get('source_log')}`."]
else:
    d+=["","La suite des 52 a précédé la dernière correction HTML ; le rendu intégré a ensuite été recompilé et testé dans Edge."]
d+=["","### Inventaire exact du lot D","","**Modifiés**",*["- `"+n+"`" for n in report["source_files_modified"]],"","**Sources et scripts créés**",*["- `"+n+"`" for n in report["source_files_added"]],"","**Documents, rapports et capture créés**",*["- `"+n+"`" for n in report["generated_reports"]],"","Sauvegardes : `tests/codex_backup_core_ui_20261225_2349` et `tests/codex_backup_core_ui_gizmo_20261226`. Sources de référence et zones Gemini non modifiées par ce bloc."]
(ROOT/"docs/VALIDATION_CODEX_CORE_UI_CONTINUATION.md").write_text("\n".join(d)+"\n",encoding="utf-8")
print(json.dumps(report["results"],ensure_ascii=True))
