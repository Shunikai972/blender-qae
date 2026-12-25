"""Checked A1 kernels at actual MCP entry. Real Blender edit/mask ops and separate
Dyntopo quality comparisons (never exact PBVH mesh identity)."""
from pathlib import Path
import tempfile,json,subprocess,sys,hashlib,os,math
from verify_codex_w2_geometry_mask import REFERENCE as MASK_REFERENCE
from verify_codex_w2_geometry_dyntopo import REFERENCE as DETAIL_REFERENCE,METRICS
ROOT=Path(__file__).resolve().parents[2];BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
REV="d13f752e3b9c";BIN=ROOT/"target/codex_w2_operators/debug/examples/codex_w2_operators.exe";REPORT=ROOT/"mapping/codex_w2_checked_geom_mcp_parity_report.json"
# Measure actual mode toggles in the same sculpt contexts; don't count them as
# separate differential cases. A1 originals remain untouched.
MASK_REFERENCE=MASK_REFERENCE.replace("bpy.ops.object.mode_set(mode='SCULPT')","mode_in=list(bpy.ops.sculpt.sculptmode_toggle());assert mode_in==['FINISHED'] and o.mode=='SCULPT'").replace("bpy.ops.object.mode_set(mode='OBJECT')","mode_out=list(bpy.ops.sculpt.sculptmode_toggle());assert mode_out==['FINISHED'] and o.mode=='OBJECT'").replace("dict(result=list(a),source=src","dict(mode_in=mode_in,mode_out=mode_out,result=list(a),source=src")
DETAIL_REFERENCE=DETAIL_REFERENCE.replace("bpy.ops.object.mode_set(mode='SCULPT')","mode_in=list(bpy.ops.sculpt.sculptmode_toggle());assert mode_in==['FINISHED'] and o.mode=='SCULPT'").replace("bpy.ops.object.mode_set(mode='OBJECT')","mode_out=list(bpy.ops.sculpt.sculptmode_toggle());assert mode_out==['FINISHED'] and o.mode=='OBJECT'").replace("resolution=resolution,toggle=list(a),flood=list(b)","resolution=resolution,toggle=list(a),flood=list(b),mode_in=mode_in,mode_out=mode_out")
def probe_body(d,body):
    p=d/"probe.py";p.write_text(f"""import bpy,json,pathlib
assert tuple(bpy.app.version)==(5,2,2) and bpy.app.build_hash.decode().startswith("{REV}")
D=pathlib.Path(__file__).parent
out={{}}
{body}
(D/"reference.json").write_text(json.dumps(out,allow_nan=False),encoding="utf8")
""",encoding="utf8")
    subprocess.run([str(BLENDER),"--background","--factory-startup","--threads","1","--python-exit-code","37","--python",str(p)],check=True,cwd=ROOT,
        env={**os.environ,"TEMP":str(d),"TMP":str(d)})
    return json.loads((d/"reference.json").read_text("utf8"))
def modal_refs(d):
    rows=[]
    for name in ["loopcut","loopcut_slide","bisect","vert_slide","edge_slide_positive","edge_slide_negative","edge_slide_even","edge_slide_even_flipped"]:
        out=d/(name+".json")
        subprocess.run([str(BLENDER),"--background","--factory-startup","--threads","1","--python-exit-code","37","--python",
            str(ROOT/"tests/differential/probe_codex_w2_modal_mcp.py"),"--",name,str(out)],check=True,cwd=ROOT,env={**os.environ,"TEMP":str(d),"TMP":str(d)})
        rows.append(json.loads(out.read_text("utf8")))
    return rows
def edge_indices(f):
    return sorted(set(tuple(sorted((a,b))) for face in f for a,b in zip(face,face[1:]+face[:1])))
def fixture_modal(b):
    name=b["id"];src=b["source"];edges=edge_indices(src["f"])
    sel={"mode":"EDGE","verts":[],"edges":[],"faces":[],"hidden_verts":[],"hidden_edges":[],"hidden_faces":[],"active_vert":None,"active_face":None}
    if name=="loopcut":
        op="mesh.loopcut";params={"edge":[0,4],"number_cuts":2}
    elif name=="loopcut_slide":
        op="mesh.loopcut_slide";params={"MESH_OT_loopcut":{"edge":[0,4],"number_cuts":2},"TRANSFORM_OT_edge_slide":{"value":0.0}}
    elif name=="bisect":
        op="mesh.bisect";params={"plane_co":[.47,0,0],"plane_no":[1,0,0],"threshold":1e-6}
        sel.update(verts=list(range(len(src["p"]))),edges=list(range(len(edges))),faces=list(range(len(src["f"]))))
    elif name=="vert_slide":
        op="transform.vert_slide";params={"value":.25,"rails":{"4":[5,3]},"correct_uv":False}
        sel.update(mode="VERT",verts=[4],active_vert=4)
    else:
        op="transform.edge_slide";value,even,flip={"edge_slide_positive":(.25,False,False),"edge_slide_negative":(-.5,False,False),
            "edge_slide_even":(.25,True,False),"edge_slide_even_flipped":(.25,True,True)}[name]
        params={"value":value,"use_even":even,"flipped":flip,"use_clamp":True,"correct_uv":False,"active_vertex":7,
            "rails":{"1":[2,0],"4":[5,3],"7":[8,6]}}
        sel.update(verts=[1,4,7],edges=[edges.index((1,4)),edges.index((4,7))],active_vert=7)
    return dict(id=name,kind="modal",source=src,op=op,params=params,setup={"selection":sel})
