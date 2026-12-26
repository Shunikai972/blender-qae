"""Build the W2 per-ID planning ledger from the actual R2 registry; no route mutations."""
from collections import Counter, defaultdict
from pathlib import Path
import hashlib, json
ROOT=Path(__file__).resolve().parents[1]
OUT=ROOT/"mapping/codex_w2_operators_ledger.json"
def read(path):return json.loads((ROOT/path).read_bytes())
def sha(path):return hashlib.sha256((ROOT/path).read_bytes()).hexdigest()
SELECTION={"clip","graph","mask","nla","node","sequencer","outliner","anim","view3d","paint","particle","file","info","grease_pencil"}
NETWORK=("download","install","upgrade","repo_sync","associate_blend","extension_url_drop","url_open","userpref_allow_online")
OS_ACTION=("external_edit","external_operation","editsource","path_open","quit_blender","window_close","doc_view","open_containing_blend_file","browse_containing_blend_file","jump_to_file_at_point","package_uninstall_system")
GEOMETRY=("multires","extrude","reproject","brush_stroke","brush_edit","sculpt_paint","weight_paint","vertex_paint","texture_gradient","weight_gradient","make_dupli_face","interactive_add","transform_to_mouse","transform_axis_target")
UI_ONLY=("pie","popover","menu","panel","eyedropper","splash","toolbar","gizmo","actionzone","edge_merge","region_blend","scroll","ndof","xr_","screenshot","view_drop","debug_menu","window_","console_toggle","radial_control","redraw_timer","context_modal_mouse")
MEDIA=("movie","clip","proxy","image","track","deinterlace","equalizer","sample_color","sample_line")
SELECTION_WORDS=("select","pick","channels_click","click_select","clickselect","erase_box","erase_lasso","hide_show_","mask_box","mask_lasso","mask_line","mask_polyline")
LINK=("drop","attach","detach","id_remap","liboverride","lib_relocate","lib_reload","id_linked_relocate","lib_operation","append")
SUBDOMAINS={
 "clip":"active tracking object, point/plane marker data at the clip frame and image-to-region projection",
 "graph":"active Action/FCurve, visible channels and handle coordinates in editor region",
 "anim":"active animation data, visible rows, view and selection flags",
 "mask":"active mask layer/spline, evaluated control and handle positions, selection",
 "nla":"active object/NLA stack, strip ranges/channel bounds in editor",
 "node":"active node tree with stable IDs, layout/sockets and region coordinates",
 "sequencer":"active SequenceTimeline, exact strip bounds, channel/handle visibility",
 "outliner":"active scene/view layer, expanded row tree, stable IDs and row rectangles",
 "view3d":"active view layer and mode, projection/model matrices, visible regions, hit/depth policy",
 "paint":"mesh paint mode, actual per-element visibility, face/vertex/corner selection, projection",
 "particle":"particle-edit point keys, roots/strands, projection and selection",
 "file":"workspace-confined directory and file-browser row/cell layout",
 "info":"actual report rows, filter, visible row rectangles",
 "grease_pencil":"stroke/drawing/frame/material data, point coordinates and region projection",
}
def classify(id):
 module,name=id.split(".",1)
 if name=="asset_revert":return ("ASSET_PROVENANCE","CONTEXT_REQUIRED","active writable non-local brush asset and verified restore provenance","Create an isolated fixture asset, edit a supported property, restore its bytes/data under bounded authorization, verify baseline and undo; absent/volatile context must fail.")
 if any(k in name for k in NETWORK):
  return ("CAPABILITY_NETWORK_INSTALL","CONTEXT_REQUIRED","verified local/cached manifest, consented source/target and allowed operation; never arbitrary shell execution","Implement bounded request/manifest validation and isolated mock transaction; verify real authorized transfer/install/association separately, deny network/install without authorization, record rollback.")
 if any(k in name for k in OS_ACTION):
  return ("CAPABILITY_OS","CONTEXT_REQUIRED","explicit vetted path or host action, user approval where necessary, owned isolated fixture","Test normalized allowlisted inputs, deny traversal/unexpected effects and unauthorized invocation; validate actual isolated host action only when authorized.")
 if name in ("call_asset_shelf_popover","view_curve_in_graph_editor","object_mode_pie_or_toggle"):
  return ("EDITOR_SHELL","CONTEXT_REQUIRED","native editor area/region + actual modal or mode state","Verify editor command focus, state mutation and cancel against equivalent reference interaction, not a notification log.")
 if module in SELECTION and any(k in name for k in SELECTION_WORDS):
  context=SUBDOMAINS[module]
  return ("SELECTION_GESTURE","UNTESTED",context+"; explicit gesture/selection mode and hit-test policy","Exercise bpy.ops with real region/visible fixture; compare selected element IDs, hidden/locked/visible behavior, modes, unchanged geometry, invalid context and undo/cancel.")
 if module=="node" and ("item" in name or "panel_toggle" in name):
  return ("NODE_EDIT_DATA","UNTESTED","actual node/tree stable identifier, correct item collection, active item index and socket links; coordinate A3","Inspect RNA collection and source; compare reorder/remove/create semantics, active index and attached links; invalid item must fail, undo restores initial topology.")
 if any(k in name for k in GEOMETRY):
  return ("MODE_GEOMETRY_EDIT","CONTEXT_REQUIRED","typed edit/paint/sculpt/drawing or object transform context, input path/tool parameters and relevant A1/A3 native kernel","Use real small topology/stroke fixture and pinned bpy; verify geometry/attributes and topology changes, transform/brush coords, errors and undo; coordinate GPU hit testing separately.")
 if any(k in name for k in UI_ONLY) or module in {"buttons","screen","ui","gizmogroup","view2d","paintcurve"}:
  return ("EDITOR_SHELL","CONTEXT_REQUIRED","owned real editor area/window, widget/event state and explicit input, with viewport/GPU only through Gemini interface","Drive task on isolated real editor state and compare resulting layout/focus/selection; test cancel; hardware/input/device-specific behaviors require real context, not fabricated events.")
 if module in {"clip","image","sequencer"} or any(k in name for k in MEDIA):
  return ("MEDIA_EDITOR","CONTEXT_REQUIRED","loaded authorized/synthetic silent or still file, native decoder/pixel/clip/timeline state, declared color/time/rate","Compare real media/track mutations and frame/sample state, exact relevant metadata and undo; no protected music retrieval and no external action.")
 if any(k in name for k in LINK):
  return ("DATA_TRANSFER","CONTEXT_REQUIRED","explicit typed source and target IDs, current dependency/ownership state, workspace-confined authorized asset if applicable","Construct in-project fixture with source/target identity; verify actual linking/parenting/reordering/import, invalid/type/cycle failure and undo; never launch external app implicitly.")
 if module=="view3d":
  return ("VIEW_NAVIGATION","UNTESTED","camera/view state, projection, explicit region coordinates or delta; viewport rendering owned by Gemini","Compare real view matrix/center/zoom and clamp on matching fixture, test cancel and invalid region; no GPU claims.")
 if module in {"node","object","outliner","anim","graph","mask","nla","paint","particle","grease_pencil","scene"}:
  return ("EDITOR_DATA","UNTESTED","explicit active data-block, editor mode and RNA parameters; relevant native model must represent the operation","Read actual Blender source and defaults, run mutation on reference fixture; compare full state, reject unsupported context and restore via undo.")
 return ("EDITOR_INFRASTRUCTURE","CONTEXT_REQUIRED","real editor data/window/region/input with bounded permissions","Identify exact RNA poll and state mutation, implement an explicit context path, compare reference and verify fail-closed invalid context.")
