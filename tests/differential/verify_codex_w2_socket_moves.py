"""MCP actual ordered catalog Graph move operator integration, 11 Blender IDs."""
from pathlib import Path
import tempfile,json,subprocess,sys,hashlib,os,re
ROOT=Path(__file__).resolve().parents[2];BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
BIN=ROOT/"target/codex_w2_operators/debug/examples/codex_w2_operators.exe";REPORT=ROOT/"mapping/codex_w2_socket_move_parity_report.json"
Kinds={"FLOAT":"Float","INT":"Int","VECTOR":"Vec3","FLOAT_VECTOR":"Vec3","GEOMETRY":"Geometry"}
Prefix={"closure_input_item_move":"Item_","closure_output_item_move":"Item_","closure_to_list_item_move":"List_",
"evaluate_closure_input_item_move":"Item_","evaluate_closure_output_item_move":"Item_","field_to_grid_item_move":"Field_",
"field_to_list_item_move":"Field_","foreach_geometry_element_zone_generation_item_move":"Generation_","foreach_geometry_element_zone_input_item_move":"Input_",
"foreach_geometry_element_zone_main_item_move":"Main_","sample_attribute_items_item_move":"Attribute_"}
def items(c,phase):
    s=c[phase];result=[]
    for item in s["items"]:
        ids={};nums=set()
        for node,ports in s["sockets"].items():
            for direction,dr in [("IN","inputs"),("OUT","outputs")]:
                for n,port,_ in ports[dr]:
                    if n==item["name"] and re.search(r"_\d+$",port):
                        assert node+":"+direction not in ids
                        ids[node+":"+direction]=port;nums.add(int(port.split("_")[-1]))
        assert len(nums)==1 and ids
        num=nums.pop();assert item["identifier"] is None or item["identifier"]==num
        result.append(dict(id=num,name=item["name"],kind=Kinds[item["kind"]],socket_type=item["kind"],structure_type=item["structure"],
            domain=item["domain"],socket_identifiers=ids))
    return result
def port_kind(c,item,side):
    if c["node_type"]=="GeometryNodeFieldToGrid" and side.endswith(":OUT"):return "Grid"
    if c["node_type"] in ("GeometryNodeFieldToList","GeometryNodeClosureToList") and side.endswith(":OUT"):return "List"
    if c["node_type"]=="ShaderNodeRaycast" and side.endswith(":IN"):return "Text"
    if item["structure_type"]=="LIST":return "List"
    return item["kind"]
def build(c):
    its=items(c,"initial");nodes={};inputs={}
    def new(name,ty):
        nodes[name]=dict(id=name,operation={"op":"catalog","bl_idname":ty,"outputs":{}},sockets={})
        inputs[name]={}
    new("Main",c["node_type"])
    pairs={}
    if c["paired"]:
        new("Pair",c["paired"]);pairs["Pair"]="Main"
    for item in its:
        for side,port in item["socket_identifiers"].items():
            node,dr=side.split(":");kind=port_kind(c,item,side)
            if dr=="IN":inputs[node][port]=kind
            else:nodes[node]["operation"]["outputs"][port]={"kind":kind}
    for frm,port,dst,to,valid in c["initial"]["links"]:
        assert valid
        if frm not in nodes:new(frm,"ShaderNodeCombineXYZ");nodes[frm]["operation"]["outputs"][port]={"kind":"Vec3"}
        kind=nodes[frm]["operation"]["outputs"][port]["kind"]
        if dst not in nodes:new(dst,"GeometryNodeListLength" if kind=="List" else "ShaderNodeSeparateXYZ");inputs[dst][to]=kind
        assert inputs[dst][to]==kind
        nodes[dst]["sockets"][to]={"source":"link","value":{"node":frm,"port":port}}
    collection={"owner":"Main","collection":c["collection"],"items":{"prefix":Prefix[c["id"].split(".")[1]],
        "items":its,"next_identifier":max(i["id"] for i in its)+1,"active":its[c["initial"]["active"]]["id"]}}
    return dict(id=c["id"],editor_graph={"graph":{"inputs":{},"nodes":list(nodes.values()),"outputs":{}},"input_types":inputs,
        "collections":[collection],"pairs":pairs,"active_node":c["active_node"]})
