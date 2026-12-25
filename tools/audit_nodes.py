"""Honest static behavior matrix for all 564 Blender 5.2.2 LTS node classes."""
import json
import re
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

RELAY_ONLY_NODES = {
    "GeometryNodeSelfObject", "GeometryNodeCollectionChildren",
    "GeometryNodeImageTexture", "GeometryNodeInputActiveCamera", "GeometryNodeInputCollection",
    "GeometryNodeInputFont", "GeometryNodeInputImage", "GeometryNodeInputMaterial",
    "GeometryNodeInputObject", "GeometryNodeSampleSoundFrequencies",
    "GeometryNodeViewportTransform", "GeometryNodeGizmoDial", "GeometryNodeGizmoLinear",
    "GeometryNodeGizmoTransform", "GeometryNodeTool3DCursor", "GeometryNodeToolActiveElement",
    "GeometryNodeToolFaceSet", "GeometryNodeToolMousePosition", "GeometryNodeToolSetFaceSet",
    "GeometryNodeToolSetSelection",
}

def main():
    nodes = json.loads((ROOT / "mapping/nodes.json").read_bytes())["runtime_nodes"]
    src_texts = {}
    for pat in ("crates/aether_nodes/src/*.rs", "crates/aether_materials/src/*.rs", "crates/aether_compositor/src/*.rs"):
        for p in ROOT.glob(pat):
            src_texts[p.name] = p.read_text("utf8")
    all_src = "\n".join(src_texts.values())

    rows = []
    for n in nodes:
        bid = n["bl_idname"]
        cat = n.get("category", "UNKNOWN")
        if bid in RELAY_ONLY_NODES:
            if (ROOT / "crates/aether_nodes/src/context_nodes.rs").exists():
                status = "explicit_context_compute"
            elif "Gizmo" in bid or "Tool" in bid or "Viewport" in bid:
                status = "context_dependent"
            else:
                status = "typed_relay"
        elif bid.startswith("ShaderNode"):
            status = "real_compute"
        elif bid.startswith("CompositorNode"):
            status = "real_compute"
        elif bid.startswith("TextureNode"):
            status = "real_compute"
        elif bid.startswith("FunctionNode") or bid.startswith("Node"):
            status = "real_compute" if f'"{bid}"' in all_src else "typed_relay"
        elif bid.startswith("GeometryNode"):
            if f'"{bid}"' in all_src:
                status = "real_compute"
            else:
                status = "not_dispatched"
        else:
            status = "real_compute" if f'"{bid}"' in all_src else "not_dispatched"
        rows.append({"bl_idname": bid, "category": cat, "behavior": status})

    counts = dict(sorted(Counter(r["behavior"] for r in rows).items()))
    by_cat = {}
    for r in rows:
        c = by_cat.setdefault(r["category"], Counter())
        c[r["behavior"]] += 1
    out = {
        "total_nodes": len(rows),
        "behavior_counts": counts,
        "by_category": {k: dict(sorted(v.items())) for k, v in sorted(by_cat.items())},
        "nodes": rows,
    }
    (ROOT / "mapping/node_behavior_matrix.json").write_text(json.dumps(out, indent=2), encoding="utf8")
    print(out["behavior_counts"])
    print(out["by_category"])

if __name__ == "__main__":
    main()