def fixture_mask(name,b):
    src=dict(p=[[x/3,y/2,0] for y in range(3) for x in range(4)],
        f=[[i,i+1,i+5,i+4] for y in range(2) for x in range(3) for i in [4*y+x]])
    setup={"mask":b["source"]}
    if b["hidden_vert_actual"]:setup["hide_vert"]=b["hidden_vert_actual"]
    if b["hidden_face_actual"]:setup["hide_poly"]=b["hidden_face_actual"]
    return dict(id=name,kind="mask",source=src,setup=setup,op="sculpt.mask_filter",params={"filter_type":name.replace("_hidden",""),"iterations":2,"auto_iteration_count":False})
def fixture_detail(name,b):
    return dict(id=name,kind="detail",source=b["source"],op="sculpt.detail_flood_fill",params={"resolution":b["resolution"],"passes":12})
def sortvs(rows):return sorted(rows,key=lambda p:tuple(round(x,6) for x in p))
def err(a,b):
    if len(a)!=len(b):return None
    return max((abs(x-y) for u,v in zip(a,b) for x,y in zip(u,v)),default=0.0)
def topo(p,f):
    p=[tuple(round(z,6) for z in v) for v in p]
    return sorted(tuple(sorted(p[i] for i in face)) for face in f)
def sorted_edges(rows):
    return sorted([sortvs(e) for e in rows],key=lambda e:tuple(round(v,6) for p in e for v in p))
def compare_modal(f,b,r):
    a=r["final"];z=b["final"]
    e=err(sortvs(a["p"]),sortvs(z["p"]))
    ev=err(sortvs(a["selected_vertices"]),sortvs(z["selected_vertices"]))
    ae,be=sorted_edges(a["selected_edges"]),sorted_edges(z["selected_edges"])
    ee=err([v for p in ae for v in p],[v for p in be for v in p])
    top=topo(a["p"],a["f"])==topo(z["p"],z["f"])
    same=b["status"]==["FINISHED"] and not r["reply"]["isError"] and r["undo"] and r["redo"] and top and None not in [e,ev,ee] and max(e,ev,ee)<=1e-6
    return dict(id=f["id"],functionality=f["op"],status="NUMERICAL_MATCH" if same else "FAILED",input=f,seed=None,
        comparison="Actual direct bpy numeric operator, mesh coordinates/topology and selected vertex/edge coordinates, native scene transaction undo/redo",
        topology_equal=top,max_abs_error=e,selection_vertex_max_abs_error=ev,selection_edge_max_abs_error=ee,tolerance=1e-6,blender=b,rust=r,
        limits="Explicit selected mesh and incident rails/seed/plane; no mouse/viewport, proportional vertex slide [0,1] only")
def compare_mask(f,b,r):
    raw=r["mask_state"].get("mask") or []
    e=max((abs(a-v) for a,v in zip(raw,b["values"])),default=0.) if len(raw)==len(b["values"]) else None
    same=b["result"]==["FINISHED"] and not r["reply"]["isError"] and r["undo"] and r["redo"] and r["mask_state"]["sculpt_active"] and not r["mask_state"]["dyntopo"] and b["mode_in"]==b["mode_out"]==["FINISHED"] and r["mode_gate"] and e is not None and e<=1e-6 and r["mask_state"]["hide_vert"]==b["hidden_vert_actual"] and r["mask_state"]["hide_poly"]==b["hidden_face_actual"]
    return dict(id=f["id"],functionality=f["op"],status="NUMERICAL_MATCH" if same else "FAILED",input=f,seed=None,
        comparison="Actual Blender sculpt mask_filter FLOAT POINT array and hidden state; native MCP explicit sculpt context and transaction undo/redo",
        max_abs_error=e,tolerance=1e-6,blender=b,rust=r,limits="Mesh filter backend only; no PBVH dyntopo or brush mouse replay")
