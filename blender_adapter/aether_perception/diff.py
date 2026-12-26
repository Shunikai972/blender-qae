import math
LABEL = "same session and ordered topology signature; index correspondence, not persistent identity"
def _vector(value):
    if not isinstance(value, (list, tuple)) or len(value) != 3:
        raise ValueError("invalid vector")
    if any(type(x) not in (int, float) or not math.isfinite(x) for x in value):
        raise ValueError("nonfinite vector")
    return [float(x) for x in value]
def _page(page):
    keys = ("snapshot_id", "session_id", "object_session_uid", "stage", "domain", "topology_signature", "metadata", "items")
    if not isinstance(page, dict) or not all(k in page for k in keys) or any(not isinstance(page[k], str) for k in ("snapshot_id", "session_id", "stage", "domain", "topology_signature")) or type(page["object_session_uid"]) is not int or page["domain"]!="vertex":
        raise ValueError("invalid page")
    m = page["metadata"]
    if not isinstance(m, dict) or any(k not in m for k in ("offset", "total", "next_offset")):
        raise ValueError("invalid metadata")
    if any(type(m[k]) is not int or m[k] < 0 for k in ("offset", "total")) or (m["next_offset"] is not None and (type(m["next_offset"]) is not int or m["next_offset"]<0)):
        raise ValueError("invalid metadata count")
    if not isinstance(page["items"], list) or len(page["items"])>256:
        raise ValueError("invalid items")
    items = {}
    for item in page["items"]:
        if not isinstance(item, dict) or not all(k in item for k in ("index", "position_local", "position_world", "normal_local")):
            raise ValueError("invalid item")
        i = item["index"]
        if type(i) is not int or i in items or not m["offset"]<=i<m["total"]:
            raise ValueError("invalid index")
        items[i] = {k: _vector(item[k]) for k in ("position_local", "position_world", "normal_local")}
    return m, items
def compare_mesh_pages(before, after, epsilon=1e-6):
    """Compare only same-session vertex pages with equal ordered topology signature."""
    bm, bi = _page(before)
    am, ai = _page(after)
    if isinstance(epsilon, bool) or type(epsilon) not in (int, float) or not math.isfinite(epsilon) or epsilon < 0:
        raise ValueError("invalid epsilon")
    if before["object_session_uid"] != after["object_session_uid"] or before["session_id"] != after["session_id"]:
        raise ValueError("object session mismatch")
    if any(before[k] != after[k] for k in ("stage", "domain")):
        raise ValueError("stage/domain mismatch")
    if before["topology_signature"] != after["topology_signature"] or before["snapshot_id"]==after["snapshot_id"]:
        raise ValueError("distinct snapshots with matching ordered topology signatures required")
    if len(bi) != len(ai) or set(bi) != set(ai) or any(bm[k] != am[k] for k in ("offset", "total")):
        raise ValueError("page mismatch")
    def compare(key):
        changes, maximum, count = [], 0.0, 0
        for index in sorted(bi):
            b, a = bi[index][key], ai[index][key]
            delta = [a[j] - b[j] for j in range(3)]
            distance = math.sqrt(sum(x * x for x in delta))
            if not math.isfinite(distance):
                raise ValueError("nonfinite delta")
            maximum = max(maximum, distance)
            if distance > epsilon:
                count += 1
                if len(changes) < 256:
                    changes.append({"index": index, "before": b, "after": a, "delta": delta, "distance": distance})
        return {"changed_count": count, "max_delta": maximum, "changed_indices": [c["index"] for c in changes], "changes": changes}
    return {"index_correspondence": LABEL, "local": compare("position_local"), "world": compare("position_world")}
