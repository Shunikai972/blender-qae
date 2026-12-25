"""Real Blender ANGULAR cloth hinge, source-derived internal-frame unit mapping."""
import os,sys,subprocess,tempfile,json,math
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2];BLENDER=os.getenv("AETHER_BLENDER",r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe");TARGET=ROOT/"target/codex_w2_volumes"
SRC="import bpy,math,json,sys\nfrom pathlib import Path\nfrom mathutils import Vector\nassert bpy.app.build_hash==b'd13f752e3b9c'\nbpy.ops.wm.read_factory_settings(use_empty=True)\ns=bpy.context.scene;s.frame_start=1;s.frame_end=40;s.render.fps=24;s.gravity=(0,0,-9.81)\nobjects=[]\nfor stiffness in [0.1,10.0]:\n mesh=bpy.data.meshes.new(\"hinge\");mesh.from_pydata([(0,0,0),(1,0,0),(0,1,0),(0,-1,0)],[],[(0,1,2),(1,0,3)]);mesh.update()\n obj=bpy.data.objects.new(\"hinge\",mesh);bpy.context.collection.objects.link(obj)\n pins=obj.vertex_groups.new(name=\"Pins\");pins.add([0,1,2],1.,\"REPLACE\")\n mod=obj.modifiers.new(\"Cloth\",\"CLOTH\");st=mod.settings;st.vertex_group_mass=\"Pins\";st.bending_model=\"ANGULAR\";st.quality=12;st.mass=.3;st.tension_stiffness=50.;st.compression_stiffness=50.;st.shear_stiffness=50.;st.bending_stiffness=stiffness;st.bending_damping=.5;st.air_damping=0.;mod.collision_settings.use_collision=False\n objects.append((stiffness,obj))\nout={str(k):[] for k,obj in objects}\nfor f in range(1,41):\n s.frame_set(f);bpy.context.view_layer.update()\n for k,obj in objects:\n  m=obj.evaluated_get(bpy.context.evaluated_depsgraph_get()).data;p=[v.co.copy() for v in m.vertices]\n  a,b,c,d=p;e=(b-a).normalized();n1=e.cross(c-a).normalized();n2=(d-a).cross(e).normalized();theta=math.atan2(e.dot(n1.cross(n2)),n1.dot(n2))\n  out[str(k)].append([f,theta,list(d),max((p[i]-Vector([(0,0,0),(1,0,0),(0,1,0)][i])).length for i in [0,1,2])])\n(Path(sys.argv[-1])/\"reference.json\").write_text(json.dumps(out))\n"
def main():
    if "--no-build" not in sys.argv:subprocess.run(["cargo","build","--offline","--jobs","2","-p","aether_physics","--target-dir",str(TARGET),"--example","codex_w8_dihedral"],cwd=ROOT,check=True)
    native=json.loads(subprocess.check_output([str(TARGET/"debug/examples/codex_w8_dihedral.exe")],text=True,timeout=60))
    with tempfile.TemporaryDirectory(prefix="codex_w8_hinge_",dir=ROOT/"tests") as tmp:
        d=Path(tmp);p=d/"source.py";p.write_text(SRC)
        subprocess.run([BLENDER,"--background","--factory-startup","--threads","2","--python-exit-code","1","--python",str(p),"--",tmp],check=True,cwd=ROOT,timeout=120)
        ref=json.loads((d/"reference.json").read_text())
    cases=[]
    for k in ["0.1","10.0"]:
        a=native[k];b=ref[k];assert len(a)==len(b)==40
        max_angle=max(abs(x["theta"]-y[1]) for x,y in zip(a,b));final=abs(a[-1]["theta"]-b[-1][1]);max_pos=max(math.dist(x["position"],y[2]) for x,y in zip(a,b));pins=max(max(x["pin_drift"],y[3]) for x,y in zip(a,b))
        ok=max_angle<0.06 and final<0.015 and max_pos<0.08 and pins<1e-6 and all(x["degenerate"]==0 for x in a)
        cases.append(dict(id="angular_"+k,status="QUALITY_COMPARISON" if ok else "FAILED",native_final_angle=a[-1]["theta"],blender_final_angle=b[-1][1],max_angle_error_rad=max_angle,final_angle_error_rad=final,max_position_error_m=max_pos,max_pin_drift_m=pins,native=a,blender=b))
    trend=(native["0.1"][-1]["theta"]>0.5 and ref["0.1"][-1][1]>0.5 and max(abs(x["theta"]) for x in native["10.0"])<0.025 and max(abs(y[1]) for y in ref["10.0"])<0.025)
    cases.append(dict(id="angular_stiffness_trend",status="QUALITY_COMPARISON" if trend else "FAILED"))
    report=dict(reference="Blender 5.2.2 d13f752e3b9c actual ANGULAR pinned two-triangle cloth",mapping="Blender pinned upstream SIM_mass_spring.cc: gravity * .001 and units frames (SI factor fps^2); bending stiffness B*.1*unit edge, distributed across 3 triangle vertices; one free vertex gives damping .5/9, times fps. Structural stiffness 50/mean_edge_length ×fps^2. No fitted parameters.",cases=cases,passed=sum(c["status"]!="FAILED" for c in cases),failed=sum(c["status"]=="FAILED" for c in cases))
    (ROOT/"mapping/codex_w8_dihedral_report.json").write_text(json.dumps(report,indent=2));print({k:v for k,v in report.items() if k!="cases"});print([{k:v for k,v in c.items() if k not in ["native","blender"]} for c in cases]);return int(report["failed"]!=0)
if __name__=="__main__":sys.exit(main())
