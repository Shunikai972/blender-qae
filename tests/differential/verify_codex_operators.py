"""Real Blender 5.2.2 vs AETHER operator.execute; workspace-local differential evidence."""
from pathlib import Path
import copy
import hashlib
import json
import math
import random
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
REV = "d13f752e3b9c"
REPORT = ROOT / "mapping/codex_operators_parity_report.json"
BIN = ROOT / "target/codex_operators/debug/examples" / ("codex_operators.exe" if sys.platform=="win32" else "codex_operators")
def sha(p):
    with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
def route_sources():
    return {p:sha(ROOT/p) for p in ["crates/aether_mcp/src/ops_codex_advanced.rs",
          "crates/aether_mcp/src/lib.rs","crates/aether_mcp/src/route_index.rs","crates/aether_mcp/src/ops_wave139.rs",
          "crates/aether_mcp/examples/codex_operators.rs"]}


def fixtures():
    verts=[[0,0,0],[2,0,0],[2,1,0],[0,1,0],[3,0,0],[4,0,0],[3,1,0],[5,0,1]]
    faces=[[0,1,2,3],[4,5,6]]
    uvs=[dict(name=n,face_corner_uvs=[[[k+i/8,j+i/4] for i in range(len(f))] for j,f in enumerate(faces)])
         for k,n in enumerate(["Unchanged","Ink"])]
    groups=[dict(name="Arm",weights=[[0,1],[1,.125],[2,.25],[3,0],[5,.875],[6,.0625]]),
            dict(name="Coat",weights=[[0,.25],[1,.375],[3,.0625],[4,.09375],[7,.5]])]
    out=[]
    def case(n,id,params=None,selected=(0,),**mods):
        f=dict(name=n,op=id,params={"object":"Fixture",**(params or {})},selected=list(selected),vertices=verts,faces=faces,uvs=uvs,groups=groups)
        f.update(mods);out.append(copy.deepcopy(f))
    for op in ["mesh.uvs_rotate","mesh.uvs_reverse"]:
        ab=op.split(".")[1]
        case(ab+"_active_second_one_face",op,{"uv_layer":"Ink"})
        case(ab+"_all_faces",op,{"uv_layer":"Unchanged"},(0,1))
        case(ab+"_none_selected",op,{"uv_layer":"Ink"},())
        case(ab+"_no_layer",op,uvs=[])
    case("rotate_ccw", "mesh.uvs_rotate",{"use_ccw":True,"uv_layer":"Ink"},(0,1))
    case("rotate_only_layer_default", "mesh.uvs_rotate",uvs=uvs[:1])
    modes=[("invert",{}),("invert",{"auto_assign":False,"auto_remove":False}),("invert",{"group_select_mode":"ALL"}),
           ("quantize",{"steps":4}),("quantize",{"group_select_mode":"ALL","steps":7}),
           ("levels",{"gain":1.75,"offset":-.125}),("levels",{"gain":3.0,"offset":.0625,"group_select_mode":"ALL"}),
           ("normalize",{}),("clean",{}),("clean",{"limit":.125,"keep_single":True}),
           ("clean",{"limit":.375,"group_select_mode":"ALL"})]
    for i,(op,params) in enumerate(modes):
        case(f"{op}_{i}","object.vertex_group_"+op,{"active_group":"Arm",**params})
    for i,(op,params) in enumerate([("levels",{"offset":.125}),("invert",{}),("normalize",{}),("quantize",{"steps":6}),("clean",{"limit":.125})]):
        case(f"selected_{op}","object.vertex_group_"+op,{"active_group":"Coat","vertices":[1,3,7],**params})
    case("default_single_group_normalize","object.vertex_group_normalize",groups=groups[1:])
    case("negative_no_groups","object.vertex_group_levels",groups=[],expect_error="no_groups")
    for name,args,locks in [("default_locked_active",{"active_group":"Arm"},[]),("unlocked",{"lock_active":False},[]),("persistent_group_lock",{"lock_active":False},[1]),("selected_vertices",{"active_group":"Coat","vertices":[1,3,7]},[])]:
        case("normalize_all_"+name,"object.vertex_group_normalize_all",args,locked=locks)
    case("normalize_all_zero_sparse","object.vertex_group_normalize_all",{"lock_active":False},groups=[dict(name="A",weights=[[0,0],[1,0]]),dict(name="B",weights=[[1,0],[2,.2]])])
    # Reproducible sparse assignments for non-binary input, locked sums > 1, all-zero
    # multi-membership, and a disconnected/unassigned tail. Inputs go into the report.
    for seed,short,params in [(162,"normalize_all",{"lock_active":False}),(163,"quantize",{"steps":997}),
              (164,"invert",{"auto_assign":False}),(165,"levels",{"offset":-.27,"gain":1.93}),(166,"clean",{"limit":.375})]:
        rng=random.Random(seed)
        valid=verts+[[rng.randint(-12,12) for _ in range(3)] for _ in range(16)]
        g=[dict(name="G"+str(j),weights=[[i,rng.choice([rng.random(),.0,.375,1.])] for i in range(len(valid)-1) if rng.random()<.66]) for j in range(5)]
        opts=dict(params,group_select_mode="ALL",active_group="G1")
        locks=[0,3] if short=="normalize_all" else []
        case("seeded_"+short,"object.vertex_group_"+short,opts,vertices=valid,groups=g,locked=locks,seed=seed)
    keys=[dict(name=name,value=value,offsets=[[0,0,(i%3)*delta] for i in range(len(verts))]) for name,value,delta in [("Basis",0,0),("Smile",.5,.125),("Blink",.875,-.25)]]
    case("shape_key_clear_preserves_blocks","object.shape_key_clear",shape_keys=keys)
    bounded_keys=copy.deepcopy(keys);bounded_keys[2]["value"]=-.625
    case("shape_key_clear_with_custom_bounds","object.shape_key_clear",{"slider_bounds":{"Smile":[.25,1.],"Blink":[-1.,-.125]}},shape_keys=bounded_keys)
    case("negative_shape_key_absent","object.shape_key_clear",expect_error="no_keys")
    case("negative_all_groups_locked","object.vertex_group_normalize_all",{"lock_active":False},locked=[0,1],expect_error="all_locked")
    return out