def main():
 registry=read("mapping/operators.json");audit=read("mapping/codex_operator_audit.json")
 # Use the actual R2 mapping as identity baseline, not a regenerated future list
 refused={r["id"] for r in audit["operators"] if r["described_status"]=="UNSUPPORTED"}
 missing={r["id"] for r in audit["operators"] if r["described_status"]=="DISCOVERED"}
 assert len(refused)==239 and len(missing)==60 and not refused&missing
 props={r["idname"]:r for r in registry["runtime_operators"]}
 source=defaultdict(list)
 for row in registry["static_ot_idnames"]:source[row["idname"]].append(row["file"])
 old={}
 if OUT.exists():
  old={r["id"]:r for r in read(str(OUT.relative_to(ROOT)))["operators"]}
 rows=[]
 for id in sorted(refused|missing):
  op=props[id];cat,state,context,gate=classify(id)
  n=dict(id=id,initial_route_status="REFUSED_EXPLICIT" if id in refused else "INVENTORIED_UNROUTED",
         category=cat,status=state,official_rna=op["rna_identifier"],official_description=op["description"],
         source_candidates=source[op["rna_identifier"]],rna_parameters=[{"id":p["identifier"],"type":p["type"],**({"default":p["default"]} if "default" in p else {}),**({"enum":p["enum_items"]} if "enum_items" in p else {})} for p in op["properties"]],
         context_required=context,gate=gate,certainty="SOURCE_INVENTORY_ONLY: hypothesis until exact upstream poll/exec and reference fixture inspected",proof=None)
  if id in old:
   for key in ["status","proof","certainty","context_required","gate","source_candidates","next_action","limits"]:
    if key in old[id] and old[id][key] is not None:n[key]=old[id][key]
  rows.append(n)
 result=dict(reference="Blender 5.2.2 LTS d13f752e3b9c",catalog=2499,base_refused=len(refused),base_unrouted=len(missing),tracked=299,
             source_inventory_sha256=sha("mapping/operators.json"),r2_route_inventory_sha256=sha("mapping/codex_operator_audit.json"),
             limits="This ledger tracks all R2 gaps, with initial context hypotheses. No proof until independent reference and Rust mutation tests; no route promotion from ledger alone.",
             status_counts=dict(Counter(r["status"] for r in rows)),category_counts=dict(Counter(r["category"] for r in rows)),operators=rows)
 assert len(rows)==len({r["id"] for r in rows})==299
 OUT.write_text(json.dumps(result,indent=2,ensure_ascii=False)+"\n",encoding="utf8")
 print(result["status_counts"],result["category_counts"])
if __name__=="__main__":main()

