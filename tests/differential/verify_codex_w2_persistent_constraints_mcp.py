"""Pinned actual Blender persistent constraint lifecycle vs canonical AETHER Scene.
MCP native lifecycle with immutable pre-promotion baseline."""
from pathlib import Path
import tempfile,json,subprocess,sys,hashlib,os,math
ROOT=Path(__file__).resolve().parents[2];BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
REV="d13f752e3b9c";BIN=ROOT/"target/codex_w2_operators/debug/examples/codex_w2_operators.exe";REPORT=ROOT/"mapping/codex_w2_r11_persistent_constraints_mcp_parity_report.json"
def probe(out):
    import bpy
    bpy.context.scene.cycles.use_adaptive_sampling=False
    assert tuple(bpy.app.version)==(5,2,2) and bpy.app.build_hash.decode().startswith(REV)
    bpy.ops.object.select_all(action="DESELECT")
    sc=bpy.context.scene
    def obj(name,loc):
        o=bpy.data.objects.new(name,None);sc.collection.objects.link(o);o.location=loc;return o
    owner=obj("Owner",(.2,-.4,.7));a=obj("A",(1.3,1.1,-.6));b=obj("B",(-2.,3.,1.))
    bpy.context.view_layer.objects.active=owner;owner.select_set(True)
    rows=[]
    def snapshot(o):
        bpy.context.view_layer.update()
        data=[]
        for c in o.constraints:
            data.append(dict(name=c.name,type=c.type,target=c.target.name if c.target else None,
                influence=c.influence,mute=c.mute,axes=[c.use_x,c.use_y,c.use_z],invert=[c.invert_x,c.invert_y,c.invert_z],use_offset=c.use_offset))
        return dict(stack=data,raw_location=list(o.location),
            evaluated_matrix=[list(r) for r in o.evaluated_get(bpy.context.evaluated_depsgraph_get()).matrix_world])
    def run(cid,op,fn,o=owner,is_rna=False):
        before=snapshot(o);prior={c.name:c.as_pointer() for c in o.constraints}
        result=fn();after=snapshot(o);later={c.name:c.as_pointer() for c in o.constraints}
        retained=all(prior[k]==later[k] for k in set(prior)&set(later))
        rows.append(dict(id=cid,functionality=op,status=sorted(result) if not is_rna else ["FINISHED"],
            before=before,after=after,retained_identity=retained,reference_kind="RNA" if is_rna else "OPERATOR"))
    def config(name,target,influence,axes,invert,use_offset=False,mute=False):
        c=owner.constraints[name];c.target=target;c.influence=influence;c.use_x,c.use_y,c.use_z=axes
        c.invert_x,c.invert_y,c.invert_z=invert;c.use_offset=use_offset;c.mute=mute
    add=lambda:bpy.ops.object.constraint_add(type="COPY_LOCATION")
    run("add_default","object.constraint_add",add)
    n1=owner.constraints[0].name
    run("configure_first","constraint.configure",lambda:config(n1,a,.5,[True]*3,[False]*3),is_rna=True)
    run("add_second","object.constraint_add",add)
    n2=owner.constraints[1].name
    run("configure_second","constraint.configure",lambda:config(n2,b,.75,[True]*3,[False]*3),is_rna=True)
    run("move_up","constraint.move_up",lambda:bpy.ops.constraint.move_up(constraint=n2,owner="OBJECT"))
    run("move_up_boundary","constraint.move_up",lambda:bpy.ops.constraint.move_up(constraint=n2,owner="OBJECT"))
    run("move_down","constraint.move_down",lambda:bpy.ops.constraint.move_down(constraint=n2,owner="OBJECT"))
    run("move_down_boundary","constraint.move_down",lambda:bpy.ops.constraint.move_down(constraint=n2,owner="OBJECT"))
    run("same_index","constraint.move_to_index",lambda:bpy.ops.constraint.move_to_index(constraint=n2,owner="OBJECT",index=1))
    run("index_zero","constraint.move_to_index",lambda:bpy.ops.constraint.move_to_index(constraint=n2,owner="OBJECT",index=0))
    run("index_oob","constraint.move_to_index",lambda:bpy.ops.constraint.move_to_index(constraint=n2,owner="OBJECT",index=99))
    run("copy","constraint.copy",lambda:bpy.ops.constraint.copy(constraint=n1,owner="OBJECT"))
    assert [c.name for c in owner.constraints]==["Copy Location.001","Copy Location","Copy Location.002"]
    run("delete","constraint.delete",lambda:bpy.ops.constraint.delete(constraint=n1,owner="OBJECT"))
    n3=owner.constraints[-1].name
    # Self-target from an existing target clears it, raw owner unchanged.
    run("clear_self_target","constraint.configure",lambda:setattr(owner.constraints[n3],"target",owner),is_rna=True)
    assert owner.constraints[n3].target is None
    run("configure_mask_clamp","constraint.configure",lambda:config(n3,a,2.,[True,False,True],[True,False,False],True),is_rna=True)
    assert owner.constraints[n3].influence==1.
    run("configure_mute","constraint.configure",lambda:setattr(owner.constraints[n3],"mute",True),is_rna=True)
    # Actual object duplicate creates fresh constraint identities, retaining
    # targets/settings and owner raw transform, and does not mutate source.
    bpy.ops.object.select_all(action="DESELECT");bpy.context.view_layer.objects.active=owner;owner.select_set(True)
    before=snapshot(owner);prior={c.as_pointer() for c in owner.constraints}
    reply=sorted(bpy.ops.object.duplicate(linked=False))
    duplicate=bpy.context.view_layer.objects.active
    assert duplicate.name=="Owner.001" and duplicate!=owner and before==snapshot(owner)
    after=snapshot(duplicate);distinct=prior.isdisjoint({c.as_pointer() for c in duplicate.constraints})
    assert distinct and before==after
    rows.append(dict(id="duplicate_owner",functionality="object.duplicate",status=reply,before=before,after=after,
        retained_identity=distinct,reference_kind="OPERATOR"))
    # Test with_targets in an isolated explicit active + one selected target.
    bpy.ops.object.select_all(action="DESELECT");w=obj("WithTargets",(0.,1.,0.));t=obj("OnlyTarget",(4.,-2.,1.))
    bpy.context.view_layer.objects.active=w;w.select_set(True);t.select_set(True)
    run("with_targets","object.constraint_add_with_targets",lambda:bpy.ops.object.constraint_add_with_targets(type="COPY_LOCATION"),o=w)
    assert w.constraints[0].target==t
    # Lifecycle holdout on target deletion; actual op and dependent stack mutation.
    bpy.ops.object.select_all(action="DESELECT");bpy.context.view_layer.objects.active=b;b.select_set(True)
    run("delete_target","object.delete",lambda:bpy.ops.object.delete(use_global=False),o=owner)
    assert owner.constraints[0].target is None and duplicate.constraints[0].target is None
    Path(out).write_text(json.dumps(dict(blender=bpy.app.version_string,hash=bpy.app.build_hash.decode(),cases=rows)),encoding="utf8")