def blender_reference(job,out):
    import bpy
    import bmesh
    if tuple(bpy.app.version)!=(5,2,2) or not bpy.app.build_hash.decode().startswith(REV):
        raise RuntimeError("Unexpected Blender build")
    result=[]
    for f in json.loads(Path(job).read_text("utf8")):
        bpy.ops.object.select_all(action="DESELECT")
        m=bpy.data.meshes.new("FixtureMesh")
        m.from_pydata(f["vertices"],[],f["faces"]);m.update()
        ob=bpy.data.objects.new("Fixture",m);bpy.context.collection.objects.link(ob)
        ob.select_set(True);bpy.context.view_layer.objects.active=ob
        p=f["params"].copy();p.pop("object")
        for u in f["uvs"]:
            layer=m.uv_layers.new(name=u["name"],do_init=False)
            for poly,uvs in zip(m.polygons,u["face_corner_uvs"]):
                for li,uv in zip(poly.loop_indices,uvs):layer.uv[li].vector=uv
        if "uv_layer" in p:m.uv_layers.active=m.uv_layers[p.pop("uv_layer")]
        for g in f["groups"]:
            group=ob.vertex_groups.new(name=g["name"])
            for i,w in g["weights"]:group.add([i],w,"REPLACE")
        for i in f.get("locked",[]):ob.vertex_groups[i].lock_weight=True
        if "active_group" in p:ob.vertex_groups.active_index=ob.vertex_groups[p.pop("active_group")].index
        for k in f.get("shape_keys",[]):
            key=ob.shape_key_add(name=k["name"],from_mix=False)
            for i,offset in enumerate(k["offsets"]):key.data[i].co=[v+d for v,d in zip(f["vertices"][i],offset)]
            if k["name"] in p.get("slider_bounds",{}):
                lo,hi=p["slider_bounds"][k["name"]]
                key.slider_min=lo;key.slider_max=hi
            key.value=k["value"]
        p.pop("slider_bounds",None)
        def snap():
            return dict(shape_keys=[dict(name=k.name,value=k.value,offsets=[[a-b for a,b in zip(pt.co,m.vertices[i].co)] for i,pt in enumerate(k.data)]) for k in (m.shape_keys.key_blocks if m.shape_keys else [])],vertices=[list(v.co) for v in m.vertices],faces=[list(x.vertices) for x in m.polygons],
             groups=[[g.name,[next((w.weight for w in v.groups if w.group==g.index),None) for v in m.vertices]] for g in ob.vertex_groups],
             uvs=[dict(name=u.name,face_corner_uvs=[[list(u.uv[i].vector) for i in face.loop_indices] for face in m.polygons]) for u in m.uv_layers])
        initial=snap()
        module,name=f["op"].split(".")
        op=getattr(getattr(bpy.ops,module),name);vertices=p.pop("vertices",None)
        editing=(module=="mesh" or vertices is not None)
        if editing:
            bpy.ops.object.mode_set(mode="EDIT")
            bpy.ops.mesh.select_mode(type="FACE" if module=="mesh" else "VERT")
            bpy.ops.mesh.select_all(action="DESELECT")
            bm=bmesh.from_edit_mesh(m)
            if module=="mesh":
                bm.faces.ensure_lookup_table()
                for i in f["selected"]:bm.faces[i].select_set(True)
            else:
                bm.verts.ensure_lookup_table()
                for i in vertices:bm.verts[i].select_set(True)
            bmesh.update_edit_mesh(m,loop_triangles=False,destructive=False)
        start=time.perf_counter();err=None
        if f.get("expect_error")=="no_groups":
            if op.poll():raise AssertionError("Expected Blender poll refusal: no groups")
            try: op(**p)
            except RuntimeError as e:
                if "poll()" not in str(e) and "context" not in str(e):raise
                err=str(e)
            else:raise AssertionError("Expected poll exception")
        elif f.get("expect_error") in ("no_keys","all_locked"):
            try:
                status=op(**p)
            except RuntimeError as e:
                msg=str(e).lower()
                if f["expect_error"]=="all_locked" and "all groups are locked" not in msg:raise
                if f["expect_error"]=="no_keys" and not any(k in msg for k in ("poll()","context","shape key")):raise
                err=str(e)
            else:
                if status!={"CANCELLED"}:raise AssertionError((f["name"],status,"expected cancellation"))
                err="CANCELLED"
        else:
            status=op(**p)
            if status!={"FINISHED"}:raise AssertionError((f["name"],status))
        dt=(time.perf_counter()-start)*1000
        if editing:bpy.ops.object.mode_set(mode="OBJECT")
        s=snap()
        result.append(dict(name=f["name"],ok=err is None,error=err,initial=initial,state=s,elapsed_ms=dt))
        bpy.data.objects.remove(ob,do_unlink=True);bpy.data.meshes.remove(m)
    Path(out).write_text(json.dumps(dict(version=bpy.app.version_string,hash=bpy.app.build_hash.decode(),cases=result)),encoding="utf8")

