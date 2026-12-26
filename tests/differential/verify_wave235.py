"""Wave 235: Differential parity test — Pure-Rust Nishita physical sky
(multiple_scattering + single_scattering + sun disc limb darkening + altitude/ozone/aerosol)
vs Blender 5.2.2 LTS Cycles ShaderNodeTexSky."""
import json
import math
import os
import struct
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"


def dir_from_elev_az(elev_deg, az_deg):
    e = math.radians(elev_deg)
    a = math.radians(az_deg)
    return [math.cos(e) * math.cos(a), math.cos(e) * math.sin(a), math.sin(e)]


def sun_dir_for(elev_deg, rot_deg):
    e = math.radians(elev_deg)
    r = (2.0 * math.pi - (math.radians(rot_deg) % (2.0 * math.pi))) % (2.0 * math.pi)
    t = e - math.pi * 0.5
    p = r - math.pi * 0.5
    return [math.sin(t) * math.cos(p), math.sin(t) * math.sin(p), math.cos(t)]


def run_aether():
    env = os.environ.copy()
    cargo_home = ROOT / "target" / "cargo-home"
    if (cargo_home / "registry").exists():
        env["CARGO_HOME"] = str(cargo_home)
    env["TMP"] = env["TEMP"] = str(ROOT / "tests")
    res = subprocess.run(
        ["cargo", "run", "-p", "aether_render", "--example", "wave235_sky_nishita", "--quiet"],
        cwd=ROOT, env=env, capture_output=True, text=True, check=True,
    )
    return json.loads(res.stdout.strip().splitlines()[-1])


def read_hdr_rgb_at(path, x, y):
    """Reads Blender Radiance HDR or raw F32EXR? Use PNG? No, Radiance HDR/EXR float via Blender bpy image pixel dump!"""
    raise NotImplementedError


