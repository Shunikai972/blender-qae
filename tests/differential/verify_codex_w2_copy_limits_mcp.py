"""MCP checked one-time world positive-TRS constraints against actual bpy.
Not a persistent constraint binding nor an all-space solver."""
from pathlib import Path
import tempfile,json,subprocess,sys,hashlib,math,os
ROOT=Path(__file__).resolve().parents[2];BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
REV="d13f752e3b9c";BIN=ROOT/"target/codex_w2_operators/debug/examples/codex_w2_operators.exe";REPORT=ROOT/"mapping/codex_w2_r11_copy_limits_mcp_parity_report.json"
def fixture():
    a=dict(location=[.2,-.4,.7],rotation_euler=[.3,-.48,.21],scale=[1.1,.82,1.3])
    b=dict(location=[1.3,1.1,-.6],rotation_euler=[-.2,.37,1.2],scale=[.7,1.3,1.7])
    rows=[]
    def add(id,k,params,owner=None,target=None):
        rows.append(dict(id=id,kind=k,params=params,owner=owner or a,target=target or b))
    add("loc_full","COPY_LOCATION",dict(target_object="Target",influence=1.))
    add("loc_mask_inverse","COPY_LOCATION",dict(target_object="Target",axes=[True,False,True],invert=[True,False,True],influence=.37))
    add("loc_explicit_offset","COPY_LOCATION",dict(target_location=b["location"],use_offset=True,axes=[True,True,False],influence=.6))
    add("loc_zero","COPY_LOCATION",dict(target_object="Target",influence=0.))
    add("scale_full","COPY_SCALE",dict(target_object="Target",influence=1.))
    add("scale_mask_power","COPY_SCALE",dict(target_object="Target",axes=[True,False,True],power=.5,influence=.37))
    add("scale_uniform_mult","COPY_SCALE",dict(target_object="Target",axes=[True,False,True],use_make_uniform=True,use_offset=True,power=1.3,influence=.37))
    add("scale_add","COPY_SCALE",dict(target_scale=b["scale"],use_offset=True,use_add=True,influence=.7))
    add("scale_zero","COPY_SCALE",dict(target_object="Target",influence=0.))
    for order,mode in [("XYZ","REPLACE"),("XZY","ADD"),("YXZ","BEFORE"),("YZX","AFTER"),("ZXY","OFFSET"),("ZYX","REPLACE")]:
        add("rot_"+order+"_"+mode,"COPY_ROTATION",dict(target_object="Target",axes=[True,False,True],invert=[False,True,True],euler_order=order,mix_mode=mode,influence=.37))
    add("rot_full_explicit","COPY_ROTATION",dict(target_rotation_euler=b["rotation_euler"],influence=1.))
    add("rot_zero","COPY_ROTATION",dict(target_object="Target",influence=0.))
    add("scale_limit_partial","LIMIT_SCALE",dict(min=[1.4,None,None],max=[None,.65,.92],influence=.37))
    add("scale_limit_full","LIMIT_SCALE",dict(min=[1.4,None,None],max=[None,.65,.92],influence=1.))
    add("scale_limit_conflict","LIMIT_SCALE",dict(min=[1.4,None,None],max=[.7,None,None],influence=.6))
    add("distance_inside","LIMIT_DISTANCE",dict(target_object="Target",distance=.5,limit_mode="LIMITDIST_INSIDE",influence=.37))
    add("distance_outside","LIMIT_DISTANCE",dict(target_object="Target",distance=3.,limit_mode="LIMITDIST_OUTSIDE",influence=1.))
    add("distance_surface","LIMIT_DISTANCE",dict(target_location=b["location"],distance=.8,limit_mode="LIMITDIST_ONSURFACE",influence=.6))
    add("distance_auto","LIMIT_DISTANCE",dict(target_object="Target",distance=0.,limit_mode="LIMITDIST_ONSURFACE",influence=1.))
    add("distance_inside_no_move","LIMIT_DISTANCE",dict(target_object="Target",distance=5.,limit_mode="LIMITDIST_INSIDE",influence=1.))
    add("location_limit_partial","LIMIT_LOCATION",dict(min=[.5,None,None],max=[None,-.5,.4],influence=.37))
    add("location_limit_full","LIMIT_LOCATION",dict(min=[.5,None,None],max=[None,-.5,.4],influence=1.))
    add("floor_below","FLOOR",dict(height_z=1.1,offset=.2,influence=.37))
    add("floor_above","FLOOR",dict(height_z=-1.1,offset=.2,influence=1.))
    return rows