def differences(ref,test):
    errors=[];strict=True;max_abs=0.;max_rel=0.
    def walk(a,b,p):
        nonlocal strict,max_abs,max_rel
        if isinstance(a,dict) and isinstance(b,dict) and a.keys()==b.keys():
            for k in a:walk(a[k],b[k],p+"/"+k)
        elif isinstance(a,list) and isinstance(b,list) and len(a)==len(b):
            for i,(x,y) in enumerate(zip(a,b)):walk(x,y,f"{p}/{i}")
        elif p.startswith("/faces/") and not isinstance(a,list) and not isinstance(b,list):
            if type(a) is not int or type(b) is not int or a!=b:
                strict=False;errors.append(p)
        elif type(a) is bool or type(b) is bool:
            if type(a) is not type(b) or a!=b:strict=False;errors.append(p)
        elif type(a) in (float,int) and type(b) in (float,int):
            d=abs(a-b)
            if not math.isfinite(d):raise AssertionError("Nonfinite output")
            max_abs=max(max_abs,d)
            if a!=0:max_rel=max(max_rel,d/abs(a))
            strict &= a==b
        elif a!=b:
            strict=False;errors.append(p)
    walk(ref,test,"")
    return max_abs,max_rel,strict,errors

def stdio_control():
    """Same AetherEngine::serve_stdio used by aether mcp-stdio; no new renderer/CLI link."""
    def call(id,op,args):
        return dict(jsonrpc="2.0",id=id,method="tools/call",params={"name":"operator.execute","arguments":{"idname":op,"params":args}})
    msgs=[dict(jsonrpc="2.0",id=1,method="initialize",params={}),
          call(2,"mesh.primitive_cube_add",{"name":"RPCPatch"}),
          call(3,"object.vertex_group_assign_new",{"object":"RPCPatch","name":"Paint"}),
          call(4,"object.vertex_group_levels",{"object":"RPCPatch","active_group":"Paint","gain":.25}),
          call(5,"object.vertex_group_levels",{"object":"RPCPatch","gain":"invalid"}),
          dict(jsonrpc="2.0",id=6,method="resources/read",params={"uri":"aether://scene/current"})]
    cmd=[str(BIN),"--mcp-stdio"]
    run=subprocess.run(cmd,cwd=ROOT,input="".join(json.dumps(m)+"\n" for m in msgs),capture_output=True,text=True)
    if run.returncode:raise RuntimeError(run.stderr)
    rr={r["id"]:r["result"] for r in map(json.loads,filter(None,run.stdout.splitlines()))}
    assert set(rr)==set(range(1,7)) and all(not rr[i]["isError"] for i in [2,3,4]) and rr[5]["isError"],rr
    scene=json.loads(rr[6]["contents"][0]["text"])
    ob=next(o for o in scene["objects"].values() if o["name"]=="RPCPatch")
    group=next(g for g in ob["source_mesh"]["vertex_groups"] if g["name"]=="Paint")
    weights=sorted(group["weights"]);assert weights==[[i,.25] for i in range(8)],weights
    return dict(status="EXACT_MATCH",transport="AetherEngine::serve_stdio, newline-delimited JSON-RPC",requests=len(msgs),
                weights_after_valid_then_invalid_call=weights,bad_call_error=rr[5]["content"][0]["text"],
                not_counted_as_differential=True)