def run_blender(cases):
    probe = r"""
import bpy, json, sys, math
args = json.loads(open(sys.argv[-1], 'r', encoding='utf-8').read())
sc = bpy.context.scene
sc.render.engine = 'CYCLES'
sc.cycles.device = 'CPU'
sc.cycles.samples = 1
sc.cycles.use_adaptive_sampling = False
sc.cycles.use_denoising = False
sc.render.resolution_x = 16
sc.render.resolution_y = 16
sc.render.resolution_percentage = 100
sc.view_settings.view_transform = 'Raw'
sc.view_settings.exposure = 0.0
sc.view_settings.look = 'None'

# Place one ortho camera hitting a flat emitter plane with exact direction baked into CombineXYZ -> Sky
for ob in list(bpy.data.objects):
    bpy.data.objects.remove(ob, do_unlink=True)
bpy.ops.mesh.primitive_plane_add(size=4.0, location=(0, 0, 0))
plane = bpy.context.object
mat = bpy.data.materials.new("sky_probe")
mat.use_nodes = True
plane.data.materials.append(mat)
nt = mat.node_tree
bpy.ops.object.camera_add(location=(0, 0, 5))
cam = bpy.context.object
cam.data.type = 'ORTHO'
cam.data.ortho_scale = 2.0
sc.camera = cam

# Discover valid sky_type enum identifiers in Blender 5.2.2 LTS
sky_enums = [it.identifier for it in bpy.types.ShaderNodeTexSky.bl_rna.properties['sky_type'].enum_items]

out = {"sky_enums": sky_enums, "results": {}}
sc.render.image_settings.file_format = 'OPEN_EXR'
sc.render.image_settings.color_depth = '32'
tmp_hdr = args["tmp_hdr"]
sc.render.filepath = tmp_hdr
for c in args["cases"]:
    if c["sun_disc"]:
        # Blender 5.2.2 disables Vector input on ShaderNodeTexSky when sun_disc=True (node_shader_tex_sky.cc:327).
        # Sample the sun disc center directly via a telephoto World camera aimed at c["dir"].
        plane.hide_render = True
        w = bpy.data.worlds.get("w235_sun") or bpy.data.worlds.new("w235_sun")
        sc.world = w
        wnt = w.node_tree
        wnt.nodes.clear()
        wo = wnt.nodes.new('ShaderNodeOutputWorld')
        wbg = wnt.nodes.new('ShaderNodeBackground')
        n_sky = wnt.nodes.new('ShaderNodeTexSky')
        n_sky.sky_type = c["sky_type"]
        n_sky.sun_disc = True
        n_sky.sun_size = c["sun_size"]
        n_sky.sun_intensity = c["sun_intensity"]
        n_sky.sun_elevation = c["sun_elevation"]
        n_sky.sun_rotation = c["sun_rotation"]
        n_sky.altitude = c["altitude"]
        n_sky.air_density = c["air_density"]
        n_sky.aerosol_density = c["aerosol_density"]
        n_sky.ozone_density = c["ozone_density"]
        wnt.links.new(n_sky.outputs['Color'], wbg.inputs['Color'])
        wnt.links.new(wbg.outputs['Background'], wo.inputs['Surface'])
        from mathutils import Vector
        sc.render.resolution_x = 15
        sc.render.resolution_y = 15
        cam.location = (0, 0, 0)
        cam.data.type = 'PERSP'
        cam.data.lens = 500.0
        cam.rotation_euler = Vector(c["dir"]).to_track_quat('-Z', 'Y').to_euler()
        bpy.ops.render.render(write_still=True)
        img = bpy.data.images.load(tmp_hdr, check_existing=False)
        px = list(img.pixels)
        wpx = img.size[0]
        # Pixel (7,7) is dead-center of 15x15; Cycles jitter at 500mm lens stays well inside the sun disc core.
        idx = (7 * wpx + 7) * 4
        out["results"][c["name"]] = [px[idx], px[idx + 1], px[idx + 2]]
        bpy.data.images.remove(img)
        continue
    plane.hide_render = False
    sc.render.resolution_x = 16
    sc.render.resolution_y = 16
    cam.location = (0, 0, 5)
    cam.data.type = 'ORTHO'
    cam.data.ortho_scale = 2.0
    cam.rotation_euler = (0, 0, 0)
    nt.nodes.clear()
    n_out = nt.nodes.new('ShaderNodeOutputMaterial')
    n_em = nt.nodes.new('ShaderNodeEmission')
    n_sky = nt.nodes.new('ShaderNodeTexSky')
    n_vec = nt.nodes.new('ShaderNodeCombineXYZ')
    n_sky.sky_type = c["sky_type"]
    n_sky.sun_disc = c["sun_disc"]
    n_sky.sun_size = c["sun_size"]
    n_sky.sun_intensity = c["sun_intensity"]
    n_sky.sun_elevation = c["sun_elevation"]
    n_sky.sun_rotation = c["sun_rotation"]
    n_sky.altitude = c["altitude"]
    n_sky.air_density = c["air_density"]
    n_sky.aerosol_density = c["aerosol_density"]
    n_sky.ozone_density = c["ozone_density"]
    n_vec.inputs[0].default_value = c["dir"][0]
    n_vec.inputs[1].default_value = c["dir"][1]
    n_vec.inputs[2].default_value = c["dir"][2]
    vec_sock = n_sky.inputs.get('Vector') or (n_sky.inputs[0] if len(n_sky.inputs) > 0 else None)
    if vec_sock is None:
        raise RuntimeError(f"No Vector socket on {c['name']} ({c['sky_type']}, sun_disc={c['sun_disc']}): {[s.name for s in n_sky.inputs]}")
    nt.links.new(n_vec.outputs[0], vec_sock)
    nt.links.new(n_sky.outputs['Color'], n_em.inputs['Color'])
    nt.links.new(n_em.outputs['Emission'], n_out.inputs['Surface'])
    bpy.ops.render.render(write_still=True)
    img = bpy.data.images.load(tmp_hdr, check_existing=False)
    px = list(img.pixels)
    w = img.size[0]
    idx = (8 * w + 8) * 4
    out["results"][c["name"]] = [px[idx], px[idx + 1], px[idx + 2]]
    bpy.data.images.remove(img)

open(args["out_json"], 'w', encoding='utf-8').write(json.dumps(out))
"""
    fd_py, py_path = tempfile.mkstemp(prefix="w235_", suffix=".py", dir=ROOT / "tests")
    fd_in, in_path = tempfile.mkstemp(prefix="w235_in_", suffix=".json", dir=ROOT / "tests")
    fd_out, out_path = tempfile.mkstemp(prefix="w235_out_", suffix=".json", dir=ROOT / "tests")
    fd_hdr, hdr_path = tempfile.mkstemp(prefix="w235_", suffix=".exr", dir=ROOT / "tests")
    os.close(fd_py); os.close(fd_in); os.close(fd_out); os.close(fd_hdr)
    try:
        Path(py_path).write_text(probe, encoding="utf-8")
        Path(in_path).write_text(json.dumps({"cases": cases, "tmp_hdr": hdr_path, "out_json": out_path}), encoding="utf-8")
        res = subprocess.run(
            [BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", py_path, "--", in_path],
            capture_output=True, text=True, check=False,
        )
        if res.returncode != 0:
            raise RuntimeError(f"Blender failed (rc={res.returncode}):\n{res.stderr}\n{res.stdout[-2000:]}")
        return json.loads(Path(out_path).read_text(encoding="utf-8"))
    finally:
        for p in (py_path, in_path, out_path, hdr_path):
            try:
                os.remove(p)
            except OSError:
                pass


def main():
    elev = math.radians(25.0)
    rot = math.radians(35.0)
    base_ms = dict(
        sky_type="MULTIPLE_SCATTERING",
        sun_disc=True,
        sun_size=math.radians(1.5),
        sun_intensity=0.8,
        sun_elevation=elev,
        sun_rotation=rot,
        altitude=1200.0,
        air_density=1.1,
        aerosol_density=1.4,
        ozone_density=1.5,
    )
    base_ms_nodisc = dict(base_ms, sun_disc=False)
    base_ss = dict(
        sky_type="SINGLE_SCATTERING",
        sun_disc=False,
        sun_size=math.radians(1.5),
        sun_intensity=0.8,
        sun_elevation=elev,
        sun_rotation=rot,
        altitude=500.0,
        air_density=1.0,
        aerosol_density=1.2,
        ozone_density=1.3,
    )
    base_ss_disc = dict(
        sky_type="SINGLE_SCATTERING",
        sun_disc=True,
        sun_size=math.radians(2.0),
        sun_intensity=0.6,
        sun_elevation=math.radians(35.0),
        sun_rotation=math.radians(120.0),
        altitude=2500.0,
        air_density=0.9,
        aerosol_density=0.8,
        ozone_density=1.1,
    )
    base_ms_high = dict(
        base_ms,
        sun_disc=False,
        sun_elevation=math.radians(5.0),
        sun_rotation=math.radians(200.0),
        altitude=12000.0,
        air_density=1.0,
        aerosol_density=0.5,
        ozone_density=2.0,
    )
    cases = [
        dict(base_ms_nodisc, name="ms_zenith", dir=[0.0, 0.0, 1.0]),
        dict(base_ms_nodisc, name="ms_horizon", dir=dir_from_elev_az(5.0, 140.0)),
        dict(base_ms_nodisc, name="ms_near_sun", dir=dir_from_elev_az(25.0, 50.0)),
        dict(base_ms_nodisc, name="ms_below_horizon", dir=dir_from_elev_az(-10.0, 220.0)),
        dict(base_ms, name="ms_sun_disc", dir=sun_dir_for(25.0, 35.0)),
        dict(base_ms_high, name="ms_high_alt_sunset", dir=dir_from_elev_az(8.0, 250.0)),
        dict(base_ss, name="ss_zenith", dir=[0.0, 0.0, 1.0]),
        dict(base_ss, name="ss_horizon", dir=dir_from_elev_az(6.0, 110.0)),
        dict(base_ss, name="ss_below_horizon", dir=dir_from_elev_az(-12.0, 20.0)),
        dict(base_ss_disc, name="ss_sun_disc", dir=sun_dir_for(35.0, 120.0)),
    ]

    aether = run_aether()
    bl_data = run_blender(cases)
    bl = bl_data["results"]

    results = []
    passed = 0
    for c in cases:
        n = c["name"]
        a = aether[n]
        b = bl[n]
        max_abs = max(abs(a[i] - b[i]) for i in range(3))
        max_rel = max(abs(a[i] - b[i]) / max(abs(b[i]), 1e-6) for i in range(3))
        # Exact float32 EXR reference: tight tolerance covers minor f32 transcendental / matrix rounding
        ok = (max_abs <= 1e-4) or (max_rel <= 2e-3)
        if ok:
            passed += 1
        results.append({
            "name": n,
            "aether": a,
            "blender": b,
            "max_abs": max_abs,
            "max_rel": max_rel,
            "tolerance": "abs<=1e-4 or rel<=2e-3 (OpenEXR f32 reference)",
            "pass": ok,
        })
        print(f"[{'PASS' if ok else 'FAIL'}] {n}: a={[round(x,5) for x in a]} b={[round(x,5) for x in b]} max_abs={max_abs:.6g} max_rel={max_rel:.6g}")

    report = {
        "wave": 235,
        "blender_version": "5.2.2 LTS",
        "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
        "blender_sky_enums": bl_data["sky_enums"],
        "total": len(results),
        "passed": passed,
        "failed": len(results) - passed,
        "tests": results,
    }
    out_file = ROOT / "mapping" / "wave235_parity_report.json"
    out_file.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(f"Summary: {passed}/{len(results)} PASS -> {out_file}")
    raise SystemExit(0 if passed == len(results) else 1)


if __name__ == "__main__":
    main()
