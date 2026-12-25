"""Static inventory of routed IDs, not behavioural parity or an execution probe."""
import json
import re
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / "crates/aether_mcp/src"


def ids_in(body):
    return set(re.findall(r'"(\w+\.\w+)"', body))


def fallback_ids(wave, names, source):
    """Match the actual dispatch patterns, excluding the registration list and tests.

    An exact string does not prove execution. The purpose is to detect IDs
    which can only reach a generic log, a revision bump or a dummy response.
    """
    if wave not in {56,58,59,61,62}:
        return set()
    body = source.split("pub fn supports_operator",1)[1].split("#[cfg(test)]",1)[0]
    literals = set(re.findall(r'"([\w.]+)"',re.sub(r'//.*','',body)))
    ignored = set()
    for name in names:
        module, op = name.split(".",1)
        if name in literals:
            continue
        if wave == 56 and module not in {"action","graph","anim"}:
            continue
        if wave == 56 and op in literals:
            continue
        if wave == 58:
            if module in {"node","sequencer"} and op in literals:
                continue
            if module == "node" and (op.endswith(("_item_add","_item_remove")) or op.startswith("duplicate_move")):
                continue
            if module == "sculpt" and ("face_set" in op or "trim_" in op):
                continue
            if module in {"curves","curve"} and op.endswith(("subdivide","switch_direction","smooth","vertex_add","extrude","extrude_move")):
                continue
        if wave == 59 and name.startswith("view3d.edit_mesh_extrude_"):
            continue
        if wave == 61 and name.startswith("surface.primitive_nurbs_surface_"):
            continue
        ignored.add(name)
    return ignored


# Main handler groups where the remaining arms previously returned success
# with no implementation, or invoked a different, potentially destructive action.
GROUPS = {
    "object.add_modifier_menu": set(),
    "object.anim_transforms_to_deltas": set(),
    "object.constraints_clear": set(),
    "node.activate_viewer":{"node.add_zone","node.add_group_input_node"},
    "curve.cyclic_toggle":{"curve.cyclic_toggle","curve.extrude","curve.delete","curve.dissolve_verts","curve.duplicate"},
    "pose.armature_apply":{"pose.blend_with_rest","pose.flip_names"},
    "armature.autoside_names":{"armature.duplicate"},
    "graph.euler_filter":{"graph.euler_filter","graph.decimate"},
    "sequencer.duplicate":{"sequencer.duplicate","sequencer.image_strip_add","sequencer.gap_remove","sequencer.gap_insert"},
    "mesh.extrude_repeat":{"mesh.extrude_repeat"},
    "sequencer.connect":{"sequencer.mute"},
    "graph.clickselect":{"graph.gaussian_smooth"},
    "curve.de_select_first":{"curve.shade_smooth","curve.shade_flat"},
    "pose.rotation_mode_set":set(),
    "armature.extrude":{"armature.extrude","armature.extrude_forked","armature.extrude_move","armature.flip_names"},
    "sculpt.mask_by_color":{"sculpt.mask_init"},
    "uv.align":{"uv.randomize_uv_transform"},
    "object.collection_instance_add":set(),
}


