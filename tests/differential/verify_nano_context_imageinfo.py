import argparse, json, math, os, pathlib, shutil, subprocess, tempfile
ROOT = pathlib.Path(__file__).resolve().parents[2]
CASES = [(2.0, 3.0), (2.0, -3.0), (-2.0, 3.0), (-2.0, -3.0)]
TOL = 3e-6
PROBE = r'''
import bpy, os, pathlib, json
assert bpy.app.version == (5, 2, 2), bpy.app.version_string
assert bpy.app.build_hash.decode() == "d13f752e3b9c"
D = pathlib.Path(os.environ["NANO_PROBE_DIR"])
s = bpy.context.scene
s.render.engine = "CYCLES"; s.cycles.samples = 1; s.cycles.device = "CPU"
s.cycles.use_adaptive_sampling = False; s.render.compositor_device = "CPU"
s.render.resolution_x = s.render.resolution_y = 8; s.render.resolution_percentage = 100
s.render.image_settings.file_format = "OPEN_EXR"; s.render.image_settings.color_mode = "RGBA"
s.render.image_settings.color_depth = "32"; s.render.film_transparent = True
s.view_settings.view_transform = "Raw"
for obj in list(bpy.data.objects): bpy.data.objects.remove(obj, do_unlink=True)
bpy.ops.object.camera_add(location=(0, 0, 4)); s.camera = bpy.context.object
s.compositing_node_group = bpy.data.node_groups.new("Probe", "CompositorNodeTree")
t = s.compositing_node_group
t.interface.new_socket("Image", in_out="OUTPUT", socket_type="NodeSocketColor")
im = bpy.data.images.new("Fixture", width=4, height=6, float_buffer=True, alpha=True)
im.colorspace_settings.name = "Non-Color"; im.alpha_mode = "CHANNEL_PACKED"
im.pixels.foreach_set([.3, .5, .7, 1.] * 24); im.update()
def run(x, y, out_name):
    t.nodes.clear(); dst = t.nodes.new("NodeGroupOutput")
    inp = t.nodes.new("CompositorNodeImage"); inp.image = im
    scale = t.nodes.new("CompositorNodeScale"); t.links.new(inp.outputs["Image"], scale.inputs["Image"])
    for name, value in [("X", x), ("Y", y)]: scale.inputs[name].default_value = value
    info = t.nodes.new("CompositorNodeImageInfo"); t.links.new(scale.outputs[0], info.inputs["Image"])
    t.links.new(info.outputs[out_name], dst.inputs[0])
    p = D / (str(x) + "_" + str(y) + "_" + out_name + ".exr")
    s.render.filepath = str(p); bpy.ops.render.render(write_still=True)
    out = bpy.data.images.load(str(p), check_existing=False); out.alpha_mode = "CHANNEL_PACKED"
    a = list(out.pixels); bpy.data.images.remove(out); return a[:4]
rows = []
for x, y in [(2., 3.), (2., -3.), (-2., 3.), (-2., -3.)]:
    scale = run(x, y, "Scale"); rotation = run(x, y, "Rotation")
    rows.append([x, y, scale[0], scale[1], rotation[0]])
(D / "reference.json").write_text(json.dumps(rows))
'''
def reference():
    with tempfile.TemporaryDirectory(prefix="nano_imageinfo_") as td:
        probe = pathlib.Path(td) / "probe.py"; probe.write_text(PROBE)
        env = os.environ.copy(); env["NANO_PROBE_DIR"] = td
        blender = os.environ.get("BLENDER") or shutil.which("blender")
        if not blender: raise SystemExit("Set BLENDER or put blender on PATH")
        subprocess.run([blender, "--background", "--factory-startup", "--threads", "2", "--python", str(probe)], check=True, env=env, capture_output=True, text=True)
        return json.loads((pathlib.Path(td) / "reference.json").read_text())
def rust(exe):
    env = os.environ.copy(); cargo_home = ROOT / "target" / "cargo-home"
    if cargo_home.exists(): env["CARGO_HOME"] = str(cargo_home.resolve())
    cmd = [str(exe if exe.is_absolute() else ROOT / exe)] if exe else ["cargo", "run", "--offline", "--target-dir", "target/sub_comp", "-p", "aether_compositor", "--example", "nano_context_imageinfo"]
    p = subprocess.run(cmd, cwd=ROOT, env=env, text=True, capture_output=True)
    if p.returncode: raise SystemExit(p.stderr or p.stdout)
    return json.loads(p.stdout)
def check(rows):
    if not isinstance(rows, list) or len(rows) != len(CASES): raise ValueError("bad row count")
    for row, case in zip(rows, CASES):
        if not isinstance(row, list) or len(row) != 5 or row[:2] != list(case): raise ValueError("bad case order or row length")
        if not all(isinstance(v, (int, float)) and math.isfinite(v) for v in row): raise ValueError("non-finite value")
def main():
    ap = argparse.ArgumentParser(); ap.add_argument("--reference-only", action="store_true"); ap.add_argument("--rust-exe", type=pathlib.Path)
    args = ap.parse_args(); ref = reference(); check(ref)
    if args.reference_only: print(json.dumps(ref)); return
    got = rust(args.rust_exe); check(got); report = []
    for i, (a, b) in enumerate(zip(ref, got)):
        error = max(abs(x - y) for x, y in zip(a, b))
        report.append({"case": i, "input": a[:2], "max_abs_error": error, "ok": error <= TOL})
    ok = all(row["ok"] for row in report); print(json.dumps({"ok": ok, "cases": report}, indent=2))
    if not ok: raise SystemExit(1)
if __name__ == "__main__": main()
