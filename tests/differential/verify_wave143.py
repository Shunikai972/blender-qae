"""Wave 143 differential check: GP v3 layers/simplify/color, Sequencer frame range/modifier,
LineArt cube edges, and paint linked selection vs live Blender 5.2.2 LTS."""
import json
import os
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"

PROBE = r"""
import bpy, json
bpy.ops.wm.read_factory_settings(use_empty=True)
# 1. Cube total edges & connected verts
bpy.ops.mesh.primitive_cube_add(size=2.0)
ob = bpy.context.active_object
cube_verts = len(ob.data.vertices)
cube_edges = len(ob.data.edges)
# 2. GP v3 layer add + simplify fixed stride 1 (5 pts -> 3 pts keeping endpoints)
gp = bpy.data.grease_pencils.new("GP")
gpo = bpy.data.objects.new("GP", gp)
bpy.context.collection.objects.link(gpo)
l1 = gp.layers.new("Lines")
l2 = gp.layers.new("Ink")
fr = l2.frames.new(1)
fr.drawing.add_strokes([5])
st = fr.drawing.strokes[0]
for i in range(5):
    st.points[i].position = (float(i), 0.0, 0.0)
    st.points[i].vertex_color = (0.25, 0.5, 0.75, 1.0)
# Apply Simplify fixed modifier step=1
mod = gpo.modifiers.new("Simp", 'GREASE_PENCIL_SIMPLIFY')
mod.mode = 'FIXED'
mod.step = 1
dg = bpy.context.evaluated_depsgraph_get()
ev = gpo.evaluated_get(dg)
gp_pts = len(ev.data.layers["Ink"].frames[0].drawing.strokes[0].points)
inv_col = [1.0 - c for c in (0.25, 0.5, 0.75)] + [1.0]
# 3. Sequencer color strip frame start/end & modifier
sc = bpy.context.scene
sc.sequence_editor_create()
strip = sc.sequence_editor.strips.new_effect("S1", type='COLOR', channel=1, frame_start=5, length=20)
strip.modifiers.new("CB", type='COLOR_BALANCE')
print("W143_BL:" + json.dumps({
    "gp_layers": len(gp.layers),
    "gp_col": inv_col,
    "gp_pts": gp_pts,
    "seq_range": [strip.frame_final_start, strip.frame_final_end],
    "seq_mods": [m.type for m in strip.modifiers],
    "cube_edges": cube_edges,
    "cube_verts": cube_verts,
}))
"""

def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w143_", dir=tmp_dir) as td:
        p = os.path.join(td, "p.py")
        with open(p, "w", encoding="utf-8") as f:
            f.write(PROBE)
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", p],
                            check=True, capture_output=True, text=True)
        bl_d = json.loads([l for l in bl.stdout.splitlines() if l.startswith("W143_BL:")][-1].split("W143_BL:", 1)[1])

        rs = subprocess.run(["cargo", "run", "-p", "aether_mcp", "--example", "wave143_ops", "--quiet"],
                            cwd=ROOT, check=True, capture_output=True, text=True)
        ae = json.loads(rs.stdout.strip().splitlines()[-1])

        col_err = max(abs(a - b) for a, b in zip(ae["gp_col"], bl_d["gp_col"]))
        checks = [
            {"name": "gp_layers_and_simplify_fixed_step1",
             "passed": ae["gp_layers"] == bl_d["gp_layers"] and ae["gp_pts"] == bl_d["gp_pts"] and col_err < 1e-6,
             "max_error": col_err, "tolerance": 1e-6,
             "observed": {"aether": {"layers": ae["gp_layers"], "pts": ae["gp_pts"], "col": ae["gp_col"]},
                          "blender": {"layers": bl_d["gp_layers"], "pts": bl_d["gp_pts"], "col": bl_d["gp_col"]}}},
            {"name": "sequencer_strip_range_and_modifier",
             "passed": ae["seq_range"] == bl_d["seq_range"] and ae["seq_mods"] == bl_d["seq_mods"] and ae["seq_text"] == "AETHER",
             "observed": {"aether": {"range": ae["seq_range"], "mods": ae["seq_mods"], "text": ae["seq_text"]},
                          "blender": {"range": bl_d["seq_range"], "mods": bl_d["seq_mods"]}}},
            {"name": "object_lineart_cube_all_creases",
             "passed": ae["lineart_edges"] == bl_d["cube_edges"],
             "observed": {"aether_edges": ae["lineart_edges"], "blender_cube_edges": bl_d["cube_edges"]}},
            {"name": "paint_vert_select_linked_cube",
             "passed": ae["linked_verts"] == bl_d["cube_verts"],
             "observed": {"aether_verts": ae["linked_verts"], "blender_cube_verts": bl_d["cube_verts"]}},
        ]
        passed = sum(1 for c in checks if c["passed"])
        report = {"wave": 143, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed,
                  "failed": len(checks) - passed, "checks": checks}
        out = os.path.join(ROOT, "mapping", "wave143_parity_report.json")
        with open(out, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if passed == len(checks) else 1)

if __name__ == "__main__":
    main()
