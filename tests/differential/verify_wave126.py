"""Check USDC variant and reference resolution against Blender's bundled USD runtime."""
from live_blender import ROOT, live, report
from pathlib import Path
import tempfile
import json
import subprocess

subprocess.run(["cargo","build","--quiet","-p","aether_io","--example","composition126"], cwd=ROOT,check=True)
checks={}
with tempfile.TemporaryDirectory(dir=ROOT/"tests") as folder:
    for choice in ["round","box"]:
        path=Path(folder)/(choice+".usdc")
        observed=live(r'''
from pxr import Usd,UsdGeom,Sdf
s=Usd.Stage.CreateNew(r"{path}")
p=UsdGeom.Xform.Define(s,"/Asset").GetPrim()
v=p.GetVariantSets().AddVariantSet("shape")
for name,kind in [("round","Sphere"),("box","Cube")]:
 v.AddVariant(name)
 v.SetVariantSelection(name)
 with v.GetVariantEditContext():
  s.DefinePrim("/Asset/Geom",kind)
v.SetVariantSelection("{choice}")
r=s.DefinePrim("/Copy","Xform")
r.GetReferences().AddInternalReference("/Asset")
s.GetRootLayer().Save()
item=s.GetRootLayer().GetPrimAtPath("/Copy").referenceList.prependedItems[0]
print('RESULT:'+json.dumps([v.GetVariantSelection(),str(s.GetPrimAtPath("/Copy/Geom").GetTypeName()),str(r.GetPath()),str(item.primPath),"prepend",item.layerOffset.offset,item.layerOffset.scale]))
'''.replace("{path}",str(path)).replace("{choice}",choice))
        native=json.loads(subprocess.check_output([ROOT/"target/debug/examples/composition126.exe",path],cwd=ROOT))
        checks["usd_variant_"+choice]=(native==observed,dict(native=native,blender=observed))
report(126,checks)
