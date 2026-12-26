"""W273 differential parity verifier for `io.freestyle` against Blender 5.2.2 LTS:
exact pinhole projection (`world_to_camera_view`), BVH occlusion visibility (`scene.ray_cast`),
partial occlusion edge splitting, edge classification (silhouette/crease/border), and styled
depth-sorted SVG output.
"""
import json
import math
import os
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
EXPECTED_HASH = "d13f752e3b9c"
TARGET_DIR = ROOT / "target/sub_io_rig"

BLENDER_SCRIPT = r"""
import bpy, json, math, pathlib
from mathutils import Vector
from bpy_extras.object_utils import world_to_camera_view

assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"
D = pathlib.Path(__file__).parent
bpy.ops.wm.read_factory_settings(use_empty=True)

width, height = 640, 480
cam_pos = Vector((0.0, -5.0, 0.0))
cam_target = Vector((0.0, 0.0, 0.0))
fov_y_deg = 45.0

scene = bpy.context.scene
scene.render.resolution_x = width
scene.render.resolution_y = height
scene.render.resolution_percentage = 100
scene.render.pixel_aspect_x = 1.0
scene.render.pixel_aspect_y = 1.0

cam_data = bpy.data.cameras.new("Cam")
cam_data.type = 'PERSP'
cam_data.sensor_fit = 'VERTICAL'
cam_data.angle_y = math.radians(fov_y_deg)
cam_ob = bpy.data.objects.new("Cam", cam_data)
cam_ob.location = cam_pos
direction = cam_target - cam_pos
cam_ob.rotation_euler = direction.to_track_quat('-Z', 'Y').to_euler()
scene.collection.objects.link(cam_ob)
scene.camera = cam_ob

# Foreground occluder cube centered at (0, 0, 0) size 1.0 -> occludes middle of background quad
bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0.0, 0.0, 0.0))
front = bpy.context.active_object
front.name = "Front"
bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)

# Background quad at y=+2.0 spanning x in [-2, 2], z in [-0.25, 0.25] (top/bottom edges partially occluded!)
bm_me = bpy.data.meshes.new("Back")
bm_me.from_pydata([(-2.0, 2.0, -0.25), (2.0, 2.0, -0.25), (2.0, 2.0, 0.25), (-2.0, 2.0, 0.25)], [], [(0, 1, 2, 3)])
bm_me.update()
back = bpy.data.objects.new("Back", bm_me)
scene.collection.objects.link(back)

dg = bpy.context.evaluated_depsgraph_get()
dg.update()

def dump_mesh(ob):
    me = ob.data
    return {
        "vertices": [[float(v.co.x), float(v.co.y), float(v.co.z)] for v in me.vertices],
        "faces": [[int(i) for i in p.vertices] for p in me.polygons],
    }

def proj_px(p):
    ndc = world_to_camera_view(scene, cam_ob, Vector(p))
    return [float(ndc.x * width), float((1.0 - ndc.y) * height)]

def ray_vis(p):
    pt = Vector(p)
    to_p = pt - cam_pos
    dist = to_p.length
    hit, loc, nrm, fi, obj, mat = scene.ray_cast(dg, cam_pos, to_p.normalized(), distance=dist - 1e-3)
    return not (hit and obj == front)

# Sample the 4 border edges of Back with 16 samples matching Rust
back_edges = {}
samples = 16
for a, b in [(0, 1), (1, 2), (2, 3), (3, 0)]:
    pa = Vector(bm_me.vertices[a].co)
    pb = Vector(bm_me.vertices[b].co)
    vis_flags = [ray_vis(pa.lerp(pb, (s + 0.5) / samples)) for s in range(samples)]
    key = f"{min(a,b)}-{max(a,b)}"
    back_edges[key] = {
        "pa_px": proj_px(pa),
        "pb_px": proj_px(pb),
        "vis_flags": vis_flags,
        "any_vis": any(vis_flags),
        "any_hid": not all(vis_flags),
    }

(D / "spec.json").write_text(json.dumps({
    "front": dump_mesh(front),
    "back": dump_mesh(back),
    "cam_pos": list(cam_pos),
    "cam_target": list(cam_target),
    "fov_y_deg": fov_y_deg,
    "width": width,
    "height": height,
}), encoding="utf-8")
(D / "ref.json").write_text(json.dumps({"back_edges": back_edges}), encoding="utf-8")
"""