def main():
    ops = json.loads((ROOT / "mapping/operators.json").read_bytes())["runtime_operators"]
    ids = {op["idname"] for op in ops}
    src = (SRC / "lib.rs").read_text("utf8")
    describe = src.split('"operator.describe" =>', 1)[1].split('"operator.execute" =>', 1)[0]
    execute = src.split('"operator.execute" =>', 1)[1].split("// === TEMPORARY BLENDER BRIDGE", 1)[0]

    # Only count top-level match patterns. A quoted refusal, nested call or comment
    # inside a handler is not an implemented operator.
    patterns = re.findall(r'(?m)^ {20}("\w+\.\w+"(?:\s*\|\s*"\w+\.\w+")*)\s*=>', execute)
    routed = ids_in("\n".join(patterns))
    described = ids_in(describe.split("let extra =", 1)[0])
    unsupported = set()
    for path in sorted(SRC.glob("ops_wave*.rs")):
        if not re.fullmatch(r"ops_wave\d+", path.stem):
            continue
        array = re.search(r'pub const WAVE\d+_OPERATORS:.*?=\s*&\[(.*?)\];',
                          path.read_text("utf8"), re.S)
        if not array:
            raise ValueError(f"Unknown operator list format in {path}")
        names = ids_in(re.sub(r"//.*", "", array[1]))
        if path.stem + "::" in execute:
            wave=int(path.stem.removeprefix("ops_wave"))
            unsupported.update(fallback_ids(wave,names-routed,path.read_text("utf8")))
            routed.update(names)
        if path.stem + "::supports_operator" in describe:
            described.update(names)

    # Describe the gap without asserting equivalence. Classify only direct
    # former log-only arms as such. They now return an explicit error. Shared handlers still need per-ID behaviour tests.
    extra = (routed & ids) - described
    labels = {}
    matches = list(re.finditer(r'(?m)^ {20}("\w+\.\w+"(?:\s*\|\s*"\w+\.\w+")*)\s*=>', execute))
    for i, match in enumerate(matches):
        names = ids_in(match[1])
        handler = execute[match.end():matches[i+1].start() if i+1 < len(matches) else len(execute)]
        label = "SHARED_UNVERIFIED" if len(names) > 1 else "ROUTED_UNVERIFIED"
        if "No headless implementation: " in handler:
            label = "UNSUPPORTED"
        for name in names & extra:
            labels[name] = label
    assert set(labels) == extra, sorted(extra - set(labels))
    for match in matches:
        group = ids_in(match[1])
        for marker, keep in GROUPS.items():
            if marker in group:
                unsupported.update(group-keep)
    unsupported.update({"action.stash","action.push_down",
        "outliner.collection_new","import_anim.bvh","export_anim.bvh","clip.bundles_to_mesh",
        "object.voxel_remesh","object.quadriflow_remesh","object.transforms_to_deltas"})
    w85_src = (SRC / "ops_wave85.rs").read_text("utf8")
    w85_match = re.search(r'pub const WAVE85_OPERATORS:.*?=\s*&\[(.*?)\];', w85_src, re.S)
    w85_ids = ids_in(w85_match[1]) if w85_match else set()
    w96_match = re.search(r'pub const WAVE96_VERIFIED_OPERATORS:.*?=\s*&\[(.*?)\];', w85_src, re.S)
    w96_verified = ids_in(w96_match[1]) if w96_match else set()
    w97_match = re.search(r'pub const WAVE97_VERIFIED_OPERATORS:.*?=\s*&\[(.*?)\];', w85_src, re.S)
    w97_verified = ids_in(w97_match[1]) if w97_match else set()
    w98_src = (SRC / "ops_wave98.rs").read_text("utf8")
    w98_match = re.search(r'pub const WAVE98_OPERATORS:.*?=\s*&\[(.*?)\];', w98_src, re.S)
    w98_verified = ids_in(w98_match[1]) if w98_match else set()
    w98_ref_match = re.search(r'pub const WAVE98_REFUSED_OPERATORS:.*?=\s*&\[(.*?)\];', w98_src, re.S)
    w98_refused = ids_in(w98_ref_match[1]) if w98_ref_match else set()
    w134_path = SRC / "ops_wave134.rs"
    w134_verified = set()
    if w134_path.exists():
        w134_m = re.search(r'pub const WAVE134_OPERATORS:.*?=\s*&\[(.*?)\];', w134_path.read_text("utf8"), re.S)
        w134_verified = ids_in(w134_m[1]) if w134_m else set()
    w136_path = SRC / "ops_wave136.rs"
    w136_verified = set()
    if w136_path.exists():
        w136_m = re.search(r'pub const WAVE136_OPERATORS:.*?=\s*&\[(.*?)\];', w136_path.read_text("utf8"), re.S)
        w136_verified = ids_in(w136_m[1]) if w136_m else set()
    w139_path = SRC / "ops_wave139.rs"
    w139_verified = set()
    if w139_path.exists():
        w139_m = re.search(r'pub const WAVE139_OPERATORS:.*?=\s*&\[(.*?)\];', w139_path.read_text("utf8"), re.S)
        w139_verified = ids_in(w139_m[1]) if w139_m else set()
    w140_path = SRC / "ops_wave140.rs"
    w140_verified = set()
    if w140_path.exists():
        w140_m = re.search(r'pub const WAVE140_OPERATORS:.*?=\s*&\[(.*?)\];', w140_path.read_text("utf8"), re.S)
        w140_verified = ids_in(w140_m[1]) if w140_m else set()
    w142_path = SRC / "ops_wave142.rs"
    w142_verified = set()
    if w142_path.exists():
        w142_m = re.search(r'pub const WAVE142_OPERATORS:.*?=\s*&\[(.*?)\];', w142_path.read_text("utf8"), re.S)
        w142_verified = ids_in(w142_m[1]) if w142_m else set()
    w143_path = SRC / "ops_wave143.rs"
    w143_verified = set()
    if w143_path.exists():
        w143_m = re.search(r'pub const WAVE143_OPERATORS:.*?=\s*&\[(.*?)\];', w143_path.read_text("utf8"), re.S)
        w143_verified = ids_in(w143_m[1]) if w143_m else set()
    w145_path = SRC / "ops_wave145.rs"
    w145_verified = set()
    if w145_path.exists():
        w145_m = re.search(r'pub const WAVE145_OPERATORS:.*?=\s*&\[(.*?)\];', w145_path.read_text("utf8"), re.S)
        w145_verified = ids_in(w145_m[1]) if w145_m else set()
    w147_path = SRC / "ops_wave147.rs"
    w147_verified = set()
    if w147_path.exists():
        w147_m = re.search(r'pub const WAVE147_OPERATORS:.*?=\s*&\[(.*?)\];', w147_path.read_text("utf8"), re.S)
        w147_verified = ids_in(w147_m[1]) if w147_m else set()
    w148_path = SRC / "ops_wave148.rs"
    w148_verified = set()
    if w148_path.exists():
        w148_m = re.search(r'pub const WAVE148_OPERATORS:.*?=\s*&\[(.*?)\];', w148_path.read_text("utf8"), re.S)
        w148_verified = ids_in(w148_m[1]) if w148_m else set()
    w149_path = SRC / "ops_wave149.rs"
    w149_verified = set()
    if w149_path.exists():
        w149_m = re.search(r'pub const WAVE149_OPERATORS:.*?=\s*&\[(.*?)\];', w149_path.read_text("utf8"), re.S)
        w149_verified = ids_in(w149_m[1]) if w149_m else set()
    w150_path = SRC / "ops_wave150.rs"
    w150_verified = set()
    if w150_path.exists():
        w150_m = re.search(r'pub const WAVE150_OPERATORS:.*?=\s*&\[(.*?)\];', w150_path.read_text("utf8"), re.S)
        w150_verified = ids_in(w150_m[1]) if w150_m else set()
    extra_waves = set()
    for wp in sorted(SRC.glob("ops_wave*.rs")):
        if not re.fullmatch(r"ops_wave\d+", wp.stem):
            continue
        wnum = int(wp.stem.removeprefix("ops_wave"))
        if wnum >= 151:
            wm = re.search(rf'pub const WAVE{wnum}_OPERATORS:.*?=\s*&\[(.*?)\];', wp.read_text("utf8"), re.S)
            if wm:
                extra_waves |= ids_in(re.sub(r"//.*", "", wm[1]))
    described |= w96_verified | w97_verified | w98_verified | w134_verified | w136_verified | w139_verified | w140_verified | w142_verified | w143_verified | w145_verified | w147_verified | w148_verified | w149_verified | w150_verified | extra_waves
    unsupported -= w85_ids | w98_verified | w134_verified | w136_verified | w139_verified | w140_verified | w142_verified | w143_verified | w145_verified | w147_verified | w148_verified | w149_verified | w150_verified | extra_waves
    unsupported |= (w98_refused - extra_waves)
    for name in w85_ids | w96_verified | w97_verified | w98_verified | w134_verified | w136_verified | w139_verified | w140_verified | w142_verified | w143_verified | w145_verified | w147_verified | w148_verified | w149_verified | w150_verified | extra_waves:
        labels.pop(name, None)
    # No writable non-local brush asset and restore provenance in the native scene IR.
    unsupported.add("brush.asset_revert")
    # Explicit fail-closed until canonical persistent object constraint stack.
    unsupported.add("object.constraint_add")
    # W2 editor exact explicit-context fixtures; promotion does not imply full UI parity.
    w2_timeline_verified = {"sequencer.duplicate_move", "sequencer.duplicate_move_linked",
                            "sequencer.select_handles", "clip.track_settings_to_track", "clip.open", "clip.reload", "wm.drop_import_file", "grease_pencil.duplicate_move", "anim.version_bone_hide_property",
                            "node.closure_input_item_move",
                            "node.closure_output_item_move",
                            "node.closure_to_list_item_move",
                            "node.evaluate_closure_input_item_move",
                            "node.evaluate_closure_output_item_move",
                            "node.field_to_grid_item_move",
                            "node.field_to_list_item_move",
                            "node.foreach_geometry_element_zone_generation_item_move",
                            "node.foreach_geometry_element_zone_input_item_move",
                            "node.foreach_geometry_element_zone_main_item_move",
                            "node.sample_attribute_items_item_move",
                            "sequencer.deinterlace_selected_movies"}
    routed |= w2_timeline_verified
    described |= w2_timeline_verified
    unsupported -= w2_timeline_verified
    for name in w2_timeline_verified:
        labels.pop(name, None)
    for name in unsupported & ids & routed:
        labels[name]="UNSUPPORTED"
    extra=set(labels)
    described-=extra
    index = "// Generated by tools/audit_operators.py. Routing is not parity.\n"
    index += "pub const EXTRA: &[(&str, &str)] = &[\n"
    for name in sorted(labels):
        index += f'    ("{name}", "{labels[name]}"),\n'
    index += "];\n"
    path = SRC / "route_index.rs"
    if not path.exists() or path.read_text("utf8") != index:
        path.write_text(index, encoding="utf8")
    described_routes = described | extra if "route_index::EXTRA" in describe else described
    modules = {op["module"] for op in ops}
    missing = ids - routed
    remaining = Counter(name.split(".")[0] for name in missing)
    report = {
        "runtime": len(ids),
        "routed": len(routed & ids),
        "described_native": len(described & ids),
        "fully_routed_modules": len(modules) - len(remaining),
        "modules": len(modules),
        "missing": len(missing),
        "missing_by_module": dict(sorted(remaining.items())),
        "missing_ids": sorted(missing),
        "described_routes": len(described_routes & ids),
        "unverified": sum(label!="UNSUPPORTED" for label in labels.values()),
        "refused": sum(label=="UNSUPPORTED" for label in labels.values()),
        "unverified_by_kind": dict(sorted(Counter(labels.values()).items())),
        "route_classification": dict(sorted(labels.items())),
        "routed_not_described": sorted((routed & ids) - described_routes),
        "described_not_routed": sorted((described & ids) - routed),
    }
    out = ROOT / "mapping/wave84_operator_audit.json"
    out.write_text(json.dumps(report, indent=2), encoding="utf8")
    print({k: v for k, v in report.items() if isinstance(v, int)})


if __name__ == "__main__":
    main()
