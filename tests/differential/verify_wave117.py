"""Wave 117 differential check: Vulkan compute GPU path tracer vs Blender 5.2.2 LTS Cycles."""
import json
import math
import os
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"

PROBE_PY = r"""
import bpy, json, math, os, sys
from mathutils import Vector

bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
scene.render.engine = 'CYCLES'
scene.cycles.device = 'CPU'
scene.cycles.samples = 16
scene.cycles.max_bounces = 4
scene.cycles.use_denoising = False
scene.render.resolution_x = 128
scene.render.resolution_y = 96
scene.render.resolution_percentage = 100
scene.view_settings.view_transform = 'Raw'

def make_mat(name, color):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    bsdf = m.node_tree.nodes.get("Principled BSDF")
    bsdf.inputs["Base Color"].default_value = (*color, 1.0)
    bsdf.inputs["Roughness"].default_value = 0.85
    bsdf.inputs["Metallic"].default_value = 0.0
    return m

bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0.0, 0.0, 0.5))
cube = bpy.context.active_object
cube.data.materials.append(make_mat("Red", (0.85, 0.18, 0.15)))

bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0.0, 0.0, -0.1))
floor = bpy.context.active_object
floor.scale = (10.0, 10.0, 0.2)
floor.data.materials.append(make_mat("Gray", (0.65, 0.65, 0.65)))

sun_data = bpy.data.lights.new("Sun", type='SUN')
sun_data.energy = 3.0
sun = bpy.data.objects.new("Sun", sun_data)
bpy.context.collection.objects.link(sun)
sun_dir = Vector((0.85, 0.15, 0.55)).normalized()
sun.rotation_euler = sun_dir.to_track_quat('Z', 'Y').to_euler()

world = bpy.data.worlds.new("W")
scene.world = world
world.use_nodes = True
bg = world.node_tree.nodes.get("Background")
bg.inputs["Color"].default_value = (0.3, 0.4, 0.6, 1.0)
bg.inputs["Strength"].default_value = 0.45

cam_data = bpy.data.cameras.new("Cam")
cam_data.angle_y = math.radians(45.0)
cam_data.sensor_fit = 'VERTICAL'
cam = bpy.data.objects.new("Cam", cam_data)
bpy.context.collection.objects.link(cam)
cam.location = (3.2, -3.2, 2.2)
direction = Vector((0.0, 0.0, 0.45)) - cam.location
cam.rotation_euler = direction.to_track_quat('-Z', 'Y').to_euler()
scene.camera = cam

out_path = os.path.join(sys.argv[-1], "wave117_cycles.hdr")
scene.render.image_settings.file_format = 'HDR'
scene.render.filepath = out_path
bpy.ops.render.render(write_still=True)

img = bpy.data.images.load(out_path)
w, h = img.size[0], img.size[1]
px = list(img.pixels)
def mean_region(x0, y0, x1, y1):
    # Blender pixel rows start at bottom; flip Y to match top-down image buffer.
    rs, gs, bs, n = 0.0, 0.0, 0.0, 0
    for y_top in range(y0, y1):
        yb = h - 1 - y_top
        for x in range(x0, x1):
            i = (yb * w + x) * 4
            rs += min(max(px[i], 0.0), 1.0)
            gs += min(max(px[i + 1], 0.0), 1.0)
            bs += min(max(px[i + 2], 0.0), 1.0)
            n += 1
    return [rs / n, gs / n, bs / n]

def project(pt):
    cp = Vector((3.2, -3.2, 2.2))
    tgt = Vector((0.0, 0.0, 0.45))
    fwd = (tgt - cp).normalized()
    right = fwd.cross(Vector((0.0, 0.0, 1.0))).normalized()
    up = right.cross(fwd).normalized()
    d = Vector(pt) - cp
    z = d.dot(fwd)
    th = math.tan(math.radians(45.0) * 0.5)
    aspect = w / h
    px = int(round(((d.dot(right) / (z * th * aspect)) * 0.5 + 0.5) * w))
    py = int(round((0.5 - (d.dot(up) / (z * th)) * 0.5) * h))
    return max(3, min(w - 4, px)), max(3, min(h - 4, py))

cx, cy = project((0.3, -0.5, 0.5))
lx, ly = project((1.4, -1.0, 0.0))
sx, sy = project((-1.35, -0.25, 0.0))

print("CYCLES_JSON:" + json.dumps({
    "cube_px": [cx, cy],
    "lit_px": [lx, ly],
    "shadow_px": [sx, sy],
    "cube_rgb": mean_region(cx - 2, cy - 2, cx + 3, cy + 3),
    "floor_lit": mean_region(lx - 3, ly - 3, lx + 4, ly + 4),
    "floor_shadow": mean_region(sx - 2, sy - 2, sx + 3, sy + 3),
}))
"""