def main():
    fs=fixtures()
    with tempfile.TemporaryDirectory(prefix="codex_operators_",dir=ROOT/"tests") as temp:
        job=Path(temp)/"fixtures.json";ref=Path(temp)/"ref.json"
        job.write_text(json.dumps(fs),encoding="utf8")
        subprocess.run([str(BLENDER),"--background","--factory-startup","--threads","1","--python-exit-code","37","--python",str(Path(__file__).resolve()),"--","probe",str(job),str(ref)],check=True,cwd=ROOT)
        reference=json.loads(ref.read_text("utf8"))
        if "--reference-only" in sys.argv or "--reference-checkpoint" in sys.argv:
            if "--reference-checkpoint" in sys.argv:
                if REPORT.exists() and json.loads(REPORT.read_text("utf8")).get("passed",0):
                    raise SystemExit("Preserving existing measured differential report")
                evidence=[dict(id=f["name"],functionality=f["op"],input=f,seed=f.get("seed"),comparison="reference only",
                    blender=r,rust=None,max_abs_error=None,max_relative_error=None,tolerance=1e-6,status="NOT_TESTED",
                    limits="Native build/run still required; not a differential pass",duration_ms={"blender":r["elapsed_ms"],"rust":None})
                    for f,r in zip(fs,reference["cases"])]
                REPORT.write_text(json.dumps(dict(blender=reference["version"],hash=reference["hash"],passed=0,failed=0,
                    not_tested=len(evidence),cases=evidence),indent=2)+"\n",encoding="utf8")
            print("Blender", reference["version"], reference["hash"],len(reference["cases"]),"reference cases");return
        before_build=route_sources()
        build=subprocess.run(["cargo","build","--quiet","--profile","test","--target-dir","target/codex_operators","-p","aether_mcp","--example","codex_operators"],cwd=ROOT)
        build.check_returncode()
        binary_digest=sha(BIN)
        run=subprocess.run([str(BIN)],cwd=ROOT,input=json.dumps({"fixtures":fs}),capture_output=True,text=True)
        if run.returncode:raise RuntimeError(run.stderr)
        rust=json.loads(run.stdout)["cases"]
    assert len(reference["cases"])==len(rust)==len(fs)
    cases=[]
    for f,r,z in zip(fs,reference["cases"],rust):
        x=z["native"];old=z["historical_kernel"];assert r["name"]==x["name"]==f["name"]
        tol=1e-6
        init_abs,_,_,init_paths=differences(r["initial"],x["initial"])
        mx,rel,exact,errpaths=differences(r["state"],x["state"])
        om,_,_,op=differences(r["state"],old["state"])
        negative=f.get("expect_error")
        error_class={"no_groups":"no vertex groups","no_keys":"no shape keys","all_locked":"all groups are locked"}
        statusok=x["ok"]==r["ok"] and (not negative or (error_class[negative] in x["error"].lower() if x["error"] else False))
        passed=statusok and not errpaths and mx<=tol and not init_paths and init_abs<=tol
        status=("EXACT_MATCH" if exact else "NUMERICAL_MATCH") if passed else "FAILED"
        cases.append(dict(id=f["name"],functionality=f["op"],input=f,seed=f.get("seed"),comparison="full ordered mesh topology, all UV corners/layers, sparse weights incl. null, error/poll",blender=r,rust=x,
              initial_max_abs_error=init_abs,initial_structural_mismatches=init_paths,max_abs_error=mx,max_relative_error=rel,tolerance=tol,status=status,structural_mismatches=errpaths,limits="one mesh per call, explicit active group/layer, no live UI",
              historical_kernel_control=dict(ok=old["ok"],max_abs_error=om,structural_mismatches=op,matched=not op and om<=tol and old["ok"]==r["ok"]),duration_ms=dict(blender=r["elapsed_ms"],rust=x["elapsed_ms"])))
    fail=sum(c["status"]=="FAILED" for c in cases)
    smoke=stdio_control()
    if route_sources()!=before_build:raise RuntimeError("Dispatcher or operator sources changed during validation; repeat on stable inputs.")
    report=dict(binary_sha256=binary_digest,source_hashes=before_build,mcp_stdio_smoke=smoke,blender=reference["version"],hash=reference["hash"],passed=len(cases)-fail,failed=fail,cases=cases)
    REPORT.write_text(json.dumps(report,indent=2,ensure_ascii=False)+"\n",encoding="utf8")
    print("operator.execute:",len(cases)-fail,"passed;",fail,"failed:",[c["id"] for c in cases if c["status"]=="FAILED"])
    return bool(fail)

if __name__=="__main__":
    if "--" in sys.argv and sys.argv[sys.argv.index("--")+1:][:1]==["probe"]:
        blender_reference(*sys.argv[sys.argv.index("--")+2:])
    else:sys.exit(main())

