"""Wave 200 differential verification — Cycles Principled Volume (G-6: scatter+absorb, emission+extinction,
Stefan-Boltzmann blackbody 2500 K) vs Blender 5.2.2 LTS + RX 6600 1920x1080 / 100k-tri stress bench (G-5).
"""
import json
import os
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"


def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w200_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(rf"""
import bpy, json, math, mathutils, os

def run_one(name, dens, color, abs_col, aniso, em_str, em_col, bb_int, bb_tint, temp_k, sun_e):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'; sc.cycles.device = 'CPU'
    sc.cycles.samples = 1024; sc.cycles.use_adaptive_sampling = False
    sc.cycles.max_bounces = 1; sc.cycles.volume_bounces = 0
    sc.cycles.volume_step_rate = 0.25; sc.cycles.volume_max_steps = 256
    sc.cycles.use_denoising = False; sc.cycles.pixel_filter_type = 'BOX'; sc.cycles.filter_width = 1.0
    sc.render.resolution_x = 32; sc.render.resolution_y = 32
    sc.render.image_settings.file_format = 'OPEN_EXR'; sc.render.image_settings.color_depth = '32'
    sc.view_settings.view_transform = 'Raw'

    w = bpy.data.worlds.new("W"); w.use_nodes = True; sc.world = w
    w.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.0

    bpy.ops.object.camera_add(location=(0, -5, 0), rotation=(1.5707963, 0, 0))
    cam = bpy.context.active_object
    cam.data.sensor_fit = 'VERTICAL'; cam.data.angle_y = math.radians(28.0)
    sc.camera = cam

    if sun_e > 0:
        ld = bpy.data.lights.new("Sun", type='SUN'); ld.energy = sun_e; ld.angle = 0.0
        lo = bpy.data.objects.new("Sun", ld); bpy.context.collection.objects.link(lo)
        lo.rotation_euler = mathutils.Vector((0, -1, 0)).to_track_quat('Z', 'Y').to_euler()

    bpy.ops.mesh.primitive_cube_add(size=2.0, location=(0, 0, 0))
    obj = bpy.context.active_object
    mat = bpy.data.materials.new("PV"); mat.use_nodes = True; nt = mat.node_tree; nt.nodes.clear()
    om = nt.nodes.new("ShaderNodeOutputMaterial")
    pv = nt.nodes.new("ShaderNodeVolumePrincipled")
    pv.inputs["Color"].default_value = (*color, 1.0)
    pv.inputs["Density"].default_value = dens
    pv.inputs["Anisotropy"].default_value = aniso
    pv.inputs["Absorption Color"].default_value = (*abs_col, 1.0)
    pv.inputs["Emission Strength"].default_value = em_str
    pv.inputs["Emission Color"].default_value = (*em_col, 1.0)
    pv.inputs["Blackbody Intensity"].default_value = bb_int
    pv.inputs["Blackbody Tint"].default_value = (*bb_tint, 1.0)
    pv.inputs["Temperature"].default_value = temp_k
    nt.links.new(pv.outputs["Volume"], om.inputs["Volume"])
    obj.data.materials.append(mat)

    out = os.path.join(r"{td}", f"{{name}}.exr")
    sc.render.filepath = out
    bpy.ops.render.render(write_still=True)
    px = bpy.data.images.load(out).pixels[:]
    a = [0.0, 0.0, 0.0]
    for dy in range(4):
        for dx in range(4):
            i = ((14 + dy) * 32 + (14 + dx)) * 4
            for c in range(3): a[c] += float(px[i + c])
    return [v / 16.0 for v in a]

res = {{
    "pv_scatter_absorb_sun": run_one("pv0", 0.8, (0.6, 0.8, 0.5), (0.2, 0.4, 0.9), 0.3, 0.0, (1.0, 1.0, 1.0), 0.0, (1.0, 1.0, 1.0), 1000.0, 3.0),
    "pv_emission_with_extinction": run_one("pv1", 0.6, (0.7, 0.7, 0.7), (0.2, 0.2, 0.2), 0.0, 0.45, (0.9, 0.4, 0.2), 0.0, (1.0, 1.0, 1.0), 1000.0, 0.0),
    "pv_blackbody_2500k": run_one("pv2", 0.0, (1.0, 1.0, 1.0), (0.0, 0.0, 0.0), 0.0, 0.0, (1.0, 1.0, 1.0), 1.0, (1.0, 0.9, 0.8), 2500.0, 0.0),
}}
print("BL_W200:" + json.dumps(res))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", ps],
                            capture_output=True, text=True)
        if bl.returncode != 0:
            print("BL_STDERR:", bl.stderr[-2000:], file=sys.stderr)
            sys.exit(bl.returncode)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W200:")][0]
        bl_data = json.loads(bl_line.split("BL_W200:", 1)[1])

        ae = subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave200_principled_vol_and_bench", "--quiet"],
            cwd=ROOT, capture_output=True, text=True,
        )
        if ae.returncode != 0:
            print("AE_STDERR:", ae.stderr[-3000:], file=sys.stderr)
            sys.exit(ae.returncode)
        ae_data = json.loads(ae.stdout.strip())

        checks = []
        for k, tol in [
            ("pv_scatter_absorb_sun", 0.02),
            ("pv_emission_with_extinction", 0.02),
            ("pv_blackbody_2500k", 0.03),
        ]:
            err = max(abs(ae_data[k][i] - bl_data[k][i]) for i in range(3))
            checks.append({"name": f"cycles_vulkan_{k}", "passed": err < tol, "max_err": err, "tol": tol, "blender": bl_data[k], "aether": ae_data[k]})
        b = ae_data["bench"]
        bench_ok = bool(b["pick_center_hit"] and b["mv_nonzero"] and b["tris"] >= 100000)
        checks.append({"name": "gpu_rx6600_1080p_100k_and_eevee_10f", "passed": bench_ok, "max_err": 0.0 if bench_ok else 1.0, "tol": 0.0, "bench": b})
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {
            "wave": 200,
            "blender": "5.2.2 LTS d13f752e3b9c",
            "passed": passed,
            "failed": failed,
            "bench": b,
            "checks": checks,
        }
        out_p = os.path.join(ROOT, "mapping", "wave200_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
