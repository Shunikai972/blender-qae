"""Check the real Rust compositor DAG against Blender 5.2.2's CPU compositor.
Optional --reference-only followed by --use-reference; source, inputs and binary pin cache.
"""
import hashlib, json, math, os, struct, subprocess, sys, tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
CACHE=ROOT/"target/codex_comp/codex_linear_reference.json"
SPACES=["Linear Rec.709","Linear DCI-P3 D65","Linear Rec.2020","Linear CIE-XYZ D65","ACES2065-1","ACEScg"]
# Use representable binary fractions: negatives, primaries, HDR and transparent colors.
PALETTE=[[1.,0.,0.,1.],[0.,1.,0.,1.],[0.,0.,1.,1.],[0.,0.,0.,0.],
         [1.,1.,1.,1.],[1.5,-.25,.25,1.],[-.125,.75,2.,.5],[.25,.5,.75,0.],
         [.03125,1.25,2.5,.75],[-.25,-.125,-.0625,.125]]
PIX=[PALETTE[(x+3*y)%len(PALETTE)] for y in range(16) for x in range(16)]
TOL=3e-6 # Existing W271 absolute comparison criterion for float32 matrix transforms.
BODY=r"""
import bpy,json,pathlib
d=pathlib.Path(__file__).parent
assert bpy.app.version==(5,2,2) and bpy.app.build_hash.decode()=="d13f752e3b9c"
p=json.loads((d/"data.json").read_text())
scene=bpy.context.scene;scene.render.engine="CYCLES";scene.cycles.samples=1;scene.cycles.device="CPU"
scene.render.threads_mode="FIXED";scene.render.threads=1
scene.render.compositor_device="CPU";scene.render.resolution_x=scene.render.resolution_y=16;scene.render.resolution_percentage=100
scene.render.image_settings.file_format="OPEN_EXR";scene.render.image_settings.color_mode="RGBA";scene.render.image_settings.color_depth="32"
scene.render.film_transparent=True;scene.view_settings.view_transform="Raw"
tree=bpy.data.node_groups.new("Linear differential", "CompositorNodeTree");scene.compositing_node_group=tree
tree.interface.new_socket("Image",in_out="OUTPUT",socket_type="NodeSocketColor")
image=bpy.data.images.new("Linear fixture",width=16,height=16,float_buffer=True,alpha=True)
image.colorspace_settings.name="Non-Color";image.alpha_mode="CHANNEL_PACKED"
image.pixels.foreach_set([v for row in p["pixels"] for v in row]);image.update()
src=tree.nodes.new("CompositorNodeImage");src.image=image
node=tree.nodes.new("CompositorNodeConvertColorSpace")
dst=tree.nodes.new("NodeGroupOutput");tree.links.new(src.outputs["Image"],node.inputs["Image"]);tree.links.new(node.outputs["Image"],dst.inputs[0])
path=d/"out.exr";scene.render.filepath=str(path)
cases={}
for f,frm in enumerate(p["spaces"]):
 for t,to in enumerate(p["spaces"]):
  node.from_color_space=frm;node.to_color_space=to
  assert node.from_color_space==frm and node.to_color_space==to
  bpy.ops.render.render(write_still=True)
  result=bpy.data.images.load(str(path),check_existing=False)
  assert tuple(result.size)==(16,16);result.alpha_mode="CHANNEL_PACKED"
  cases[f"{f}-{t}"]=list(result.pixels);bpy.data.images.remove(result)
(d/"ref.json").write_text(json.dumps(cases,allow_nan=False))
"""

def main():
 payload=json.dumps({"pixels":PIX,"spaces":SPACES})
 stamp=hashlib.sha256((BODY+payload+str(BLENDER.stat().st_mtime_ns)).encode()).hexdigest()
 if "--use-reference" in sys.argv:
  data=json.loads(CACHE.read_text())
  assert data["stamp"]==stamp,"Stale reference"
  ref=data["ref"]
 else:
  with tempfile.TemporaryDirectory(prefix="codex_linear_",dir=ROOT/"tests") as tmp:
   d=Path(tmp);s=d/"codex_linear_reference.py"
   try:
    (d/"data.json").write_text(payload,encoding="utf-8");s.write_text(BODY,encoding="utf-8")
    subprocess.run([str(BLENDER),"--background","--factory-startup","--python-exit-code","1","--python",str(s)],check=True)
    ref=json.loads((d/"ref.json").read_text())
   finally:s.unlink(missing_ok=True)
 if "--reference-only" in sys.argv:
  CACHE.write_text(json.dumps({"stamp":stamp,"ref":ref},allow_nan=False));return 0
 cmd=["cargo","run","-j","1","--locked","--offline","--target-dir","target/codex_comp","-p","aether_compositor","--example","codex_linear_space"]
 mode="cargo"
 if "--rust-exe" in sys.argv:
  exe=Path(sys.argv[sys.argv.index("--rust-exe")+1]).resolve();exe.relative_to((ROOT/"target/codex_comp").resolve())
  cmd=[str(exe)];mode="rustc-direct SHA256 "+hashlib.sha256(exe.read_bytes()).hexdigest()
 rust=subprocess.run(cmd,input=" ".join(str(v) for p in PIX for v in p),cwd=ROOT,text=True,stdout=subprocess.PIPE,check=True)
 actual={}
 for row in rust.stdout.splitlines():
  f,t,*values=row.split(); key=f+"-"+t
  assert key not in actual
  actual[key]=[struct.unpack("f",struct.pack("f",float(v)))[0] for v in values]
 assert set(actual)==set(ref)=={f"{f}-{t}" for f in range(6) for t in range(6)}
 cases=[]
 for k in sorted(actual):
  a,b=actual[k],ref[k]; assert len(a)==len(b)==1024 and all(map(math.isfinite,a+b))
  err,i=max((abs(x-y),i) for i,(x,y) in enumerate(zip(a,b)))
  alpha=max(abs(a[i]-b[i]) for i in range(3,1024,4))
  f,t=map(int,k.split("-"));case=dict(source=SPACES[f],target=SPACES[t],status="PASS" if err<=TOL and alpha==0 else "FAIL",max_abs_error=err,alpha_error=alpha,pixel=i//4,channel=i%4,actual=a[i],expected=b[i]);cases.append(case)
 report=dict(rust_execution=mode,reference="Blender 5.2.2 LTS CPU d13f752e3b9c",width=16,height=16,unique_inputs=len(PALETTE),tolerance=TOL,passed=sum(c["status"]=="PASS" for c in cases),cases=cases)
 (ROOT/"mapping/codex_linear_space_parity_report.json").write_text(json.dumps(report,indent=2,allow_nan=False)+"\n",encoding="utf-8")
 print("Linear-space:",report["passed"],"/",len(cases),"worst",max(x["max_abs_error"] for x in cases))
 return int(report["passed"]!=len(cases))
if __name__=="__main__":sys.exit(main())