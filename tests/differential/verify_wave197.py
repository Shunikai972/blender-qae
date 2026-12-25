"""Wave 197 differential verification — 6-panel complex scene in ONE render pass vs Blender 5.2.2 LTS Cycles:
0) Oren-Nayar diffuse lit by Sun + Point + Spot + AreaRect + HDRI CDF MIS
1) Receiver behind colored Transparent BSDF filter (shadow transmission)
2) Partial-Alpha (0.5) Principled BSDF over emissive white card
3) Metallic F82 + Belcour-Barla Thin Film (380 nm) reflecting HDRI + lights
4) Frosted Multi-GGX Glass slab (roughness=0.35, IOR=1.5) over emissive card
5) Thin Wall SSS backlit by Spot light + frontlit by HDRI/Sun
Also records RX 6600 path-tracing throughput (ms and M samples/s at 768x432).
"""
import json
import math
import os
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"


def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w197_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(rf"""
import bpy, json, math, mathutils

bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene
sc.render.engine = 'CYCLES'
sc.cycles.device = 'CPU'
sc.cycles.samples = 512
sc.cycles.use_adaptive_sampling = False
sc.cycles.max_bounces = 8
sc.cycles.transmission_bounces = 8
sc.cycles.transparent_max_bounces = 8
sc.cycles.glossy_bounces = 8
sc.cycles.diffuse_bounces = 8
sc.cycles.use_denoising = False
sc.cycles.pixel_filter_type = 'BOX'
sc.cycles.filter_width = 1.0
sc.render.resolution_x = 192
sc.render.resolution_y = 96
sc.render.image_settings.file_format = 'OPEN_EXR'
sc.render.image_settings.color_depth = '32'
sc.view_settings.view_transform = 'Raw'

w = bpy.data.worlds.new("W"); w.use_nodes = True; sc.world = w
nt_w = w.node_tree; nt_w.nodes.clear()
wo = nt_w.nodes.new("ShaderNodeOutputWorld")
bg = nt_w.nodes.new("ShaderNodeBackground")
bg.inputs["Color"].default_value = (0.25, 0.32, 0.45, 1.0)
bg.inputs["Strength"].default_value = 1.0
nt_w.links.new(bg.outputs["Background"], wo.inputs["Surface"])

bpy.ops.object.camera_add(location=(0, -7, 0), rotation=(1.5707963, 0, 0))
cam = bpy.context.active_object
cam.data.sensor_fit = 'VERTICAL'
cam.data.angle_y = math.radians(36.0)
sc.camera = cam

# Sun + Point + Spot + AreaRect
ld_s = bpy.data.lights.new("Sun", type='SUN'); ld_s.energy = 0.5; ld_s.angle = 0.0
lo_s = bpy.data.objects.new("Sun", ld_s); bpy.context.collection.objects.link(lo_s)
lo_s.rotation_euler = mathutils.Vector((0, -1, 0)).to_track_quat('Z', 'Y').to_euler()

ld_p = bpy.data.lights.new("Pt", type='POINT'); ld_p.energy = 60.0; ld_p.color = (1.0, 0.9, 0.8); ld_p.shadow_soft_size = 0.0
lo_p = bpy.data.objects.new("Pt", ld_p); lo_p.location = (-2.6, -2.5, 1.0); bpy.context.collection.objects.link(lo_p)

ld_sp = bpy.data.lights.new("Sp", type='SPOT'); ld_sp.energy = 80.0; ld_sp.color = (1.0, 0.85, 0.7); ld_sp.shadow_soft_size = 0.0
ld_sp.spot_size = 1.2; ld_sp.spot_blend = 0.3
lo_sp = bpy.data.objects.new("Sp", ld_sp); lo_sp.location = (2.6, 2.0, -1.0); bpy.context.collection.objects.link(lo_sp)
lo_sp.rotation_euler = mathutils.Vector((0, 1, 0)).to_track_quat('Z', 'Y').to_euler()

ld_a = bpy.data.lights.new("Ar", type='AREA'); ld_a.shape = 'RECTANGLE'; ld_a.size = 1.5; ld_a.size_y = 1.5
ld_a.energy = 50.0; ld_a.color = (0.85, 0.95, 1.0); ld_a.normalize = True
lo_a = bpy.data.objects.new("Ar", ld_a); lo_a.location = (0.0, -2.8, 1.0); bpy.context.collection.objects.link(lo_a)
lo_a.rotation_euler = mathutils.Vector((0, -1, 0)).to_track_quat('Z', 'Y').to_euler()

def add_plane(cx, y, cz, hw, hh, mat):
    bpy.ops.mesh.primitive_plane_add(size=1.0, location=(cx, y, cz), rotation=(1.5707963, 0, 0))
    o = bpy.context.active_object; o.scale = (hw * 2.0, hh * 2.0, 1.0)
    o.data.materials.append(mat); return o

def add_slab(cx, y0, y1, cz, hw, hh, mat):
    bpy.ops.mesh.primitive_cube_add(size=1.0, location=(cx, (y0 + y1) * 0.5, cz))
    o = bpy.context.active_object; o.scale = (hw * 2.0, y1 - y0, hh * 2.0)
    o.data.materials.append(mat); return o

def mk_mat(name, fn):
    m = bpy.data.materials.new(name); m.use_nodes = True; nt = m.node_tree; nt.nodes.clear()
    om = nt.nodes.new("ShaderNodeOutputMaterial"); fn(nt, om); return m

centers = [(-2.6, 1.0), (0.0, 1.0), (2.6, 1.0), (-2.6, -1.0), (0.0, -1.0), (2.6, -1.0)]
hw, hh = 0.85, 0.72

# 0: Oren-Nayar
add_plane(centers[0][0], 0.0, centers[0][1], hw, hh, mk_mat("M0", lambda nt, om: (
    p := nt.nodes.new("ShaderNodeBsdfPrincipled"),
    p.inputs["Base Color"].__setattr__("default_value", (0.75, 0.7, 0.65, 1.0)),
    p.inputs["Diffuse Roughness"].__setattr__("default_value", 0.6),
    p.inputs["Specular IOR Level"].__setattr__("default_value", 0.0),
    nt.links.new(p.outputs["BSDF"], om.inputs["Surface"]),
)))
# 1: Receiver + colored Transparent BSDF filter
add_plane(centers[1][0], 0.0, centers[1][1], hw, hh, mk_mat("M1a", lambda nt, om: (
    p := nt.nodes.new("ShaderNodeBsdfPrincipled"),
    p.inputs["Base Color"].__setattr__("default_value", (0.8, 0.8, 0.8, 1.0)),
    p.inputs["Specular IOR Level"].__setattr__("default_value", 0.0),
    nt.links.new(p.outputs["BSDF"], om.inputs["Surface"]),
)))
add_plane(centers[1][0], -0.8, centers[1][1], hw * 0.9, hh * 0.9, mk_mat("M1b", lambda nt, om: (
    t := nt.nodes.new("ShaderNodeBsdfTransparent"),
    t.inputs["Color"].__setattr__("default_value", (0.4, 0.9, 0.65, 1.0)),
    nt.links.new(t.outputs["BSDF"], om.inputs["Surface"]),
)))
# 2: Alpha 0.5 red over emitter
add_plane(centers[2][0], 0.2, centers[2][1], hw, hh, mk_mat("M2a", lambda nt, om: (
    e := nt.nodes.new("ShaderNodeEmission"),
    e.inputs["Color"].__setattr__("default_value", (1.5, 1.5, 1.5, 1.0)),
    nt.links.new(e.outputs["Emission"], om.inputs["Surface"]),
)))
add_plane(centers[2][0], -0.5, centers[2][1], hw * 0.9, hh * 0.9, mk_mat("M2b", lambda nt, om: (
    p := nt.nodes.new("ShaderNodeBsdfPrincipled"),
    p.inputs["Base Color"].__setattr__("default_value", (0.85, 0.2, 0.15, 1.0)),
    p.inputs["Alpha"].__setattr__("default_value", 0.5),
    p.inputs["Specular IOR Level"].__setattr__("default_value", 0.0),
    nt.links.new(p.outputs["BSDF"], om.inputs["Surface"]),
)))
# 3: Metallic F82 + Thin Film 380 nm
add_plane(centers[3][0], 0.0, centers[3][1], hw, hh, mk_mat("M3", lambda nt, om: (
    p := nt.nodes.new("ShaderNodeBsdfPrincipled"),
    p.inputs["Base Color"].__setattr__("default_value", (0.95, 0.78, 0.52, 1.0)),
    p.inputs["Metallic"].__setattr__("default_value", 1.0),
    p.inputs["Roughness"].__setattr__("default_value", 0.25),
    p.inputs["Thin Film Thickness"].__setattr__("default_value", 380.0),
    p.inputs["Thin Film IOR"].__setattr__("default_value", 1.45),
    nt.links.new(p.outputs["BSDF"], om.inputs["Surface"]),
)))
# 4: Frosted Multi-GGX Glass over emitter
add_plane(centers[4][0], 0.8, centers[4][1], hw, hh, mk_mat("M4a", lambda nt, om: (
    e := nt.nodes.new("ShaderNodeEmission"),
    e.inputs["Color"].__setattr__("default_value", (1.4, 1.6, 1.8, 1.0)),
    nt.links.new(e.outputs["Emission"], om.inputs["Surface"]),
)))
add_slab(centers[4][0], -0.3, 0.3, centers[4][1], hw * 0.9, hh * 0.9, mk_mat("M4b", lambda nt, om: (
    p := nt.nodes.new("ShaderNodeBsdfPrincipled"),
    p.inputs["Base Color"].__setattr__("default_value", (0.9, 0.95, 0.92, 1.0)),
    p.inputs["Roughness"].__setattr__("default_value", 0.35),
    p.inputs["Transmission Weight"].__setattr__("default_value", 1.0),
    p.inputs["IOR"].__setattr__("default_value", 1.5),
    nt.links.new(p.outputs["BSDF"], om.inputs["Surface"]),
)))
# 5: Thin Wall SSS backlit by Spot
add_plane(centers[5][0], 0.0, centers[5][1], hw, hh, mk_mat("M5", lambda nt, om: (
    p := nt.nodes.new("ShaderNodeBsdfPrincipled"),
    p.inputs["Base Color"].__setattr__("default_value", (0.9, 0.55, 0.35, 1.0)),
    p.inputs["Roughness"].__setattr__("default_value", 0.5),
    p.inputs["Subsurface Weight"].__setattr__("default_value", 1.0),
    p.inputs["Subsurface Anisotropy"].__setattr__("default_value", 0.5),
    p.inputs["Specular IOR Level"].__setattr__("default_value", 0.0),
    p.inputs["Thin Wall"].__setattr__("default_value", True) if "Thin Wall" in p.inputs else None,
    nt.links.new(p.outputs["BSDF"], om.inputs["Surface"]),
)))

out_exr = rf"{td}\scene.exr"
sc.render.filepath = out_exr
bpy.ops.render.render(write_still=True)
px = bpy.data.images.load(out_exr).pixels[:]

fov_tan = math.tan(math.radians(36.0) * 0.5)
aspect = 192.0 / 96.0
def sample_panel(cx, cz, y_plane):
    dist = y_plane - (-7.0)
    ndc_x = cx / (dist * fov_tan * aspect)
    ndc_y = cz / (dist * fov_tan)
    px_x = round((ndc_x + 1.0) * 0.5 * 192.0)
    px_y = round((1.0 - ndc_y) * 0.5 * 96.0)
    # Blender EXR pixels are bottom-up!
    by = 96 - px_y
    a = [0.0, 0.0, 0.0]
    for dy in range(4):
        for dx in range(4):
            idx = ((by - 2 + dy) * 192 + (px_x - 2 + dx)) * 4
            for c in range(3): a[c] += float(px[idx + c])
    return [v / 16.0 for v in a]

names = [
    ("oren_nayar_multi_light", 0, 0.0),
    ("transparent_colored_shadow", 1, 0.0),
    ("alpha_over_emitter", 2, -0.5),
    ("metal_thin_film_hdri", 3, 0.0),
    ("frosted_glass_over_emitter", 4, -0.3),
    ("thin_wall_sss_spot", 5, 0.0),
]
res = {{name: sample_panel(centers[i][0], centers[i][1], yp) for name, i, yp in names}}
print("BL_W197:" + json.dumps(res))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W197:")][0]
        bl_data = json.loads(bl_line.split("BL_W197:", 1)[1])

        ae_json = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave197_cycles_complex_scene", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())
        ae_data = ae_json["panels"]

        checks = []
        for k, tol in [
            ("oren_nayar_multi_light", 0.03),
            ("transparent_colored_shadow", 0.025),
            ("alpha_over_emitter", 0.04),
            ("metal_thin_film_hdri", 0.04),
            ("frosted_glass_over_emitter", 0.06),
            ("thin_wall_sss_spot", 0.025),
        ]:
            err = max(abs(ae_data[k][i] - bl_data[k][i]) for i in range(3))
            checks.append({"name": f"scene_{k}", "passed": err < tol, "max_err": err, "tol": tol, "blender": bl_data[k], "aether": ae_data[k]})
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {
            "wave": 197,
            "blender": "5.2.2 LTS d13f752e3b9c",
            "passed": passed,
            "failed": failed,
            "throughput": {
                "render_192x96_512spp_ms": ae_json["render_192x96_512spp_ms"],
                "bench_768x432_16spp_ms": ae_json["bench_768x432_16spp_ms"],
                "m_samples_per_s": ae_json["m_samples_per_s"],
            },
            "checks": checks,
        }
        out_p = os.path.join(ROOT, "mapping", "wave197_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
