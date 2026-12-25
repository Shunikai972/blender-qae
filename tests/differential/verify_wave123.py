"""Wave 123 differential check vs Blender 5.2.2 LTS Cycles:
UV-mapped 2x2 RGBA8 texture sampling in Vulkan compute BVH path tracer.
"""
import json
import math
import os
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"

PROBE_PY = r"""
import bpy, json, math, os, sys
from mathutils import Vector

out_dir = sys.argv[-1]
bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene
sc.render.engine = 'CYCLES'
sc.cycles.device = 'CPU'
sc.cycles.samples = 16
sc.cycles.use_denoising = False
sc.render.resolution_x = 64
sc.render.resolution_y = 64
sc.render.resolution_percentage = 100
sc.view_settings.view_transform = 'Raw'

me = bpy.data.meshes.new("UvQuad")
me.from_pydata([(-1, -1, 0), (1, -1, 0), (1, 1, 0), (-1, 1, 0)], [], [(0, 1, 2, 3)])
uvl = me.uv_layers.new(name="UVMap")
for i, uv in enumerate([(0, 0), (1, 0), (1, 1), (0, 1)]):
    uvl.data[i].uv = uv
ob = bpy.data.objects.new("UvQuad", me)
bpy.context.collection.objects.link(ob)

# Blender image rows are bottom-to-top: row 0 = [Blue, Yellow], row 1 = [Red, Green].
img = bpy.data.images.new("Checker2x2", 2, 2, alpha=True)
img.colorspace_settings.name = 'Non-Color'
img.pixels[:] = [
    30/255, 40/255, 235/255, 1.0,  235/255, 220/255, 30/255, 1.0,
    235/255, 30/255, 30/255, 1.0,   30/255, 225/255, 30/255, 1.0,
]
img.pack()

mat = bpy.data.materials.new("TexMat")
mat.use_nodes = True
nt = mat.node_tree
bsdf = nt.nodes.get("Principled BSDF")
bsdf.inputs["Roughness"].default_value = 0.9
tex = nt.nodes.new("ShaderNodeTexImage")
tex.image = img
tex.interpolation = 'Closest'
nt.links.new(tex.outputs["Color"], bsdf.inputs["Base Color"])
me.materials.append(mat)

sun_d = bpy.data.lights.new("Sun", type='SUN')
sun_d.energy = 3.0
sun = bpy.data.objects.new("Sun", sun_d)
bpy.context.collection.objects.link(sun)

world = bpy.data.worlds.new("W")
sc.world = world
world.use_nodes = True
bg = world.node_tree.nodes.get("Background")
bg.inputs["Color"].default_value = (0.32, 0.46, 0.72, 1.0)
bg.inputs["Strength"].default_value = 0.75

cam_d = bpy.data.cameras.new("Cam")
cam_d.angle_y = math.radians(40.0)
cam_d.sensor_fit = 'VERTICAL'
cam = bpy.data.objects.new("Cam", cam_d)
bpy.context.collection.objects.link(cam)
cam.location = (0, 0, 3.0)
cam.rotation_euler = (0, 0, 0)
sc.camera = cam

out_p = os.path.join(out_dir, "w123_cycles.hdr")
sc.render.image_settings.file_format = 'HDR'
sc.render.filepath = out_p
bpy.ops.render.render(write_still=True)

im = bpy.data.images.load(out_p)
px = list(im.pixels)
def sample(x, y_top):
    yb = 63 - y_top
    i = (yb * 64 + x) * 4
    return [px[i], px[i+1], px[i+2]]
print("W123_CYCLES:" + json.dumps({"tl": sample(18, 18), "tr": sample(46, 18), "bl": sample(18, 46), "br": sample(46, 46)}))
"""

def norm_chroma(rgb):
    s = sum(rgb) or 1e-8
    return [c / s for c in rgb]

def main():
    tmp_dir = os.path.join(ROOT, "tests")
    fd, probe_path = tempfile.mkstemp(prefix="_probe_w123_", suffix=".py", dir=tmp_dir)
    out_dir = tempfile.mkdtemp(prefix="_out_w123_", dir=tmp_dir)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            f.write(PROBE_PY)
        b_res = subprocess.run(
            [BLENDER, "--background", "--factory-startup", "--python", probe_path, "--", out_dir],
            capture_output=True, text=True, check=True,
        )
        c_line = [l for l in b_res.stdout.splitlines() if l.startswith("W123_CYCLES:")][-1]
        bl = json.loads(c_line.split("W123_CYCLES:", 1)[1])

        r_res = subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--features", "vulkan", "--example", "wave123_uv", "--quiet"],
            cwd=ROOT, capture_output=True, text=True, check=True,
        )
        ae = json.loads(r_res.stdout.strip().splitlines()[-1])

        cases = []
        for q, expect_dom in [("tl", 0), ("tr", 1), ("bl", 2), ("br", None)]:
            ca = norm_chroma(ae[q])
            cb = norm_chroma(bl[q])
            err = max(abs(ca[i] - cb[i]) for i in range(3))
            if expect_dom is not None:
                dom_ok = ae[q][expect_dom] == max(ae[q]) and bl[q][expect_dom] == max(bl[q])
            else:
                dom_ok = ae[q][0] > ae[q][2] and ae[q][1] > ae[q][2] and bl[q][0] > bl[q][2] and bl[q][1] > bl[q][2]
            cases.append({
                "name": f"gpu_pathtrace_uv_quadrant_{q}_vs_cycles",
                "aether_chroma": [round(x, 4) for x in ca],
                "blender_chroma": [round(x, 4) for x in cb],
                "max_chroma_err": round(err, 4),
                "tolerance": 0.15,
                "passed": dom_ok and err < 0.15,
            })
        passed = sum(1 for c in cases if c["passed"])
        report = {
            "wave": 123,
            "blender_version": "5.2.2 LTS",
            "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
            "total": len(cases),
            "passed": passed,
            "failed": len(cases) - passed,
            "cases": cases,
        }
        with open(os.path.join(ROOT, "mapping", "wave123_parity_report.json"), "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if passed == len(cases) else 1)
    finally:
        try:
            os.remove(probe_path)
        except OSError:
            pass
        shutil.rmtree(out_dir, ignore_errors=True)

if __name__ == "__main__":
    main()