def probe(job,out):
    import bpy
    bpy.context.scene.cycles.use_adaptive_sampling=False
    assert tuple(bpy.app.version)==(5,2,2) and bpy.app.build_hash.decode().startswith(REV)
    rows=[]
    for f in json.loads(Path(job).read_text("utf8")):
        def obj(name,values):
            o=bpy.data.objects.new(name,None);bpy.context.scene.collection.objects.link(o)
            o.location=values["location"];o.rotation_euler=values["rotation_euler"];o.scale=values["scale"];return o
        o=obj("Owner",f["owner"]);t=obj("Target",f["target"]);p=f["params"];k=f["kind"]
        c=o.constraints.new(k)
        if hasattr(c,"target"):c.target=t
        if k in ["COPY_LOCATION","COPY_SCALE","COPY_ROTATION"]:
            c.use_x,c.use_y,c.use_z=p.get("axes",[True]*3)
        if k in ["COPY_LOCATION","COPY_ROTATION"]:
            c.invert_x,c.invert_y,c.invert_z=p.get("invert",[False]*3)
        if k in ["COPY_LOCATION","COPY_SCALE"]:c.use_offset=p.get("use_offset",False)
        if k=="COPY_SCALE":
            c.use_make_uniform=p.get("use_make_uniform",False);c.use_add=p.get("use_add",False);c.power=p.get("power",1.)
        if k=="COPY_ROTATION":
            c.euler_order=p.get("euler_order","XYZ");c.mix_mode=p.get("mix_mode","REPLACE")
        if k in ["LIMIT_SCALE","LIMIT_LOCATION"]:
            for side in ["min","max"]:
                for axis,value in zip("xyz",p.get(side,[None]*3)):
                    setattr(c,"use_"+side+"_"+axis,value is not None)
                    if value is not None:setattr(c,side+"_"+axis,value)
        if k=="LIMIT_DISTANCE":
            c.distance=p["distance"];c.limit_mode=p["limit_mode"]
        if k=="FLOOR":
            t.location=(0,0,p["height_z"]);c.floor_location="FLOOR_Z";c.use_rotation=False;c.offset=p.get("offset",0.)
        c.influence=p.get("influence",1.)
        bpy.context.view_layer.update()
        m=o.evaluated_get(bpy.context.evaluated_depsgraph_get()).matrix_world
        row=dict(id=f["id"],matrix=[list(row) for row in m])
        if k=="LIMIT_DISTANCE":row["effective_radius"]=c.distance
        rows.append(row)
        bpy.data.objects.remove(o,do_unlink=True);bpy.data.objects.remove(t,do_unlink=True)
    # Actual persistent Blender add; not equivalent to the one-shot rig.apply_constraint.
    o=bpy.data.objects.new("AddOwner",None);bpy.context.scene.collection.objects.link(o);o.location=(.2,-.4,.7)
    bpy.context.view_layer.objects.active=o;o.select_set(True);bpy.context.view_layer.update()
    before=[list(r) for r in o.matrix_world];old=len(o.constraints)
    status=sorted(bpy.ops.object.constraint_add(type="COPY_LOCATION"))
    bpy.context.view_layer.update();after=[list(r) for r in o.evaluated_get(bpy.context.evaluated_depsgraph_get()).matrix_world]
    persistent=dict(status=status,before_count=old,after_count=len(o.constraints),kind=o.constraints[0].type,
        target_is_none=o.constraints[0].target is None,matrix_unchanged=before==after)
    assert persistent==dict(status=["FINISHED"],before_count=0,after_count=1,kind="COPY_LOCATION",target_is_none=True,matrix_unchanged=True)
    Path(out).write_text(json.dumps(dict(blender=bpy.app.version_string,hash=bpy.app.build_hash.decode(),cases=rows,persistent_add_reference=persistent)),encoding="utf8")
