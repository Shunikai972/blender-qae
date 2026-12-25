"""Blender 5.2.2 LTS round-trip parity suite for Wave 87 standalone template-free full .blend scene."""
from live_blender import live, ROOT, report
from pathlib import Path
import subprocess
import tempfile

with tempfile.TemporaryDirectory(dir=ROOT / 'tests') as tmp:
    subprocess.check_call(['cargo', 'run', '--quiet', '-p', 'aether_dna', '--example', 'scene87', '--', tmp], cwd=ROOT)
    checks = {}
    for label, fname in [('full_raw_blend', 'full_raw.blend'), ('full_zstd_blend', 'full_zstd.blend')]:
        path = str(Path(tmp) / fname)
        res = live(f"path = {path!r}\n" + """
bpy.ops.wm.open_mainfile(filepath=path, load_ui=False, use_scripts=False)
sc = bpy.context.scene
obs = {o.name: o for o in sc.objects}
hero = obs['Hero']
orb = obs['Orb']
cam = obs['MainCam']
sun = obs['KeySun']
deps = bpy.context.evaluated_depsgraph_get()
ev_hero = hero.evaluated_get(deps)
ev_m = ev_hero.to_mesh()
ev_v, ev_f = len(ev_m.vertices), len(ev_m.polygons)
ev_hero.to_mesh_clear()
out = dict(
    fps=sc.render.fps,
    collections=sorted([c.name for c in bpy.data.collections]),
    hero_parent=hero.parent.name if hero.parent else None,
    orb_parent=orb.parent.name if orb.parent else None,
    orb_world_loc=list(orb.matrix_world.translation),
    hero_src_vf=[len(hero.data.vertices), len(hero.data.polygons)],
    hero_eval_vf=[ev_v, ev_f],
    hero_mods=[(m.name, m.type) for m in hero.modifiers],
    hero_mat=hero.data.materials[0].name if hero.data.materials else None,
    hero_mat_metal=hero.data.materials[0].metallic if hero.data.materials else None,
    hero_mat_rough=hero.data.materials[0].roughness if hero.data.materials else None,
    orb_mat=orb.data.materials[0].name if orb.data.materials else None,
    cam_lens=cam.data.lens,
    active_cam=sc.camera.name if sc.camera else None,
    sun_type=sun.data.type,
    sun_energy=sun.data.energy,
)
print('RESULT:' + json.dumps(out))
""")
        ok = (
            res['fps'] == 30
            and res['collections'] == ['Props', 'Rig']
            and res['orb_parent'] == 'Hero'
            and abs(res['orb_world_loc'][0] - 1.0) < 1e-5
            and abs(res['orb_world_loc'][2] - 3.0) < 1e-5
            and res['hero_src_vf'] == [8, 6]
            and res['hero_eval_vf'][0] > 8  # live Bevel + Subsurf evaluated by Blender!
            and res['hero_mods'] == [['HeroBevel', 'BEVEL'], ['HeroSub', 'SUBSURF']]
            and res['hero_mat'] == 'ArmorGold'
            and abs(res['hero_mat_metal'] - 0.9) < 1e-5
            and abs(res['hero_mat_rough'] - 0.25) < 1e-5
            and res['orb_mat'] == 'CrystalBlue'
            and abs(res['cam_lens'] - 35.0) < 1e-5
            and res['active_cam'] == 'MainCam'
            and res['sun_type'] == 'SUN'
            and abs(res['sun_energy'] - 4.5) < 1e-5
        )
        checks[label] = (ok, res)
    report(87, checks)