def lum(rgb):
    return 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]

def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    fd, probe_path = tempfile.mkstemp(prefix="_probe_w117_", suffix=".py", dir=tmp_dir)
    out_dir = tempfile.mkdtemp(prefix="_out_w117_", dir=tmp_dir)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            f.write(PROBE_PY)
        b_res = subprocess.run(
            [BLENDER, "--background", "--factory-startup", "--python", probe_path, "--", out_dir],
            capture_output=True, text=True, check=True,
        )
        c_line = [l for l in b_res.stdout.splitlines() if l.startswith("CYCLES_JSON:")][-1]
        cycles = json.loads(c_line.split("CYCLES_JSON:", 1)[1])

        r_res = subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--features", "vulkan", "--example", "wave117_pt", "--quiet"],
            cwd=ROOT, capture_output=True, text=True, check=True,
        )
        aether = json.loads(r_res.stdout.strip().splitlines()[-1])

        def r_chroma(rgb):
            s = sum(rgb) or 1e-8
            return rgb[0] / s

        rc_a = r_chroma(aether["cube_rgb"])
        rc_b = r_chroma(cycles["cube_rgb"])
        chroma_err = abs(rc_a - rc_b)

        fl_a, fs_a = lum(aether["floor_lit"]), lum(aether["floor_shadow"])
        fl_b, fs_b = lum(cycles["floor_lit"]), lum(cycles["floor_shadow"])
        shadow_drop_a = fs_a / max(fl_a, 1e-6)
        shadow_drop_b = fs_b / max(fl_b, 1e-6)

        cases = [
            {
                "name": "gpu_pathtrace_cube_red_chromaticity_vs_cycles",
                "aether": round(rc_a, 5),
                "blender": round(rc_b, 5),
                "error": round(chroma_err, 5),
                "tolerance": 0.15,
                "passed": (chroma_err < 0.15) and (aether["cube_rgb"][0] > aether["cube_rgb"][1]) and (cycles["cube_rgb"][0] > cycles["cube_rgb"][1]),
            },
            {
                "name": "gpu_pathtrace_shadow_attenuation_vs_cycles",
                "aether_shadow_ratio": round(shadow_drop_a, 5),
                "blender_shadow_ratio": round(shadow_drop_b, 5),
                "aether_floor_chroma_shift": round(abs((aether["floor_shadow"][0] - aether["floor_shadow"][2]) - (aether["floor_lit"][0] - aether["floor_lit"][2])), 5),
                "blender_floor_chroma_shift": round(abs((cycles["floor_shadow"][0] - cycles["floor_shadow"][2]) - (cycles["floor_lit"][0] - cycles["floor_lit"][2])), 5),
                "passed": (
                    (fs_a < fl_a * 0.75)
                    and (fs_b < fl_b * 0.75)
                    and (abs((aether["floor_shadow"][0] - aether["floor_shadow"][2]) - (aether["floor_lit"][0] - aether["floor_lit"][2])) < 0.08)
                    and (abs((cycles["floor_shadow"][0] - cycles["floor_shadow"][2]) - (cycles["floor_lit"][0] - cycles["floor_lit"][2])) < 0.08)
                ),
            },
            {
                "name": "gpu_pathtrace_bilateral_denoise_and_spp_convergence",
                "noise1": aether["noise1"],
                "noise_denoised1": aether["noise_denoised1"],
                "noise32": aether["noise32"],
                "ms32_128x96": aether["ms32"],
                "passed": (aether["noise_denoised1"] < aether["noise1"]) and (aether["noise32"] < aether["noise1"]),
            },
            {
                "name": "gpu_pathtrace_dof_motion_blur_volumetric_fog",
                "diff_dof": aether["diff_dof"],
                "diff_mb": aether["diff_mb"],
                "diff_fog": aether["diff_fog"],
                "passed": (aether["diff_dof"] > 0.002) and (aether["diff_mb"] > 0.005) and (aether["diff_fog"] > 0.01),
            },
        ]
        passed = sum(1 for c in cases if c["passed"])
        report = {
            "wave": 117,
            "blender_version": "5.2.2 LTS",
            "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
            "aether_raw": aether,
            "cycles_raw": cycles,
            "total": len(cases),
            "passed": passed,
            "failed": len(cases) - passed,
            "cases": cases,
        }
        out_json = os.path.join(ROOT, "mapping", "wave117_parity_report.json")
        with open(out_json, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if passed == len(cases) else 1)
    finally:
        try:
            os.remove(probe_path)
        except OSError:
            pass
        import shutil
        shutil.rmtree(out_dir, ignore_errors=True)

if __name__ == "__main__":
    main()