def main():
    fs=fixture()
    with tempfile.TemporaryDirectory(prefix="w2_limits_mcp_",dir=ROOT/"tests") as d:
        d=Path(d);job=d/"job.json";out=d/"out.json";job.write_text(json.dumps(fs),encoding="utf8")
        probe_file=Path(d)/"oracle.py";probe_file.write_bytes(Path(__file__).read_bytes())
        subprocess.run([str(BLENDER),"--background","--factory-startup","--threads","1","--python-exit-code","1","--python",str(probe_file),"--","probe",str(job),str(out)],check=True,cwd=ROOT,env={**os.environ,"TEMP":str(d),"TMP":str(d)})
        ref=json.loads(out.read_text("utf8"))
        if "--reference-only" in sys.argv:
            print("Copy/limit references:",len(ref["cases"]));return 0
        cmd=[str(BIN)] if "--existing-binary" in sys.argv else ["cargo","run","--locked","--offline","--quiet","--profile","test","--target-dir","target/codex_w2_operators","-p","aether_mcp","--example","codex_w2_operators"]
        run=subprocess.run(cmd,cwd=ROOT,input=json.dumps({"constraint_mcp":fs}),capture_output=True,text=True,check=True)
        native=json.loads(run.stdout)
        # R9 immutable report preserves the former missing persistent stack.
        # When canonical COPY_LOCATION support exists, replay the 29 one-shot
        # cases unchanged, and test remaining unsupported type and legacy
        # faux aliases, not an expectation that COPY_LOCATION must still fail.
        persistence="--persistent-copy-location" in sys.argv
        request={"constraint_add_remaining_gap" if persistence else "constraint_add_gap":True}
        gap_cmd=subprocess.run(cmd,cwd=ROOT,input=json.dumps(request),capture_output=True,text=True,check=True)
        gap=json.loads(gap_cmd.stdout)
        gap_pass=gap["unchanged"] is True and all(gap[k]["isError"] is True for k in ("reply","legacy","unknown","absent"))
        if persistence:
            gap_pass=gap_pass and "COPY_LOCATION" in json.dumps(gap["reply"]) and "persistent" in json.dumps(gap["reply"]).lower()
        else:
            gap_pass=gap_pass and "persistent" in json.dumps(gap["reply"]).lower() and gap["description"]["status"]=="UNSUPPORTED" and gap["description"]["rust_native_available"] is False
    assert len(fs)==len(ref["cases"])==len(native)
    result=[]
    for f,b,r in zip(fs,ref["cases"],native):
        assert f["id"]==b["id"]==r["id"]
        e=max(abs(x-y) for a,c in zip(b["matrix"],r["matrix"]) for x,y in zip(a,c))
        if "effective_radius" in b:
            v=r["reply"]["structuredContent"].get("effective_radius")
            e=max(e,abs(v-b["effective_radius"])) if isinstance(v,(int,float)) else math.inf
        same=e<=3e-6 and r["reply"]["isError"] is False and r["undo"] and r["redo"]
        result.append(dict(id=f["id"],functionality="rig.apply_constraint "+f["kind"],input=f,seed=None,
            comparison="Actual evaluated Blender world TRS matrix and optional effective distance, native JSON-RPC one-shot transform and transaction undo/redo",
            status="NUMERICAL_MATCH" if same else "FAILED",blender=b,rust=r,max_abs_error=e if math.isfinite(e) else None,tolerance=3e-6,
            limits="Unparented finite positive world TRS; explicit actual target object or documented component vectors and optional bounds. No persistent binding, shear, arbitrary spaces."))
    failed=sum(c["status"]=="FAILED" for c in result)
    with BIN.open("rb") as f:sha=hashlib.file_digest(f,"sha256").hexdigest()
    REPORT.write_text(json.dumps(dict(blender=ref["blender"],hash=ref["hash"],passed=len(result)-failed,failed=failed,cases=result,native_binary_sha256=sha,
        persistent_constraint_gap={"status":"TYPE_SUBSET_REJECTION" if persistence else "CONTEXT_REQUIRED",
            "historical_blender_copy_location_reference":ref["persistent_add_reference"] if persistence else None,
            "blender":None if persistence else ref["persistent_add_reference"],"native_rejection":gap,
            "passed_fail_closed":gap_pass,"limits":("COPY_LOCATION actual lifecycle is proved separately by persistent Scene MCP report. This remaining gap checks actual rejection of unsupported COPY_ROTATION stack and legacy one-shot alias; no comparison against historical COPY_LOCATION add and no false old R9 assertion. See immutable R9 report." if persistence else "Actual Blender creates persistent constraint, AETHER rejects this operation until canonical stack. This is negative safety/truthfulness proof, NOT operator parity.")}),indent=2)+"\n",encoding="utf8")
    print("Copy/limit MCP",len(result)-failed,"passed;",failed,"failed:",[(c["id"],c["max_abs_error"]) for c in result])
    print("Persistent constraint add explicit gap:",gap_pass)
    return int(bool(failed) or not gap_pass)
if __name__=="__main__":
    if "--" in sys.argv and sys.argv[sys.argv.index("--")+1:][:1]==["probe"]:probe(*sys.argv[sys.argv.index("--")+2:])
    else:sys.exit(main())