def main():
    with tempfile.TemporaryDirectory(prefix="w2_persistent_constraint_",dir=ROOT/"tests") as d:
        d=Path(d);out=d/"out.json";probe_file=Path(d)/"oracle.py";probe_file.write_bytes(Path(__file__).read_bytes())
        subprocess.run([str(BLENDER),"--background","--factory-startup","--threads","1","--python-exit-code","1","--python",str(probe_file),"--","probe",str(out)],cwd=ROOT,env={**os.environ,"TEMP":str(d),"TMP":str(d)},check=True)
        ref=json.loads(out.read_text("utf8"))
        if "--reference-only" in sys.argv:
            for c in ref["cases"]:
                print(c["id"],c["status"],[v["name"] for v in c["after"]["stack"]],c["retained_identity"])
            print("Persistent actual references",len(ref["cases"]));return 0
        cmd=[str(BIN)] if "--existing-binary" in sys.argv else ["cargo","run","--locked","--offline","--quiet","--profile","test","--target-dir","target/codex_w2_operators","-p","aether_mcp","--example","codex_w2_operators"]
        proc=subprocess.run(cmd,cwd=ROOT,input=json.dumps({"persistent_constraint_lifecycle":True}),capture_output=True,text=True,check=True)
        native=json.loads(proc.stdout)
    assert len(ref["cases"])==len(native)
    result=[]
    def compare(a,b):
        if isinstance(a,bool) or isinstance(b,bool):return 0 if type(a)==type(b) and a==b else math.inf
        if isinstance(a,(int,float)) and isinstance(b,(int,float)):return abs(a-b)
        if isinstance(a,list) and isinstance(b,list) and len(a)==len(b):return max((compare(x,y) for x,y in zip(a,b)),default=0)
        if isinstance(a,dict) and isinstance(b,dict) and a.keys()==b.keys():return max((compare(a[k],b[k]) for k in a),default=0)
        return 0 if a==b else math.inf
    for b,r in zip(ref["cases"],native):
        assert b["id"]==r["id"]
        e=max(compare(b["before"],r["before"]),compare(b["after"],r["after"]))
        exact_status=r["status"] in b["status"]
        declared=r.get("declared_route_verified")
        declared_gate=(b["reference_kind"]=="RNA" or declared is True or (b["functionality"]=="object.constraint_add" and "--pre-promotion" in sys.argv))
        same=e<=2e-6 and exact_status and b["retained_identity"] and r["retained_identity"] and r["undo"] and r["redo"] and declared_gate
        result.append(dict(id=b["id"],functionality=b["functionality"],reference_kind=b["reference_kind"],status="NUMERICAL_MATCH" if same else "FAILED",
            blender=b,rust=r,declared_route_verified=declared,max_abs_error=e if math.isfinite(e) else None,tolerance=2e-6,
            limits="Actual canonical persistent object COPY_LOCATION stack, stable IDs, explicit WORLD targeted context and RNA mutations; no bone/other constraint kinds or UI property editor claim"))
    failed=sum(c["status"]=="FAILED" for c in result)
    sha=hashlib.sha256(BIN.read_bytes()).hexdigest()
    REPORT.write_text(json.dumps(dict(blender=ref["blender"],hash=ref["hash"],passed=len(result)-failed,failed=failed,cases=result,native_binary_sha256=sha),indent=2)+"\n",encoding="utf8")
    print("Persistent constraints MCP",len(result)-failed,"passed;",failed,"failed:",[(c["id"],c["max_abs_error"]) for c in result]);return int(bool(failed))
if __name__=="__main__":
    if "--" in sys.argv and sys.argv[sys.argv.index("--")+1:][:1]==["probe"]:probe(*sys.argv[sys.argv.index("--")+2:])
    else:sys.exit(main())