def compare_detail(f,b,r,m):
    a,z,s=m["native"],m["reference"],m["source"]
    issues=[];bad=[];res=m["resolution"];target=1/res
    for n,v in [('native',a),('Blender',z)]:
        if "error" in v:
            bad.append(n+":"+v["error"]);continue
        if v["faces"]!=v["triangles"] or v["euler"]!=s["euler"] or v["components"]!=s["components"] or v["bad_incidences"]!=0 or v["signed_volume"]<=0:bad.append(n+": topology or orientation")
        if max(v["distance_to_source"],v["distance_from_source"])>target:issues.append(n+": sampled source deviation exceeds max edge")
        if abs(v["area"]-s["area"])/s["area"]>.02:issues.append(n+": area deviation >2%")
        if v["edge_max"]>target+1e-6:issues.append(n+": edge exceeds requested detail")
    if r["reply"]["isError"] or not r["undo"] or not r["redo"] or not r["mask_state"]["dyntopo"] or b["toggle"]!=["FINISHED"] or b["flood"]!=["FINISHED"] or b["mode_in"]!=["FINISHED"] or b["mode_out"]!=["FINISHED"] or not r["mode_gate"]:bad.append("Actual MCP/context/status/undo gate")
    return dict(id=f["id"],functionality=f["op"],status="QUALITY_COMPARISON" if not bad and not issues else "FAILED",input=f,seed=None,
        comparison="Actual Blender Dyntopo mode constant detail and independent native adaptive scheduler, closed triangle manifold/area/edge/sampled deviation, no point or face identity",
        quality_issues=bad+issues,requested_max_edge=target,requested_min_edge=target*.4,metrics=m,rust=r,
        limits="Independent conforming split/collapse quality, not PBVH topology identity")
def main():
    with tempfile.TemporaryDirectory(prefix="w2_checked_geom_",dir=ROOT/"tests") as d:
        d=Path(d);modal=modal_refs(d);masks=probe_body(d,MASK_REFERENCE);details=probe_body(d,DETAIL_REFERENCE)
        fs=[fixture_modal(b) for b in modal]+[fixture_mask(n,b) for n,b in masks.items()]+[fixture_detail(n,b) for n,b in details.items()]
        assert len(fs)==23
        if "--reference-only" in sys.argv:
            print("References",len(modal),"modal",len(masks),"mask",len(details),"dyntopo (quality)");return 0
        cmd=[str(BIN)] if "--existing-binary" in sys.argv else ["cargo","run","--quiet","--profile","test","--target-dir","target/codex_w2_operators","-p","aether_mcp","--example","codex_w2_operators"]
        run=subprocess.run(cmd,cwd=ROOT,input=json.dumps({"checked_geom_fixtures":fs}),capture_output=True,text=True,check=True)
        native=json.loads(run.stdout);assert len(native)==len(fs)
        refs={b["id"]:b for b in modal};refs.update(masks);refs.update(details)
        for f,r in zip(fs,native):
            assert f["id"]==r["id"]
            if f["kind"]=="detail":
                x=details[f["id"]]
                if r["reply"]["isError"]:x["native"]={"error":json.dumps(r["reply"])}
                else:
                    n=r["final"].copy();n["seconds"]=r["seconds"]
                    n.update({k:r["reply"]["structuredContent"].get(k) for k in ["splits","collapses"]})
                    x["native"]=n
        (d/"results.json").write_text(json.dumps(details),encoding="utf8");metrics=probe_body(d,METRICS)
        rows=[]
        for f,r in zip(fs,native):
            b=refs[f["id"]]
            rows.append(compare_modal(f,b,r) if f["kind"]=="modal" else compare_mask(f,b,r) if f["kind"]=="mask" else compare_detail(f,b,r,metrics[f["id"]]))
    failed=sum(r["status"]=="FAILED" for r in rows);num=sum(r["status"]=="NUMERICAL_MATCH" for r in rows);quality=sum(r["status"]=="QUALITY_COMPARISON" for r in rows)
    with BIN.open("rb") as f:sha=hashlib.file_digest(f,"sha256").hexdigest()
    REPORT.write_text(json.dumps(dict(blender="5.2.2 LTS",hash=REV,passed=len(rows)-failed,failed=failed,numerical_matches=num,quality_comparisons=quality,cases=rows,native_binary_sha256=sha),indent=2,allow_nan=False)+"\n",encoding="utf8")
    print("Checked geometry MCP",num,"NUMERICAL",quality,"QUALITY",failed,"failed:",[(r["id"],r["status"],r.get("quality_issues")) for r in rows if r["status"]=="FAILED"])
    return int(bool(failed))
if __name__=="__main__":sys.exit(main())

