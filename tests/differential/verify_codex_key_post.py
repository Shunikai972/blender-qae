"""Compare Keying image, matte and original edges to Blender's CPU node, EXR f32."""
import hashlib,json,math,struct,subprocess,sys,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
CACHE=ROOT/"target/codex_comp/codex_key_post_reference.json"
PARAMS=[(0,0),(1,0),(2,0),(5,0),(0,1),(0,-2),(4,2),(3,-1)]
PIX=[]
for y in range(16):
 for x in range(16):
  green=[.125,.875,.125,1.]
  fg=[1.25 if x%4==0 else .75,.25,.375,(4-(y%3))*.25]
  mix=[.25,.625,.375,.5]
  PIX.append(fg if (2<x<10 and 3<y<12 and x+y>11) or (x,y) in ((0,0),(15,14)) else mix if (x+y)%7==0 else green)
BODY=r"""
import bpy,json,pathlib
d=pathlib.Path(__file__).parent
assert bpy.app.version==(5,2,2) and bpy.app.build_hash.decode()=="d13f752e3b9c"
p=json.loads((d/"data.json").read_text())
sc=bpy.context.scene;sc.render.engine="CYCLES";sc.cycles.samples=1;sc.cycles.device="CPU"
sc.render.compositor_device="CPU";sc.render.threads_mode="FIXED";sc.render.threads=1
sc.render.resolution_x=sc.render.resolution_y=16;sc.render.resolution_percentage=100
sc.render.image_settings.file_format="OPEN_EXR";sc.render.image_settings.color_mode="RGBA";sc.render.image_settings.color_depth="32"
sc.render.film_transparent=True;sc.view_settings.view_transform="Raw"
tree=bpy.data.node_groups.new("Keying post fixture","CompositorNodeTree");sc.compositing_node_group=tree
tree.interface.new_socket("Image",in_out="OUTPUT",socket_type="NodeSocketColor")
im=bpy.data.images.new("Keying plate",width=16,height=16,float_buffer=True,alpha=True)
im.colorspace_settings.name="Non-Color";im.alpha_mode="CHANNEL_PACKED";im.pixels.foreach_set([v for row in p["pixels"] for v in row]);im.update()
src=tree.nodes.new("CompositorNodeImage");src.image=im
node=tree.nodes.new("CompositorNodeKeying");out=tree.nodes.new("NodeGroupOutput")
tree.links.new(src.outputs["Image"],node.inputs["Image"])
node.inputs["Key Color"].default_value=(.125,.875,.125,1.);node.inputs["Garbage Matte"].default_value=.0625;node.inputs["Core Matte"].default_value=.125
blur=next(s for s in node.inputs if s.identifier=="Postprocess Blur Size")
dilate=next(s for s in node.inputs if s.identifier=="Postprocess Dilate Size")
path=d/"out.exr";sc.render.filepath=str(path)
cases={}
for k,(b,m) in enumerate(p["params"]):
 blur.default_value=b;dilate.default_value=m
 for label in ("Image","Matte","Edges"):
  link=tree.links.new(node.outputs[label],out.inputs[0]);bpy.ops.render.render(write_still=True)
  result=bpy.data.images.load(str(path),check_existing=False);result.alpha_mode="CHANNEL_PACKED";assert tuple(result.size)==(16,16)
  cases[f"{k}_{label}"]=list(result.pixels);bpy.data.images.remove(result);tree.links.remove(link)
(d/"ref.json").write_text(json.dumps(cases,allow_nan=False))
"""
def main():
 payload=json.dumps({"pixels":PIX,"params":PARAMS})
 stamp=hashlib.sha256((BODY+payload+str(BLENDER.stat().st_mtime_ns)).encode()).hexdigest()
 if "--use-reference" in sys.argv:
  data=json.loads(CACHE.read_text());assert data["stamp"]==stamp;refs=data["ref"]
 else:
  with tempfile.TemporaryDirectory(prefix="codex_key_post_",dir=ROOT/"tests") as tmp:
   d=Path(tmp);s=d/"codex_key_post_probe.py"
   try:
    (d/"data.json").write_text(payload,encoding="utf-8");s.write_text(BODY,encoding="utf-8")
    subprocess.run([str(BLENDER),"--background","--factory-startup","--python-exit-code","1","--python",str(s)],check=True)
    refs=json.loads((d/"ref.json").read_text())
   finally:s.unlink(missing_ok=True)
 if "--reference-only" in sys.argv:CACHE.write_text(json.dumps({"stamp":stamp,"ref":refs},allow_nan=False));return 0
 cmd=["cargo","run","-j","1","--locked","--offline","--target-dir","target/codex_comp","-p","aether_compositor","--example","codex_key_post"];mode="cargo"
 if "--rust-exe" in sys.argv:
  exe=Path(sys.argv[sys.argv.index("--rust-exe")+1]).resolve();exe.relative_to((ROOT/"target/codex_comp").resolve())
  cmd=[str(exe)];mode="rustc-direct SHA256 "+hashlib.sha256(exe.read_bytes()).hexdigest()
 p=subprocess.run(cmd,cwd=ROOT,input=" ".join(str(v) for px in PIX for v in px),text=True,stdout=subprocess.PIPE,check=True)
 cases=[]
 labels=[f"{k}_{o}" for k in range(len(PARAMS)) for o in ("Image","Matte","Edges")]
 rows=[line.split() for line in p.stdout.splitlines()];assert [lines[0] for lines in rows]==labels and set(refs)==set(labels)
 for key,*vs in rows:
  a=[struct.unpack("f",struct.pack("f",float(v)))[0] for v in vs];b=refs[key];assert len(a)==len(b)==1024 and all(map(math.isfinite,a+b))
  err,i=max((abs(x-y),i) for i,(x,y) in enumerate(zip(a,b)))
  cases.append(dict(case=key,status="PASS" if err<=3e-6 else "FAIL",max_abs_error=err,pixel=i//4,channel=i%4,actual=a[i],expected=b[i]))
 # Non-vacuity on native references: blur and signed morphology demonstrably alter raw matte.
 assert all(refs[f"{k}_Matte"]!=refs["0_Matte"] for k in (2,3,4,5,6,7))
 assert all(refs[f"{k}_Edges"]==refs["0_Edges"] for k in range(1,len(PARAMS)))
 r=dict(reference="Blender 5.2.2 LTS CPU d13f752e3b9c",width=16,height=16,rust_execution=mode,tolerance=3e-6,params=PARAMS,passed=sum(c["status"]=="PASS" for c in cases),cases=cases)
 (ROOT/"mapping/codex_key_post_parity_report.json").write_text(json.dumps(r,indent=2,allow_nan=False)+"\n")
 print(r["passed"],"/",len(cases),"worst",max(x["max_abs_error"] for x in cases));return int(r["passed"]!=len(cases))
if __name__=="__main__":sys.exit(main())
