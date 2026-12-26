"""Compound read-only mesh quality evidence, not an artistic pass/fail.
Only selected checks run; unknown/unavailable/budget-limited checks stay explicit.
"""
from .topology_report import topology_report
from .material_audit import material_audit
from .self_intersection import self_intersections
from .uv_overlap import uv_overlaps

def mesh_qa(obj,stage,snapshot_id,profile="generic",checks=None,limit=32,edge_epsilon=1e-8,area_epsilon=1e-12,uv_area_epsilon=1e-10):
    if profile not in ("generic","closed_surface","open_surface","hair_card"):
        raise ValueError("invalid quality profile")
    if checks is None:checks=["topology","materials","self_intersections","uv_overlap"]
    if not isinstance(checks,list) or not checks or len(checks)>4 or any(c not in ("topology","materials","self_intersections","uv_overlap") for c in checks) or len(set(checks))!=len(checks):
        raise ValueError("select distinct supported checks")
    if type(limit) is not int or not 1<=limit<=64:raise ValueError("invalid report limit")
    reports={}
    for c in checks:
        try:
            if c=="topology":
                d=topology_report(obj,stage,snapshot_id,profile=="closed_surface",edge_epsilon,area_epsilon,0,limit)
                count=d["issue_count"];complete=True
            elif c=="materials":
                d=material_audit(obj,stage,snapshot_id,limit)
                count=d["faces_without_material_count"]+d["invalid_material_index_count"]+d["faces_in_slots_with_findings"]
                complete=d["graph_slots_skipped_budget"]==0
            elif c=="self_intersections":
                d=self_intersections(obj,stage,snapshot_id,limit)
                count=d["nonadjacent_intersection_triangle_pairs"];complete=d["complete_scan"]
            else:
                d=uv_overlaps(obj,stage,None,snapshot_id,limit,uv_area_epsilon)
                if not d.get("available",False):
                    reports[c]={"status":"unavailable","evidence":d};continue
                count=d["positive_triangle_overlap_pairs"]+d["degenerate_uv_triangles"]+d["nonfinite_uv_triangles"]
                complete=d["complete_scan"]
            reports[c]={"status":"findings" if count else ("no_findings_in_scope" if complete else "incomplete_scan"),"count_indicators":count,
                        "scan_complete":bool(complete),"evidence":d}
        except (ValueError,TypeError,AttributeError,RuntimeError,IndexError) as exc:
            reports[c]={"status":"unavailable","error":str(exc)}
    return {"snapshot_id":snapshot_id,"object_uid":obj.session_uid,"stage":stage,"profile":profile,
            "checks":reports,"checks_not_requested":[v for v in ("topology","materials","self_intersections","uv_overlap") if v not in checks],
            "scope":"Counts are check-specific and can overlap; intentionally open or stacked UVs are not necessarily defects. No overall pass or universal aesthetic assessment."}