def main():
    env = dict(os.environ, CARGO_NET_OFFLINE="true", TMP=str(ROOT / "tests"), TEMP=str(ROOT / "tests"))
    if (ROOT / "target/cargo-home/registry").exists():
        env["CARGO_HOME"] = str(ROOT / "target/cargo-home")
    with tempfile.TemporaryDirectory(dir=ROOT / "tests", prefix="w273_fs_") as td:
        d = Path(td)
        sc = d / "probe.py"
        sc.write_text(BLENDER_SCRIPT, encoding="utf-8")
        subprocess.run(
            [str(BLENDER), "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(sc)],
            env=dict(os.environ, TEMP=str(d), TMP=str(d)), cwd=ROOT, check=True,
        )
        ref = json.loads((d / "ref.json").read_text(encoding="utf-8"))
        proc = subprocess.run(
            ["cargo", "run", "--offline", "--quiet", "--target-dir", str(TARGET_DIR),
             "-p", "aether_io", "--example", "w273_freestyle", "--", str(d / "spec.json")],
            capture_output=True, text=True, encoding="utf-8", cwd=ROOT, env=env, check=True,
        )
        rust = json.loads(proc.stdout)

    cases = {}
    cases["freestyle.depth_sorted_desc"] = {"pass": bool(rust["depth_sorted_desc"])}
    cases["freestyle.svg_styled_attrs"] = {
        "pass": rust["svg_line_count"] == len(rust["segments"])
                and rust["svg_has_dasharray"] and rust["svg_has_opacity"],
        "lines": rust["svg_line_count"],
    }
    cases["freestyle.cube_vis_hid"] = {
        "pass": rust["cube_vis"] == 9 and rust["cube_hid"] == 3,
        "got": {"vis": rust["cube_vis"], "hid": rust["cube_hid"]},
    }

    # Check partial occlusion splitting & exact projection against Blender `world_to_camera_view` + `scene.ray_cast`
    back_segs = [s for s in rust["segments"] if s["mesh_index"] == 1]
    max_proj_err = 0.0
    for key, bref in ref["back_edges"].items():
        ea, eb = [int(x) for x in key.split("-")]
        matches = [s for s in back_segs if sorted(s["edge"]) == [ea, eb]]
        has_vis = any(s["visible"] for s in matches)
        has_hid = any(not s["visible"] for s in matches)
        cases[f"freestyle.back_{key}.kind_border"] = {
            "pass": bool(matches) and all(s["kind"] == "border" for s in matches),
        }
        cases[f"freestyle.back_{key}.visibility_split"] = {
            "pass": has_vis == bref["any_vis"] and has_hid == bref["any_hid"],
            "got": {"segments": len(matches), "has_vis": has_vis, "has_hid": has_hid},
            "expected": {"any_vis": bref["any_vis"], "any_hid": bref["any_hid"]},
        }
        # Compare extreme endpoints (min x / max x or y) against Blender `world_to_camera_view`
        pts = [s["a"] for s in matches] + [s["b"] for s in matches]
        if pts:
            def dist(p, q):
                return math.hypot(p[0] - q[0], p[1] - q[1])
            d_a = min(dist(p, bref["pa_px"]) for p in pts)
            d_b = min(dist(p, bref["pb_px"]) for p in pts)
            err = max(d_a, d_b)
            max_proj_err = max(max_proj_err, err)
            cases[f"freestyle.back_{key}.proj_px"] = {"pass": err <= 1e-2, "max_abs_error": err, "tolerance": 1e-2}
    # Top and bottom edges of Back must split into 3 segments (vis | hid | vis)
    for key in ["0-1", "2-3"]:
        ea, eb = [int(x) for x in key.split("-")]
        matches = [s for s in back_segs if sorted(s["edge"]) == [ea, eb]]
        cases[f"freestyle.back_{key}.split_3_parts"] = {"pass": len(matches) == 3, "count": len(matches)}

    passed = sum(int(v["pass"]) for v in cases.values())
    failed = len(cases) - passed
    report = {
        "tranche": "W273",
        "feature": "io.freestyle",
        "blender": "5.2.2 LTS",
        "hash": EXPECTED_HASH,
        "passed": passed,
        "failed": failed,
        "max_proj_error_px": max_proj_err,
        "cases": cases,
    }
    (ROOT / "mapping/w273_freestyle_parity_report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    fails = [k for k, v in cases.items() if not v["pass"]]
    print(f"w273_freestyle: {passed}/{len(cases)} PASS, {failed} FAIL {fails}, max_proj_err={max_proj_err:.3e} px")
    for k in fails:
        print(f"  FAIL {k}: {cases[k]}")
    raise SystemExit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
