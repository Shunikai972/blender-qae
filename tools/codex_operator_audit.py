"""Read-only evidence audit. Never execute arbitrary discovered operators."""
from collections import Counter, defaultdict
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT=Path(__file__).resolve().parents[1]
OUT=ROOT/"mapping/codex_operator_audit.json"
SRC=ROOT/"crates/aether_mcp/src"
BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
TOKEN=re.compile(r'(?<![\w.])([a-z][a-z0-9_]*\.[a-z][a-z0-9_]*)\b')
STRING=re.compile(r'"([a-z][a-z0-9_]*\.[a-z][a-z0-9_]*)"')
ADV="crates/aether_mcp/src/ops_codex_advanced.rs"
def read(p):return json.loads(p.read_bytes())
def short(p):return p.relative_to(ROOT).as_posix()
def digest(p):
    with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
def probe(out):
    import bpy
    if tuple(bpy.app.version)!=(5,2,2) or not bpy.app.build_hash.decode().startswith("d13f752e3b9c"):raise RuntimeError("Blender version mismatch")
    ids=[]
    for group in dir(bpy.ops):
        if group.startswith("_"): continue
        for op in dir(getattr(bpy.ops,group)):
            if not op.startswith("_"):
                rna=getattr(getattr(bpy.ops,group),op).get_rna_type()
                if "_OT_" not in rna.identifier:raise AssertionError(rna.identifier)
                ids.append(group+"."+op)
    Path(out).write_text(json.dumps(dict(version=bpy.app.version_string,hash=bpy.app.build_hash.decode(),ids=sorted(set(ids)),factory_brush_revert_poll=bpy.ops.brush.asset_revert.poll())),encoding="utf8")

def source_evidence(ids):
    refs=defaultdict(list);testrefs=defaultdict(list);reports=defaultdict(list)
    for p in sorted(SRC.glob("*.rs")):
        content=p.read_text("utf8");name=short(p);in_test=False
        for no,line in enumerate(content.splitlines(),1):
            if "#[cfg(test)]" in line:in_test=True
            s=line.split("//")[0]
            for id in set(STRING.findall(s)) & ids:
                if in_test:testrefs[id].append([name,no]);continue
                kind="match_pattern" if "=>" in s and s.lstrip().startswith('"') else ("route_table" if p.name=="route_index.rs" else "literal")
                refs[id].append([name,no,kind])
    for folder in (ROOT/"crates/aether_mcp/tests",ROOT/"tests/differential"):
        for p in sorted(folder.glob("*")):
            if p.suffix not in (".rs",".py"):continue
            for no,line in enumerate(p.read_text("utf8",errors="replace").splitlines(),1):
                for id in set(TOKEN.findall(line.split("#")[0].split("//")[0])) & ids:
                    testrefs[id].append([short(p),no])
    for p in sorted((ROOT/"mapping").glob("*report*.json")):
        if p.name.startswith("codex_swarm") or p.name=="codex_operators_parity_report.json":continue
        for id in set(TOKEN.findall(p.read_text("utf8",errors="replace"))) & ids:
            reports[id].append(short(p))
    return refs,testrefs,reports