def expected(c,phase):
    it=items(c,phase);s=c[phase];ordered={}
    for i in it:
        for side,port in i["socket_identifiers"].items():ordered.setdefault(side,[]).append(port)
    for side,ids in ordered.items():
        n,dr=side.split(":")
        # Confirm actual Blender socket display order, not only collection order.
        ports=s["sockets"][n]["inputs" if dr=="IN" else "outputs"]
        assert [p for _,p,_ in ports if p in ids]==ids,(c["id"],phase,side,ids,ports)
    return dict(items=it,active_index=s["active"],active=it[s["active"]]["id"],ordered_ports=ordered,
        links=sorted([row[:4] for row in s["links"]]))
def main():
    with tempfile.TemporaryDirectory(prefix="w2_socket_diff_",dir=ROOT/"tests") as d:
        d=Path(d);out=d/"out.json"
        subprocess.run([str(BLENDER),"--background","--factory-startup","--threads","1","--python-exit-code","37","--python",str(ROOT/"tests/differential/probe_codex_w2_socket_moves.py"),"--",str(out)],check=True,cwd=ROOT,env={**os.environ,"TEMP":str(d),"TMP":str(d)})
        ref=json.loads(out.read_text("utf8"))
        assert len(ref["cases"])==11 and all(c["verified"] for c in ref["cases"])
        fs=[build(c) for c in ref["cases"]]
        for c in ref["cases"]:
            for phase in ["initial","after","restored","boundary"]:expected(c,phase)
        if "--reference-only" in sys.argv:
            print("Verified 11 real moved socket links, IDs, node context, order, metadata and boundaries; native untested.");return 0
        cmd=[str(BIN)] if "--existing-binary" in sys.argv else ["cargo","run","--quiet","--profile","test","--target-dir","target/codex_w2_operators","-p","aether_mcp","--example","codex_w2_operators"]
        run=subprocess.run(cmd,cwd=ROOT,input=json.dumps({"socket_move_fixtures":fs}),capture_output=True,text=True,check=True)
        native=json.loads(run.stdout)
    assert len(fs)==len(ref["cases"])==len(native)
    result=[]
    for f,b,r in zip(fs,ref["cases"],native):
        assert f["id"]==b["id"]==r["id"]
        declared=r["description"]["rust_native_available"] is True
        same=all(expected(b,phase)==r[phase] for phase in ["initial","after","restored","boundary"]) and r["undo"] and r["redo"] and r["boundary_unchanged"] and r["graph_preserved"] and (declared or "--pre-promotion" in sys.argv)
        result.append(dict(id=f["id"],functionality=f["id"],input=f,seed=None,
            comparison="Actual Blender operator UP/DOWN/boundary FINISHED, typed order/active ID/metadata, valid link on moved item; actual MCP graph mutation/undo/redo stable wires",
            status="EXACT_MATCH" if same else "FAILED",blender=b,rust=r,route_verified=declared,max_abs_error=0 if same else None,tolerance=0,
            limits="Explicit editable native catalog Graph, stable typed port schema/order; no arbitrary dynamic node evaluation, UI or .blend import parity"))
    failed=sum(c["status"]=="FAILED" for c in result)
    with BIN.open("rb") as f:sha=hashlib.file_digest(f,"sha256").hexdigest()
    REPORT.write_text(json.dumps(dict(blender=ref["blender"],hash=ref["hash"],passed=len(result)-failed,failed=failed,cases=result,native_binary_sha256=sha),indent=2)+"\n",encoding="utf8")
    print("Socket item moves",len(result)-failed,"passed;",failed,"failed:",[c["id"] for c in result if c["status"]=="FAILED"])
    return int(bool(failed))
if __name__=="__main__":sys.exit(main())

