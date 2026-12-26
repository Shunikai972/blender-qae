"""Check two independent standalone Rust scene examples in actual Blender; no build and no template."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
ORACLE = r"""
import bpy, json, struct
from pathlib import Path
d = Path(__file__).parent
rows = []
assert bpy.app.version == (5,2,2) and bpy.app.build_hash.decode() == "d13f752e3b9c"
def record(key, actual, expected):
    rows.append(dict(file=file.name, phase=phase, key=key, actual=actual, expected=expected, passed=(actual==expected)))
def point(v): return list(v)
def f32(n): return struct.unpack("<f",struct.pack("<f",n))[0]
def sample(n, key, read, expected):
    bpy.context.scene.frame_set(n)
    dg = bpy.context.evaluated_depsgraph_get()
    record(key+"@"+str(n),read(dg),expected)
prefix, compression, phase = (d/'case.txt').read_text().split()
original=d/(prefix+"_"+compression+".blend")
with original.open("rb") as fp: magic=fp.read(7)
assert (magic==b"BLENDER" if compression=="raw" else magic[:4]==bytes.fromhex("28b52ffd")),magic
file=original if phase=="original" else d/(prefix+"_"+compression+"_back.blend")
bpy.ops.wm.open_mainfile(filepath=str(file),load_ui=False)
if phase=="original": bpy.ops.wm.save_as_mainfile(filepath=str(d/(prefix+"_"+compression+"_back.blend")),compress=True)
try:
  if prefix=="ext101":
      o=bpy.data.objects["Hero"]; rig=bpy.data.objects["Rig101"]
      c=o.constraints["KeepAboveZero"]
      record("constraint", [c.type,c.use_min_z,c.min_z,c.use_max_x,c.max_x,c.influence],["LIMIT_LOCATION",True,0.5,True,4.,1.])
      for n,x in ((1,0.),(11,4.)):
          sample(n,"constrained_XZ",lambda g: [o.evaluated_get(g).matrix_world.translation[i] for i in (0,2)],[x,0.5])
      record("pose_channel_arm_euler",rig.pose.bones["Arm"].rotation_euler.x,0.25)
      t=o.animation_data.nla_tracks["BaseTrack"]; s=t.strips["SlideStrip"]
      record("nla_strip",[s.action.name,s.frame_start,s.frame_end,s.action_frame_start,s.action_frame_end,s.scale,s.repeat],["SlideX",1.,21.,1.,11.,1.,2.])
      record("nla_strip_stored_influence",s.influence,0.5)
      o.animation_data.action=None
      o.location.x=0.
      sample(6,"isolated_NLA_X_at_influence_half",lambda g:o.evaluated_get(g).location.x,2.)
      # Native RNA control using an explicit constant strip influence.
      s.use_animated_influence=True
      s.influence=0.5
      bpy.context.scene.frame_set(5)
      sample(6,"oracle_half_influence",lambda g:o.evaluated_get(g).location.x,2.)
  if prefix=="gp116":
      o=bpy.data.objects["SketchObj"]
      layer=o.data.layers["InkLines"]; fr=layer.frames[0]; drawing=fr.drawing
      record("gp_layer_frame_strokes",[o.type,fr.frame_number,len(drawing.strokes),len(drawing.strokes[0].points)],["GREASEPENCIL",1,1,4])
      ps=drawing.attributes["position"]
      record("gp_positions",[point(p.vector) for p in ps.data],[[0.,0.,0.],[1.,0.,0.],[1.,1.5,0.5],[0.,1.5,0.5]])
      record("gp_radii",[p.value for p in drawing.attributes["radius"].data],[f32(x) for x in (0.05,0.1,0.08,0.03)])
except Exception as e:
  rows.append(dict(file=file.name,phase=phase,key="oracle exception",actual=repr(e),expected=None,passed=False))
(d/"results.json").write_text(json.dumps(rows,indent=2))
"""

def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("--bin-dir",type=Path,default=ROOT/"target/codex_io_dna/debug/examples")
    parser.add_argument("--report",type=Path,default=ROOT/"mapping/codex_full_advanced_after_report.json")
    args=parser.parse_args()
    bins={f"scene{n}":args.bin_dir.resolve()/f"scene{n}.exe" for n in (101,116)}
    with tempfile.TemporaryDirectory(prefix="codex_full_advanced_",dir=ROOT/"tests") as tmp:
        d=Path(tmp); probe=d/"codex_probe.py"
        try:
            for exe in bins.values(): subprocess.run([exe,d],check=True)
            probe.write_text(ORACLE,encoding="utf-8")
            rows=[]
            for prefix in ("ext101","gp116"):
                for mode in ("raw","zstd"):
                    for phase in ("original","blender_resave"):
                        (d/"case.txt").write_text(f"{prefix} {mode} {phase}")
                        subprocess.run([BLENDER,"--background","--factory-startup","--threads","1","--python-exit-code","1","--python",probe],check=True)
                        rows.extend(json.loads((d/"results.json").read_text()))
            for mode in ("raw","zstd"):
                subprocess.run([bins["scene101"],d,d/("ext101_"+mode+"_back.blend")],check=True)
        finally:
            probe.unlink(missing_ok=True)
    assert len(rows)==44, f"Expected 44 comparisons, got {len(rows)}"
    failed=[row for row in rows if not row["passed"]]
    report={"build_hash":"d13f752e3b9c","blender":"5.2.2 LTS","writer_binary_sha256":{n:hashlib.sha256(p.read_bytes()).hexdigest() for n,p in bins.items()},"case_count":len(rows),"failures":len(failed),"cases":rows,"comparison":"Exact (including float32 materialization for GP radii). Inherited Rust executables unless --bin-dir redirected to rebuilt examples."}
    args.report.write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
    print(f"{len(rows)-len(failed)}/{len(rows)} exact")
    for row in failed:print(row)
    if failed:raise SystemExit(1)
if __name__=="__main__":main()
