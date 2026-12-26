"""Check Track Position from a temporary synthetic tracking sequence in the real compositor."""
import hashlib, json, os, struct, subprocess, sys, tempfile, zlib
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
CACHE=ROOT/"target/codex_comp/codex_track_reference.json"
BODY=r"""
import bpy,json,pathlib
d=pathlib.Path(__file__).parent
assert bpy.app.version==(5,2,2) and bpy.app.build_hash.decode()=="d13f752e3b9c"
clip=bpy.data.movieclips.load(str(d/"track001.png"));clip.frame_start=10
cam=clip.tracking.objects[0];track=cam.tracks.new(name="Fixture",frame=1)
assert tuple(clip.size)==(32,16)
for f,xy,mute in [(1,(.125,.25),True),(2,(.25,.5),False),(3,(.75,.625),False),(5,(.375,.875),False),(6,(.875,.125),True)]:
 m=track.markers.find_frame(f,exact=True)
 if m is None:m=track.markers.insert_frame(f,co=xy)
 m.co=xy;m.mute=mute
sc=bpy.context.scene;sc.render.engine="CYCLES";sc.cycles.samples=1;sc.cycles.device="CPU"
sc.render.compositor_device="CPU";sc.render.threads_mode="FIXED";sc.render.threads=1
sc.render.resolution_x=sc.render.resolution_y=16;sc.render.resolution_percentage=100
sc.render.image_settings.file_format="OPEN_EXR";sc.render.image_settings.color_mode="RGBA";sc.render.image_settings.color_depth="32"
sc.render.film_transparent=True;sc.view_settings.view_transform="Raw"
tree=bpy.data.node_groups.new("Tracking fixture","CompositorNodeTree");sc.compositing_node_group=tree
tree.interface.new_socket("Image",in_out="OUTPUT",socket_type="NodeSocketColor")
node=tree.nodes.new("CompositorNodeTrackPos");node.clip=clip;node.tracking_object=cam.name;node.track_name=track.name
sep=tree.nodes.new("CompositorNodeCombineColor");sep.mode="RGB"
tree.links.new(node.outputs["X"],sep.inputs[0]);tree.links.new(node.outputs["Y"],sep.inputs[1]);sep.inputs[3].default_value=1
out=tree.nodes.new("NodeGroupOutput");q=tree.links.new(sep.outputs[0],out.inputs[0])
path=d/"out.exr";sc.render.filepath=str(path)
def render(sock):
 global q
 tree.links.remove(q);q=tree.links.new(sock,out.inputs[0]);bpy.ops.render.render(write_still=True)
 im=bpy.data.images.load(str(path),check_existing=False);im.alpha_mode="CHANNEL_PACKED";p=list(im.pixels[:4]);bpy.data.images.remove(im);return p
cases={}
for f in [9,10,11,12,13,14,15,17]:
 sc.frame_set(f)
 for idx,(mode,spec) in enumerate([("Absolute",0),("Relative Start",0),("Relative Frame",11),("Absolute Frame",12)]):
  node.inputs["Mode"].default_value=mode;node.inputs["Frame"].default_value=spec
  pos=render(sep.outputs[0]);vel=render(node.outputs["Speed"])
  cases[f"{f}_{idx}"]=pos[:2]+vel
(d/"ref.json").write_text(json.dumps(cases,allow_nan=False))
"""

def main():
 stamp=hashlib.sha256((BODY+str(BLENDER.stat().st_mtime_ns)).encode()).hexdigest()
 if "--use-reference" in sys.argv:
  data=json.loads(CACHE.read_text());assert data["stamp"]==stamp;refs=data["ref"]
 else:
  with tempfile.TemporaryDirectory(prefix="codex_track_",dir=ROOT/"tests") as tmp:
   d=Path(tmp);s=d/"codex_track_probe.py"
   # Small synthetic grayscale PNGs; no footage or external I/O dependencies.
   def chunk(key,b):return struct.pack(">I",len(b))+key+b+struct.pack(">I",zlib.crc32(key+b))
   png=b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",32,16,8,0,0,0,0))+chunk(b"IDAT",zlib.compress(bytes(33*16)))+chunk(b"IEND",b"")
   try:
    for i in range(1,13):(d/f"track{i:03}.png").write_bytes(png)
    s.write_text(BODY,encoding="utf-8")
    subprocess.run([str(BLENDER),"--background","--factory-startup","--python-exit-code","1","--python",str(s)],check=True)
    refs=json.loads((d/"ref.json").read_text())
   finally:s.unlink(missing_ok=True)
 if "--reference-only" in sys.argv:
  CACHE.write_text(json.dumps({"stamp":stamp,"ref":refs},allow_nan=False));return 0
 cmd=["cargo","run","-j","1","--locked","--offline","--target-dir","target/codex_comp","-p","aether_compositor","--example","codex_track_position"]
 mode="cargo"
 if "--rust-exe" in sys.argv:
  exe=Path(sys.argv[sys.argv.index("--rust-exe")+1]).resolve();exe.relative_to((ROOT/"target/codex_comp").resolve())
  cmd=[str(exe)];mode="rustc-direct SHA256 "+hashlib.sha256(exe.read_bytes()).hexdigest()
 run=subprocess.run(cmd,cwd=ROOT,text=True,stdout=subprocess.PIPE,check=True)
 vals={k:list(map(float,v)) for k,*v in (l.split() for l in run.stdout.splitlines())}
 assert set(vals)==set(refs) and len(vals)==32 and all(len(p)==6 for p in list(vals.values())+list(refs.values()))
 cases=[]
 for k,v in vals.items():
  expected=refs[k]
  err=max(abs(x-y) for x,y in zip(v,expected))
  cases.append(dict(case=k,status="PASS" if v==expected else "FAIL",max_abs_error=err,actual=v,expected=expected))
 report=dict(rust_execution=mode,reference="Blender 5.2.2 LTS CPU d13f752e3b9c",tolerance=0.0,passed=sum(c["status"]=="PASS" for c in cases),cases=cases)
 (ROOT/"mapping/codex_track_position_parity_report.json").write_text(json.dumps(report,indent=2,allow_nan=False)+"\n",encoding="utf-8")
 print(report["passed"],"/",len(cases),"worst",max(x["max_abs_error"] for x in cases))
 return int(report["passed"]!=len(cases))
if __name__=="__main__":sys.exit(main())