def main():
    with tempfile.TemporaryDirectory(prefix="operator_audit_",dir=ROOT/"tests") as tmp:
        dst=Path(tmp)/"live.json"
        subprocess.run([str(BLENDER),"--background","--factory-startup","--threads","1","--python-exit-code","37","--python",str(Path(__file__).resolve()),"--","probe",str(dst)],check=True,cwd=ROOT)
        live=read(dst)
    if "--inventory-only" in sys.argv:
        print("Blender",live["version"],live["hash"],"RNA operator count",len(live["ids"]));return
    hist=read(ROOT/"mapping/operator_behavior_matrix.json")
    inventory={o["idname"] for o in read(ROOT/"mapping/operators.json")["runtime_operators"]}
    ids=sorted(inventory|set(live["ids"]));idset=set(ids)
    preliminary="--source-only" in sys.argv
    if preliminary and OUT.exists() and read(OUT).get("runtime_describe_probed"):raise SystemExit("Preserving existing runtime-verified audit")
    if preliminary:
        actual={"fresh_engine_brush_revert":None}
        described={id:[None,None,"NOT_PROBED"] for id in ids}
    else:
        evidence=read(ROOT/"mapping/codex_operators_parity_report.json")
        binary=ROOT/"target/codex_operators/debug/examples"/("codex_operators.exe" if sys.platform=="win32" else "codex_operators")
        if not binary.is_file() or digest(binary)!=evidence.get("binary_sha256") or any(digest(ROOT/p)!=h for p,h in evidence.get("source_hashes",{}).items()):
            raise RuntimeError("Run verify_codex_operators.py first; audit must use the exact verified native binary and route sources")
        run=subprocess.run([str(binary)],cwd=ROOT,input=json.dumps({"catalog":ids}),capture_output=True,text=True)
        if run.returncode:raise RuntimeError(run.stderr)
        actual=json.loads(run.stdout)
        described={row[0]:row[1:] for row in actual["catalog"]}
    assert set(described)==idset
    recorded={o["idname"]:o["status"] for o in hist["operators"]}
    refs,tests,historical_reports=source_evidence(idset)
    report={"hash":live["hash"],"cases":[]} if preliminary else read(ROOT/"mapping/codex_operators_parity_report.json")
    assert report["hash"]==live["hash"]
    successful=defaultdict(list);failed=defaultdict(list)
    for c in report["cases"]:
        (successful if c["status"] in ("NUMERICAL_MATCH","EXACT_MATCH") else failed)[c["functionality"]].append(c["id"])
    findings={
        "object.shape_key_clear":("DESTRUCTIVE_BEHAVIOR_CORRECTED","Old path unconditionally cleared shape key blocks, not their weights; official Blender preserves blocks and clamps to slider bounds.","ops_wave59.rs","m.shape_keys.clear();","editors/object/object_shapekey.cc","kb.curval = clamp_f"),
        "object.vertex_group_levels":("IGNORED_SUBSET_CORRECTED","Old dispatched Wave142 applies gain/offset to every group and vertex; official implementation receives a subset and respects selection.","ops_wave142.rs",'"object.vertex_group_levels" =>',"editors/object/object_vgroup.cc","static void vgroup_levels_subset"),
        "object.vertex_group_normalize_all":("WRONG_DIMENSION_CORRECTED","Old Wave59 scaled each group's maximum independently; Blender normalizes the sum per vertex taking locks into account.","ops_wave59.rs",'"object.vertex_group_normalize" | "object.vertex_group_normalize_all" =>',"blenkernel/intern/deform.cc","void BKE_defvert_normalize_ex"),
        "mesh.uvs_rotate":("WRONG_PARAMETERS_CORRECTED","Old kernel creates a layer if absent, mutates every face on the last layer and always rotates left; Blender cycles active UVs of selected faces with RNA use_ccw.","ops_wave56.rs",'"mesh.uvs_rotate" =>',"bmesh/operators/bmo_utils.cc","void bmo_rotate_uvs_exec"),
        "mesh.uvs_reverse":("IGNORED_SELECTION_CORRECTED","Old kernel reverses all faces on last layer; Blender reverses only selected faces on active UV layer.","ops_wave56.rs",'"mesh.uvs_reverse" =>',"bmesh/operators/bmo_utils.cc","void bmo_reverse_uvs_exec"),
        "object.shape_key_remove":("PARTIAL_DESTRUCTIVE_PARAMETER_IGNORED","Unpatched Wave59 pops the last shape block. It ignores RNA all/apply_mix and the active/selected keys and locks; Blender's remove operator distinguishes these paths. Audited statically; not exercised against user data.","ops_wave59.rs",'"object.shape_key_remove" => { m.shape_keys.pop(); }',"editors/object/object_shapekey.cc","static wmOperatorStatus shape_key_remove_exec"),
        "object.shape_key_mirror":("GEOMETRIC_APPROXIMATION","Unpatched Wave59 negates X on every offset of the last key. No mirrored vertex mapping, active shape lock check or use_topology handling. Audited statically.","ops_wave59.rs",'"object.shape_key_mirror" => {',"editors/object/object_shapekey.cc","static wmOperatorStatus shape_key_mirror_exec"),
        "brush.asset_revert":("FALSE_SUCCESS_REPLACED_BY_EXPLICIT_REFUSAL","The previous Wave139 match returned reverted=true without reading or changing the brush. Now both the route table and legacy dispatcher explicitly refuse; the IR has no writable non-local brush asset with restore provenance. No active brush asset operation is claimed as implemented.","ops_wave139.rs",'"brush.asset_revert" => Err(AetherError::InvalidInput', "editors/sculpt_paint/brush_asset_ops.cc","static bool brush_asset_revert_poll"),
        "text.to_3d_object":("GEOMETRIC_APPROXIMATION","Rust text_to_quad_mesh uses glyph-code-scaled rectangular prisms and sets MESH; does not preserve Blender FONT data or typography.","ops_wave162.rs","let h_mod =",None,None),
        "object.add_modifier_menu":("CONTEXT_REQUIRED_NOT_COMPUTATION","Explicit refusal is a route, not a headless implementation of the editor menu.","route_index.rs",'("object.add_modifier_menu", "UNSUPPORTED")',None,None),
        "object.transform_to_mouse":("CONTEXT_REQUIRED_NOT_COMPUTATION","Viewport pointer transform is correctly refused by the route table; no claim of native evaluation.","route_index.rs",'("object.transform_to_mouse", "UNSUPPORTED")',None,None),
    }
    def cite(path,needle):
        lines=path.read_text("utf8").splitlines()
        return dict(path=short(path),line=next(i for i,s in enumerate(lines,1) if needle in s),source_sha256=digest(path))
    details=[]
    for id,(flag,summary,rs,needle,cpp,cneedle) in findings.items():
        evidence=[cite(SRC/rs,needle)]
        if cpp:evidence.append(cite(ROOT/"upstream/blender/source/blender"/cpp,cneedle))
        details.append(dict(id=id,finding=flag,explanation=summary,evidence=evidence,compared_cases=successful[id]))
    rows=[]
    for id in ids:
        routed,native,status=described[id]
        verification=("DIFFERENTIAL_FAILURE" if failed[id] else "DIFFERENTIAL_SUBSET_VERIFIED" if successful[id] else
                      "NOT_PROBED" if preliminary else "REFUSED" if status=="UNSUPPORTED" else "NOT_ROUTED" if not routed else "NOT_INDEPENDENTLY_VERIFIED")
        if id=="brush.asset_revert" and not preliminary:
            control=actual["fresh_engine_brush_revert"]
            result=control["rpc"]["result"]
            if (live["factory_brush_revert_poll"] is not False or not control["brush_state_unchanged"]
                or result.get("isError") is not True or "structuredContent" in result
                or "No headless implementation: brush.asset_revert" not in result["content"][0]["text"]
                or status!="UNSUPPORTED" or native is not False or routed is not True):
                raise AssertionError(("brush.asset_revert refusal gate", status, native, control))
            # A refusal is verified, not active asset restore parity.
            verification="REFUSAL_NEGATIVE_VERIFIED"
        if id=="text.to_3d_object" and not preliminary and native:verification="MANUAL_APPROXIMATION_NOT_DIFFERENTIAL"
        rows.append(dict(id=id,in_blender_runtime=id in live["ids"],in_local_registry=id in inventory,described_status=status,routed=routed,
                         described_native=native,previous_matrix_claim=recorded.get(id),
                         backend_evidence=("MCP_MUTATION_TESTED_ON_LISTED_FIXTURES" if successful[id] else
                          "HISTORICAL_SANDBOX_CLASSIFICATION" if recorded.get(id)=="IMPLEMENTED_SANDBOXED_BPY" else
                          "RUNTIME_DESCRIPTION_ONLY" if native else "NO_NATIVE_PROOF"),
                         verification=verification,source_literals=refs[id],
                         test_source_mentions=tests[id],historical_report_mentions=historical_reports[id],independent_pass_cases=successful[id],
                         independent_fail_cases=failed[id]))
    result=dict(runtime_describe_probed=not preliminary,blender=live["version"],hash=live["hash"],runtime=len(live["ids"]),inventory=len(inventory),union=len(ids),runtime_only=sorted(set(live["ids"])-inventory),
        inventory_only=sorted(inventory-set(live["ids"])),description_counts=dict(Counter(r["described_status"] for r in rows)),
        verification_counts=dict(Counter(r["verification"] for r in rows)),source_evidence_methods=[
            "Factory-startup bpy.ops enumeration and RNA lookup vs actual AetherEngine operator.describe for every union ID; no arbitrary invocation of discovered IDs.",
            "Source, tests and historical report mentions are literal/lexical indexes, not a call graph, coverage or proof. Generated/suffix dispatch and indirect tests can lack mentions.",
            "Explicit independent comparisons use actual operator.execute on the cases listed. Missing direct evidence is not a failure or proof of a stub.",
            "Cannot prove absence of all constant/no-op/fallback handlers statically; uninspected methods remain NOT_INDEPENDENTLY_VERIFIED. No feature-wide parity inferred."],
        sha256={short(p):digest(p) for p in [SRC/"lib.rs",SRC/"route_index.rs",ROOT/ADV,ROOT/"mapping/operators.json",ROOT/"mapping/operator_behavior_matrix.json",ROOT/"mapping/codex_operators_parity_report.json"] if p.is_file()},
        reviewed_prior_evidence=[
            dict(id="object.vertex_group_levels",report="mapping/wave142_parity_report.json",case="object_vertex_group_levels",
                 harness="tests/differential/verify_wave142.py",scope="All groups, offset=0.1 and gain=1.2. Rust historical example called wave142::execute directly. It does not cover RNA default ACTIVE or edit vertex masks."),
            dict(id="object.quadriflow_remesh",report="mapping/codex_quad_remesh_parity_report.json",
                 scope="Legacy projected-quad quality comparison is not exact topology equality against QuadriFlow. See dedicated remeshing lane for current proof.")],
        brush_revert_comparison={"factory_blender_poll":live["factory_brush_revert_poll"],"empty_aether":actual["fresh_engine_brush_revert"],
            "historical_r1_audit":"mapping/codex_operator_r1_evidence/codex_operator_audit.json",
            "historical_r1_audit_sha256":"5e7e44e6741d7fbc76b08f5d709dc1192eeb366ec82af76ff4157079df43dc7b",
            "comparison_kind":"negative context and unchanged in-memory brush state only; excluded from differential counts"},
        focused_findings=details,operators=rows)
    OUT.write_text(json.dumps(result,ensure_ascii=False,separators=(",",":"))+"\n",encoding="utf8")
    print("Live",result["runtime"],"inventory",len(inventory),"runtime_described",0 if preliminary else len(rows),";",result["verification_counts"])
if __name__=="__main__":
    if "--" in sys.argv and sys.argv[sys.argv.index("--")+1:][:1]==["probe"]:probe(sys.argv[-1])
    else:main()

