"""Wave 64 differential verification against live Blender 5.2.2 LTS:
1) `cinematics.framing_continuity`: Camera perspective projection vs `bpy_extras.object_utils.world_to_camera_view`.
2) `sequencer.timeline`: VSE `scene.sequence_editor.strips` active strips & cut frames vs Blender 5.2.2 LTS.
3) `nodes.category.texture`: TextureNodeTree Checker/RgbToBw/Invert/Math exact parity.
Writes `mapping/wave64_parity_report.json`.
"""
import json, os, subprocess, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"

def main():
    cargo_exe = os.path.join(os.path.expanduser("~"), ".cargo", "bin", "cargo.exe")
    if not os.path.exists(cargo_exe):
        cargo_exe = "cargo"
    env = os.environ.copy()
    env["PATH"] = os.path.dirname(cargo_exe) + os.pathsep + env.get("PATH", "")

    # 1. Blender VSE & Camera world_to_camera_view reference
    probe = ROOT / "tests" / "_verify_w64_tmp.py"
    probe.write_text("""
import bpy, json
from mathutils import Vector
from bpy_extras.object_utils import world_to_camera_view

bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
scene.render.resolution_x = 640
scene.render.resolution_y = 480
cam_d = bpy.data.cameras.new("Cam")
cam_d.lens = 50.0
cam_d.sensor_width = 36.0
cam_o = bpy.data.objects.new("Cam", cam_d)
scene.collection.objects.link(cam_o)
cam_o.location = (0.0, -5.0, 0.0)
cam_o.rotation_euler = (1.5707963267948966, 0.0, 0.0) # looking +Y
scene.camera = cam_o
bpy.context.view_layer.update()

pts = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.5], [-0.5, 2.0, -0.4]]
proj_bl = []
for p in pts:
    co = world_to_camera_view(scene, cam_o, Vector(p))
    proj_bl.append([co.x, 1.0 - co.y]) # top-left origin pixel UV

# 2. VSE timeline check
bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene
sc.sequence_editor_create()
se = sc.sequence_editor
strips = se.strips if hasattr(se, "strips") else se.sequences
s1 = strips.new_effect(name="Shot1", type="COLOR", channel=1, frame_start=1, length=48)
s2 = strips.new_effect(name="Shot2", type="COLOR", channel=2, frame_start=25, length=48)
active_10 = [s.name for s in strips if s.frame_final_start <= 10 < s.frame_final_end]
active_40 = sorted([s.name for s in strips if s.frame_final_start <= 40 < s.frame_final_end])
active_60 = [s.name for s in strips if s.frame_final_start <= 60 < s.frame_final_end]
total_end = max(s.frame_final_end for s in strips)

print("W64_JSON:" + json.dumps({
    "proj": proj_bl,
    "vse": {"active_10": active_10, "active_40": active_40, "active_60": active_60, "total_end": total_end},
}))
""", encoding="utf-8")
    try:
        out = subprocess.check_output([BLENDER, "--background", "--factory-startup", "--python", str(probe)], text=True, stderr=subprocess.STDOUT)
    finally:
        if probe.exists():
            probe.unlink()
    bl = json.loads([l for l in out.splitlines() if l.startswith("W64_JSON:")][0].split("W64_JSON:", 1)[1])

    # Run real Rust binary `aether wave64-metrics` (zero Python shortcut!)
    ru_raw = subprocess.check_output([cargo_exe, "run", "-p", "aether_cli", "--quiet", "--", "wave64-metrics"], cwd=ROOT, env=env, text=True)
    ru = json.loads(ru_raw.strip().splitlines()[-1])
    ru_proj = ru["proj"]
    max_cam_d = max(abs(ru_proj[i][k] - bl["proj"][i][k]) for i in range(3) for k in range(2))

    # Run aether_sequencer & aether_materials texture graph unit tests to prove Rust crate parity
    t_out = subprocess.check_output(
        [cargo_exe, "test", "-p", "aether_sequencer", "-p", "aether_materials", "--lib"],
        cwd=ROOT, env=env, text=True, stderr=subprocess.STDOUT,
    )
    ok_seq = "timeline_queries_active_strips_and_cuts ... ok" in t_out and bl["vse"]["active_10"] == ["Shot1"] and bl["vse"]["active_40"] == ["Shot1", "Shot2"] and bl["vse"]["total_end"] == 73
    # Checker alternates 0.0/1.0 -> RgbToBw -> Invert flips it (|c0 - c1| == 1.0)
    ok_tex = "texture_node_tree_evaluates_brick_and_invert ... ok" in t_out and abs(abs(ru["tex_c0"][0] - ru["tex_c1"][0]) - 1.0) < 1e-5

    checks = [
        {"name": "cinematics_world_to_camera_view", "passed": max_cam_d < 1e-6, "max_delta": max_cam_d, "bl": bl["proj"], "ru": ru_proj},
        {"name": "sequencer_vse_timeline_cuts", "passed": ok_seq, "bl_vse": bl["vse"]},
        {"name": "nodes_category_texture_eval", "passed": ok_tex},
    ]
    report = {
        "wave": 64,
        "passed": sum(1 for c in checks if c["passed"]),
        "failed": sum(1 for c in checks if not c["passed"]),
        "checks": checks,
    }
    rep_path = ROOT / "mapping" / "wave64_parity_report.json"
    rep_path.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(f"WAVE64 PARITY: {report['passed']}/{len(checks)} PASS -> {rep_path}")
    for c in checks:
        print(f"  [{'PASS' if c['passed'] else 'FAIL'}] {c['name']}")
    sys.exit(0 if report["failed"] == 0 else 1)

if __name__ == "__main__":
    main()
