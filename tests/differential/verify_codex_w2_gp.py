"""Grease Pencil explicit duplicate_move, real Blender POLY whole-stroke subset."""
from pathlib import Path
import json,tempfile,subprocess,sys,os,hashlib
ROOT=Path(__file__).resolve().parents[2];BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
REV="d13f752e3b9c";BIN=ROOT/"target/codex_w2_operators/debug/examples/codex_w2_operators.exe"
REPORT=ROOT/"mapping/codex_w2_gp_parity_report.json"
def stroke(i,n,cyclic=False,material_index=0):
    return dict(points=[[float(i*4),j*.5,.25*i] for j in range(n)],radii=[.125*(j+1) for j in range(n)],
        opacities=[.25+.125*j for j in range(n)],colors=[[.25,.5,.75,1.] for _ in range(n)],
        uvs=[float(j)*.125 for j in range(n)],weights=[.5]*n,cyclic=cyclic,material_index=material_index)
def fixtures():
    fs=[]
    rows=[stroke(0,3),stroke(1,4,True,1),stroke(2,2)]
    def f(name,action,selected,delta=None):
        p={"GREASE_PENCIL_OT_duplicate":{},"TRANSFORM_OT_translate":{"value":delta}} if delta is not None else {}
        fs.append(dict(id=name,op=action,strokes=rows,selected=selected,mode="EDIT",selection_mode="STROKE",frame=1,params=p))
    op="grease_pencil.duplicate_move"
    f("separated",op,[0,2],[1,2,3])
    f("cyclic_material",op,[1],[-1.5,.25,0])
    f("all",op,[0,1,2],[0,0,0])
    f("none",op,[],[1,2,3])
    f("duplicate_only","grease_pencil.duplicate",[1,2])
    return fs
def probe(job,out):
    import bpy
    assert tuple(bpy.app.version)==(5,2,2) and bpy.app.build_hash.decode().startswith(REV)
    bpy.context.scene.tool_settings.gpencil_selectmode_edit="STROKE"
    ref=[]
    for f in json.loads(Path(job).read_text("utf8")):
        d=bpy.data.grease_pencils.new("GPFixture")
        o=bpy.data.objects.new("GPFixture",d);bpy.context.scene.collection.objects.link(o)
        for x in bpy.context.selected_objects:x.select_set(False)
        o.select_set(True);bpy.context.view_layer.objects.active=o
        for n in ["A","B"]:
            m=bpy.data.materials.new(n);bpy.data.materials.create_gpencil_data(m);d.materials.append(m)
        layer=d.layers.new("Layer",set_active=True);drawing=layer.frames.new(f["frame"]).drawing
        drawing.add_strokes([len(s["points"]) for s in f["strokes"]])
        for i,s in enumerate(drawing.strokes):
            val=f["strokes"][i];s.cyclic=val["cyclic"];s.material_index=val["material_index"]
            for j,p in enumerate(s.points):
                p.position=val["points"][j];p.radius=val["radii"][j];p.opacity=val["opacities"][j];p.vertex_color=val["colors"][j]
            s.select=i in f["selected"]
        bpy.ops.object.mode_set(mode="EDIT")
        def snap():
            return [dict(points=[list(p.position) for p in s.points],radii=[p.radius for p in s.points],opacities=[p.opacity for p in s.points],
              colors=[list(p.vertex_color) for p in s.points],cyclic=s.cyclic,material_index=s.material_index,selected=s.select) for s in drawing.strokes]
        initial=snap()
        op=getattr(bpy.ops.grease_pencil,f["op"].split(".")[1]);assert op.poll()
        try:
            status=sorted(op(**f["params"]));err=None
        except RuntimeError as e:
            status=["CANCELLED"];err=str(e)
        final=snap()
        ref.append(dict(id=f["id"],initial=initial,final=final,status=status,error=err))
        bpy.ops.object.mode_set(mode="OBJECT")
        bpy.data.objects.remove(o,do_unlink=True);bpy.data.grease_pencils.remove(d)
    Path(out).write_text(json.dumps(dict(blender=bpy.app.version_string,hash=bpy.app.build_hash.decode(),cases=ref)),encoding="utf8")
def main():
    fs=fixtures()
    with tempfile.TemporaryDirectory(prefix="w2_gp_",dir=ROOT/"tests") as d:
        d=Path(d);job=d/"fixtures.json";out=d/"ref.json";job.write_text(json.dumps(fs),encoding="utf8")
        subprocess.run([str(BLENDER),"--background","--factory-startup","--threads","1","--python-exit-code","37","--python",str(Path(__file__).resolve()),"--","probe",str(job),str(out)],check=True,cwd=ROOT)
        ref=json.loads(out.read_text("utf8"))
        if "--reference-only" in sys.argv:
            for c in ref["cases"]:
                print(c["id"],c["status"],len(c["initial"]),len(c["final"]),[i for i,s in enumerate(c["final"]) if s["selected"]])
            return 0
        cmd=[str(BIN)] if "--existing-binary" in sys.argv else ["cargo","run","--quiet","--profile","test","--target-dir","target/codex_w2_operators","-p","aether_mcp","--example","codex_w2_operators"]
        run=subprocess.run(cmd,cwd=ROOT,input=json.dumps({"gp_fixtures":fs}),capture_output=True,text=True,check=True)
        native=json.loads(run.stdout)
    assert len(fs)==len(ref["cases"])==len(native)
    result=[]
    for f,b,r in zip(fs,ref["cases"],native):
        assert f["id"]==b["id"]==r["id"]
        declared=r["description"]["rust_native_available"] is True
        status=(not r["reply"]["isError"] and "FINISHED" in b["status"]) or (r["reply"]["isError"] and "CANCELLED" in b["status"])
        same=status and b["initial"]==r["initial"] and b["final"]==r["final"] and r["undo"] and r["redo"] and r["attributes_preserved"] and (declared or "--pre-promotion" in sys.argv)
        result.append(dict(id=f["id"],functionality=f["op"],input=f,seed=None,comparison="exact positions/radii/opacity/vertex RGBA/material/cyclic/selection; native undo/redo",
            status="EXACT_MATCH" if same else "FAILED",blender=b,rust=r,route_verified=declared,max_abs_error=0 if same else None,tolerance=0,
            limits="Single visible unlocked POLY drawing, identity world transform, whole-stroke selection; no gesture, transforms or unsupported datablock attributes"))
    failed=sum(c["status"]=="FAILED" for c in result)
    with BIN.open("rb") as f:sha=hashlib.file_digest(f,"sha256").hexdigest()
    REPORT.write_text(json.dumps(dict(blender=ref["blender"],hash=ref["hash"],passed=len(result)-failed,failed=failed,cases=result,native_binary_sha256=sha),indent=2)+"\n",encoding="utf8")
    print("GP",len(result)-failed,"passed;",failed,"failed:",[c["id"] for c in result if c["status"]=="FAILED"])
    return int(bool(failed))
if __name__=="__main__":
    if "--" in sys.argv and sys.argv[sys.argv.index("--")+1:][:1]==["probe"]:probe(*sys.argv[sys.argv.index("--")+2:])
    else:sys.exit(main())

