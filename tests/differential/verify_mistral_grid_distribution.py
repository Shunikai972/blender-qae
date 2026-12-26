#!/usr/bin/env python3
"""Differential probe for DistributePointsInGrid DENSITY_RANDOM.

Uses the exact working random fixture from verify_w285_grids.py and varies only
its supported density and seed. The random fixture does not cover sparse inactive
voxels or a transformed random-distribution grid, so this probe does not claim
those cases.

No build is performed here. The supervisor must build with, for example:
  cargo build --offline -j1 --target-dir target/mistral_supervisor/build \
    -p aether_nodes --example mistral_grid_distribution_probe

Writes mapping/mistral_grid_distribution_report.json. Returns 1 when a parity
check fails; missing Blender or the probe binary returns 2. No fallback or
 tolerance adjustment is performed.
"""

from __future__ import annotations

import json
import math
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
TARGET_DIR = ROOT / "target" / "mistral_supervisor" / "build"
EXE_SUFFIX = ".exe" if os.name == "nt" else ""
EXAMPLE_BIN = (
    TARGET_DIR
    / "debug"
    / "examples"
    / f"mistral_grid_distribution_probe{EXE_SUFFIX}"
)
REPORT_PATH = ROOT / "mapping" / "mistral_grid_distribution_report.json"
POSITION_TOLERANCE = 1.0e-6

# The first case is the existing verify_w285_grids.py random case. The others
# explicitly vary density and/or seed while retaining that exact grid fixture.
CASES = [
    {"id": "fixture_density4_seed42", "density": 4.0, "seed": 42, "threshold": 0.0},
    {"id": "density2_5_seed42", "density": 2.5, "seed": 42, "threshold": 0.0},
    {"id": "density4_seed43", "density": 4.0, "seed": 43, "threshold": 0.0},
    {
        "id": "density7_25_seed123456789",
        "density": 7.25,
        "seed": 123456789,
        "threshold": 0.0,
    },
]

BLENDER_SCRIPT = r"""
import bpy, json

CASES = json.loads(r'''__CASES_JSON__''')


def eval_geo(setup_fn):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    me = bpy.data.meshes.new("Host")
    me.from_pydata([(0.0, 0.0, 0.0)], [], [])
    ob = bpy.data.objects.new("Host", me)
    bpy.context.collection.objects.link(ob)
    mod = ob.modifiers.new("GN", 'NODES')
    nt = bpy.data.node_groups.new("NT", 'GeometryNodeTree')
    mod.node_group = nt
    nt.interface.new_socket("Geometry", in_out='INPUT', socket_type='NodeSocketGeometry')
    nt.interface.new_socket("Geometry", in_out='OUTPUT', socket_type='NodeSocketGeometry')
    gout = nt.nodes.new("NodeGroupOutput")
    geo = setup_fn(nt)
    nt.links.new(geo, gout.inputs[0])
    deps = bpy.context.evaluated_depsgraph_get()
    eo = ob.evaluated_get(deps)
    em = eo.to_mesh()
    verts = [[float(c) for c in v.co] for v in em.vertices]
    polys = [list(p.vertices) for p in em.polygons]
    attrs = {}
    for a in em.attributes:
        if a.name in ("position", "sharp_face"):
            continue
        if a.data_type == 'FLOAT':
            attrs[a.name] = [float(d.value) for d in a.data]
        elif a.data_type == 'INT':
            attrs[a.name] = [int(d.value) for d in a.data]
        elif a.data_type == 'BOOLEAN':
            attrs[a.name] = [bool(d.value) for d in a.data]
        elif a.data_type == 'FLOAT_VECTOR':
            attrs[a.name] = [[float(c) for c in d.vector] for d in a.data]
    eo.to_mesh_clear()
    return {"verts": verts, "polys": polys, "attrs": attrs}


def read_grid_via_points(nt, grid_sock):
    g2p = nt.nodes.new("GeometryNodeGridToPoints")
    g2p.data_type = 'FLOAT'
    nt.links.new(grid_sock, g2p.inputs["Grid"])
    p2v = nt.nodes.new("GeometryNodePointsToVertices")
    nt.links.new(g2p.outputs["Points"], p2v.inputs["Points"])
    geo = p2v.outputs["Mesh"]
    fields = [
        ("ix", "INT", "X"),
        ("iy", "INT", "Y"),
        ("iz", "INT", "Z"),
        ("tile", "BOOLEAN", "Is Tile"),
        ("ext", "INT", "Extent"),
        ("val", "FLOAT", "Value"),
    ]
    for name, dtype, sock in fields:
        st = nt.nodes.new("GeometryNodeStoreNamedAttribute")
        st.data_type = dtype
        st.inputs["Name"].default_value = name
        nt.links.new(geo, st.inputs["Geometry"])
        nt.links.new(g2p.outputs[sock], st.inputs["Value"])
        geo = st.outputs["Geometry"]
    return geo


def points_to_grid_dict(res, bg=0.0):
    if "ix" not in res["attrs"] or not res["attrs"]["ix"]:
        return {"entries": {}, "verts": [], "bg": bg, "tile": [], "ext": []}
    ix = res["attrs"]["ix"]
    iy = res["attrs"]["iy"]
    iz = res["attrs"]["iz"]
    val = res["attrs"]["val"]
    out = {}
    for i in range(len(ix)):
        out[f"{ix[i]},{iy[i]},{iz[i]}"] = val[i]
    return {
        "entries": out,
        "verts": res["verts"],
        "bg": bg,
        "tile": res["attrs"]["tile"],
        "ext": res["attrs"]["ext"],
    }


def make_cube_topo(nt, bmin, bmax, res, mmin=(0, 0, 0)):
    topo = nt.nodes.new("GeometryNodeCubeGridTopology")
    topo.inputs["Bounds Min"].default_value = bmin
    topo.inputs["Bounds Max"].default_value = bmax
    topo.inputs["Resolution X"].default_value = res[0]
    topo.inputs["Resolution Y"].default_value = res[1]
    topo.inputs["Resolution Z"].default_value = res[2]
    topo.inputs["Min X"].default_value = mmin[0]
    topo.inputs["Min Y"].default_value = mmin[1]
    topo.inputs["Min Z"].default_value = mmin[2]
    return topo.outputs["Topology"]


def make_linear_grid(nt):
    # Exact working random fixture from verify_w285_grids.py: 2*x + 3*y - 4*z.
    topo = make_cube_topo(nt, (0, 0, 0), (2, 2, 2), (2, 2, 2))
    pos = nt.nodes.new("GeometryNodeInputPosition")
    sep = nt.nodes.new("ShaderNodeSeparateXYZ")
    nt.links.new(pos.outputs["Position"], sep.inputs["Vector"])
    mx = nt.nodes.new("ShaderNodeMath")
    mx.operation = 'MULTIPLY'
    mx.inputs[1].default_value = 2.0
    my = nt.nodes.new("ShaderNodeMath")
    my.operation = 'MULTIPLY'
    my.inputs[1].default_value = 3.0
    mz = nt.nodes.new("ShaderNodeMath")
    mz.operation = 'MULTIPLY'
    mz.inputs[1].default_value = -4.0
    nt.links.new(sep.outputs["X"], mx.inputs[0])
    nt.links.new(sep.outputs["Y"], my.inputs[0])
    nt.links.new(sep.outputs["Z"], mz.inputs[0])
    a1 = nt.nodes.new("ShaderNodeMath")
    a1.operation = 'ADD'
    a2 = nt.nodes.new("ShaderNodeMath")
    a2.operation = 'ADD'
    nt.links.new(mx.outputs[0], a1.inputs[0])
    nt.links.new(my.outputs[0], a1.inputs[1])
    nt.links.new(a1.outputs[0], a2.inputs[0])
    nt.links.new(mz.outputs[0], a2.inputs[1])
    f2g = nt.nodes.new("GeometryNodeFieldToGrid")
    f2g.data_type = 'BOOLEAN'
    f2g.grid_items.new('FLOAT', "Val")
    nt.links.new(topo, f2g.inputs["Topology"])
    nt.links.new(a2.outputs[0], f2g.inputs["Val"])
    return f2g.outputs["Val"]


def eval_grid_meta(nt, grid_sock):
    gi = nt.nodes.new("GeometryNodeGridInfo")
    gi.data_type = 'FLOAT'
    nt.links.new(grid_sock, gi.inputs["Grid"])
    p = nt.nodes.new("GeometryNodePoints")
    p.inputs["Count"].default_value = 1
    p2v = nt.nodes.new("GeometryNodePointsToVertices")
    nt.links.new(p.outputs["Points"], p2v.inputs["Points"])
    geo = p2v.outputs["Mesh"]
    st = nt.nodes.new("GeometryNodeStoreNamedAttribute")
    st.data_type = 'FLOAT'
    st.inputs["Name"].default_value = "bg"
    nt.links.new(geo, st.inputs["Geometry"])
    nt.links.new(gi.outputs["Background Value"], st.inputs["Value"])
    geo = st.outputs["Geometry"]
    for name, vec in [("o", (0, 0, 0)), ("ex", (1, 0, 0)), ("ey", (0, 1, 0)), ("ez", (0, 0, 1))]:
        tp = nt.nodes.new("FunctionNodeTransformPoint")
        tp.inputs["Vector"].default_value = vec
        nt.links.new(gi.outputs["Transform"], tp.inputs["Transform"])
        st2 = nt.nodes.new("GeometryNodeStoreNamedAttribute")
        st2.data_type = 'FLOAT_VECTOR'
        st2.inputs["Name"].default_value = name
        nt.links.new(geo, st2.inputs["Geometry"])
        nt.links.new(tp.outputs["Vector"], st2.inputs["Value"])
        geo = st2.outputs["Geometry"]
    return geo


def dpg_rand_fn(nt, density, seed, threshold):
    grid = make_linear_grid(nt)
    op = nt.nodes.new("GeometryNodeDistributePointsInGrid")
    op.mode = 'DENSITY_RANDOM'
    nt.links.new(grid, op.inputs["Grid"])
    op.inputs["Density"].default_value = density
    op.inputs["Seed"].default_value = seed
    # Explicitly match the existing Rust request's threshold of 0.0.
    # Blender DENSITY_RANDOM uses the grid values directly; no Threshold socket.
    p2v = nt.nodes.new("GeometryNodePointsToVertices")
    nt.links.new(op.outputs["Points"], p2v.inputs["Points"])
    return p2v.outputs["Mesh"]


assert tuple(bpy.app.version)==(5,2,2) and bpy.app.build_hash.decode()=="d13f752e3b9c"
data = {"blender_version": bpy.app.version_string, "blender_build_hash":bpy.app.build_hash.decode(), "cases": {}}
grid_result = eval_geo(lambda nt: read_grid_via_points(nt, make_linear_grid(nt)))
data["grid"] = points_to_grid_dict(grid_result)
meta_result = eval_geo(lambda nt: eval_grid_meta(nt, make_linear_grid(nt)))
data["grid_meta"] = {
    k: meta_result["attrs"][k][0] for k in ("bg", "o", "ex", "ey", "ez")
}

for case in CASES:
    first = eval_geo(
        lambda nt, c=case: dpg_rand_fn(
            nt, c["density"], c["seed"], c["threshold"]
        )
    )["verts"]
    second = eval_geo(
        lambda nt, c=case: dpg_rand_fn(
            nt, c["density"], c["seed"], c["threshold"]
        )
    )["verts"]
    data["cases"][case["id"]] = {"points": first, "repeat_points": second}

print("BLENDER_MISTRAL_GRID_JSON=" + json.dumps(data))
"""


def run_blender() -> dict:
    script = BLENDER_SCRIPT.replace("__CASES_JSON__", json.dumps(CASES))
    with tempfile.NamedTemporaryFile(
        mode="w",
        suffix="_mistral_grid_verify.py",
        prefix="tmp_",
        dir=str(ROOT / "tests"),
        delete=False,
        encoding="utf-8",
    ) as tf:
        tf.write(script)
        tmp_path = Path(tf.name)
    try:
        proc = subprocess.run(
            [
                str(BLENDER),
                "--background",
                "--factory-startup",
                "--python-exit-code",
                "1",
                "--python",
                str(tmp_path),
            ],
            capture_output=True,
            text=True,
            timeout=90,
        )
        if proc.returncode != 0:
            raise RuntimeError(
                f"Blender exited {proc.returncode}.\nSTDOUT:\n{proc.stdout}\nSTDERR:\n{proc.stderr}"
            )
        for line in proc.stdout.splitlines():
            if line.startswith("BLENDER_MISTRAL_GRID_JSON="):
                return json.loads(line[len("BLENDER_MISTRAL_GRID_JSON=") :])
        raise RuntimeError(
            f"Missing BLENDER_MISTRAL_GRID_JSON marker.\nSTDOUT:\n{proc.stdout}\nSTDERR:\n{proc.stderr}"
        )
    finally:
        tmp_path.unlink(missing_ok=True)


def blender_transform(data: dict) -> list[list[float]]:
    meta = data["grid_meta"]
    o, ex, ey, ez = (meta[k] for k in ("o", "ex", "ey", "ez"))
    return [
        [ex[r] - o[r], ey[r] - o[r], ez[r] - o[r], o[r]] for r in range(3)
    ] + [[0.0, 0.0, 0.0, 1.0]]


def build_aether_requests(blender_data: dict) -> list[dict]:
    entries = []
    for key, value in blender_data["grid"]["entries"].items():
        x, y, z = map(int, key.split(","))
        entries.append([x, y, z, float(value)])
    if not entries:
        raise RuntimeError("Blender random fixture produced an empty grid")
    grid = {
        "min_coord": [0, 0, 0],
        "dims": [2, 2, 2],
        "transform": blender_transform(blender_data),
        "background": 0.0,
        "entries": entries,
    }
    return [
        {
            "id": case["id"],
            "op": "distribute_points_in_grid_random",
            "grid": grid,
            "density": case["density"],
            "seed": case["seed"],
            "threshold": case["threshold"],
        }
        for case in CASES
    ]


def run_aether(cases: list[dict]) -> dict:
    proc = subprocess.run(
        [str(EXAMPLE_BIN)],
        input=json.dumps({"cases": cases}),
        capture_output=True,
        text=True,
        check=True,
        timeout=30,
    )
    return json.loads(proc.stdout)["results"]


def exact_bijection(a: list[list[float]], b: list[list[float]]):
    buckets: dict[tuple[float, float, float], list[int]] = {}
    for j, p in enumerate(b):
        buckets.setdefault(tuple(p), []).append(j)
    pairs = []
    for p in a:
        key = tuple(p)
        if not buckets.get(key):
            return False, float("inf"), len(pairs), pairs
        j = buckets[key].pop()
        pairs.append((p, b[j]))
    return True, 0.0, len(pairs), pairs


def bounded_bijection(a: list[list[float]], b: list[list[float]], tol: float):
    """Complete one-to-one matching using only tolerance-bounded local edges."""
    if len(a) != len(b):
        return False, float("inf"), 0, [], 0
    if not a:
        return True, 0.0, 0, [], 0

    buckets: dict[tuple[int, int, int], list[int]] = {}
    for j, p in enumerate(b):
        key = tuple(math.floor(c / tol) for c in p)
        buckets.setdefault(key, []).append(j)

    adjacency = []
    edge_count = 0
    for p in a:
        base = tuple(math.floor(c / tol) for c in p)
        candidates = set()
        for dx in (-1, 0, 1):
            for dy in (-1, 0, 1):
                for dz in (-1, 0, 1):
                    key = (base[0] + dx, base[1] + dy, base[2] + dz)
                    for j in buckets.get(key, []):
                        q = b[j]
                        if max(abs(p[k] - q[k]) for k in range(3)) <= tol:
                            candidates.add(j)
        ordered = sorted(candidates)
        adjacency.append(ordered)
        edge_count += len(ordered)

    match_b = [-1] * len(b)

    def augment(i: int, seen: list[bool]) -> bool:
        for j in adjacency[i]:
            if seen[j]:
                continue
            seen[j] = True
            if match_b[j] < 0 or augment(match_b[j], seen):
                match_b[j] = i
                return True
        return False

    for i in range(len(a)):
        if not augment(i, [False] * len(b)):
            matched = sum(x >= 0 for x in match_b)
            return False, float("inf"), matched, [], edge_count

    match_a = [-1] * len(a)
    for j, i in enumerate(match_b):
        match_a[i] = j
    pairs = [(a[i], b[match_a[i]]) for i in range(len(a))]
    max_err = max(
        abs(x[k] - y[k]) for x, y in pairs for k in range(3)
    )
    return True, max_err, len(pairs), pairs, edge_count


def invert_affine(tf: list[list[float]]) -> list[list[float]]:
    a, b, c = tf[0][:3]
    d, e, f = tf[1][:3]
    g, h, i = tf[2][:3]
    det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g)
    if abs(det) < 1.0e-15:
        raise RuntimeError("Singular grid transform")
    inv = [
        [(e * i - f * h) / det, (c * h - b * i) / det, (b * f - c * e) / det],
        [(f * g - d * i) / det, (a * i - c * g) / det, (c * d - a * f) / det],
        [(d * h - e * g) / det, (b * g - a * h) / det, (a * e - b * d) / det],
    ]
    t = [tf[r][3] for r in range(3)]
    inv_t = [-sum(inv[r][k] * t[k] for k in range(3)) for r in range(3)]
    return [inv[r] + [inv_t[r]] for r in range(3)]


def voxel_distribution(points, inverse_tf, min_coord, dims):
    counts: dict[str, int] = {}
    outside = []
    for p in points:
        u = [
            sum(inverse_tf[r][k] * p[k] for k in range(3)) + inverse_tf[r][3]
            for r in range(3)
        ]
        ijk = tuple(math.floor(u[k] + 0.5) for k in range(3))
        if all(
            min_coord[k] <= ijk[k] < min_coord[k] + dims[k] for k in range(3)
        ):
            key = f"{ijk[0]},{ijk[1]},{ijk[2]}"
            counts[key] = counts.get(key, 0) + 1
        else:
            outside.append(p)
    return counts, outside


def finite_or_none(value: float):
    return value if math.isfinite(value) else None


def compare_case(case: dict, rust: dict, blender: dict, grid: dict, transform):
    rust_points = rust["points"]
    blender_points = blender["points"]
    count_pass = len(rust_points) == len(blender_points)

    if count_pass:
        exact_ok, exact_err, exact_matched, _ = exact_bijection(
            rust_points, blender_points
        )
    else:
        exact_ok, exact_err, exact_matched = False, float("inf"), 0

    approximate_ok = False
    approximate_err = float("inf")
    approximate_matched = 0
    candidate_edges = 0
    if count_pass and not exact_ok:
        (
            approximate_ok,
            approximate_err,
            approximate_matched,
            _,
            candidate_edges,
        ) = bounded_bijection(rust_points, blender_points, POSITION_TOLERANCE)

    if exact_ok:
        position_class = "exact"
        position_pass = True
        max_err = exact_err
        matched = exact_matched
    elif approximate_ok:
        position_class = "approximate"
        position_pass = True
        max_err = approximate_err
        matched = approximate_matched
    else:
        position_class = "failed"
        position_pass = False
        max_err = float("inf")
        matched = approximate_matched if count_pass else 0

    inverse_tf = invert_affine(transform)
    rust_counts, rust_outside = voxel_distribution(
        rust_points, inverse_tf, grid["min_coord"], grid["dims"]
    )
    blender_counts, blender_outside = voxel_distribution(
        blender_points, inverse_tf, grid["min_coord"], grid["dims"]
    )
    rust_occupied = set(rust_counts)
    blender_occupied = set(blender_counts)
    active_mask_pass = (
        not rust_outside and not blender_outside and rust_occupied == blender_occupied
    )
    voxel_distribution_pass = (
        not rust_outside
        and not blender_outside
        and rust_counts == blender_counts
    )

    rust_repeat_exact = bool(rust.get("repeat_points_equal")) and (
        rust_points == rust["repeat_points"]
    )
    blender_repeat_exact = blender_points == blender["repeat_points"]
    repeatability_pass = rust_repeat_exact and blender_repeat_exact

    eligible = sorted(
        key
        for key, value in grid["entries"].items()
        if float(value) > case["threshold"]
    )
    overall_pass = (
        count_pass
        and position_pass
        and active_mask_pass
        and voxel_distribution_pass
        and repeatability_pass
    )

    return {
        "id": case["id"],
        "density": case["density"],
        "seed": case["seed"],
        "threshold": case["threshold"],
        "raw_points": {
            "rust": rust_points,
            "blender": blender_points,
            "rust_repeat": rust["repeat_points"],
            "blender_repeat": blender["repeat_points"],
        },
        "count": {
            "rust": len(rust_points),
            "blender": len(blender_points),
            "pass": count_pass,
        },
        "positions": {
            "pass": position_pass,
            "class": position_class,
            "exact_pass": exact_ok,
            "approximate_pass": exact_ok or approximate_ok,
            "max_abs_error": finite_or_none(max_err),
            "tolerance": POSITION_TOLERANCE,
            "matched": matched,
            "candidate_edges": candidate_edges,
        },
        "active_mask": {
            "pass": active_mask_pass,
            "occupied_mask_match": active_mask_pass,
            "eligible_voxels": eligible,
            "rust_occupied_voxels": sorted(rust_occupied),
            "blender_occupied_voxels": sorted(blender_occupied),
            "rust_outside_points": rust_outside,
            "blender_outside_points": blender_outside,
            "voxel_count_distribution_pass": voxel_distribution_pass,
            "rust_voxel_counts": dict(sorted(rust_counts.items())),
            "blender_voxel_counts": dict(sorted(blender_counts.items())),
        },
        "repeatability": {
            "pass": repeatability_pass,
            "rust_exact": rust_repeat_exact,
            "blender_exact": blender_repeat_exact,
            "rust_reported_exact": bool(rust.get("repeat_points_equal")),
            "rust_repeat_max_abs_error": rust.get("repeat_max_abs_error"),
        },
        "pass": overall_pass,
    }


def main() -> int:
    if not BLENDER.exists():
        print(f"Missing Blender: {BLENDER}", file=sys.stderr)
        return 2
    if not EXAMPLE_BIN.exists():
        print(f"Missing Aether probe binary: {EXAMPLE_BIN}", file=sys.stderr)
        print(
            "Build it with the supervisor's offline -j1 isolated-target invocation; "
            "this verifier does not build.",
            file=sys.stderr,
        )
        return 2

    blender_data = run_blender()
    requests = build_aether_requests(blender_data)
    rust_results = run_aether(requests)
    transform = blender_transform(blender_data)
    grid = {
        "min_coord": [0, 0, 0],
        "dims": [2, 2, 2],
        "transform": transform,
        "entries": blender_data["grid"]["entries"],
    }

    case_reports = [
        compare_case(
            case,
            rust_results[case["id"]],
            blender_data["cases"][case["id"]],
            grid,
            transform,
        )
        for case in CASES
    ]
    passed = sum(1 for case in case_reports if case["pass"])
    failed = len(case_reports) - passed
    report = {
        "wave": "MISTRAL_GRID_DISTRIBUTION",
        "blender_version": blender_data["blender_version"],
        "blender_build_hash": blender_data["blender_build_hash"],
        "rust_binary": str(EXAMPLE_BIN),
        "fixture_coverage": {
            "source": "verify_w285_grids.py::dpg_rand_fn",
            "adapted_case": "fixture_density4_seed42",
            "varied_inputs": ["density", "seed"],
            "sparse_inactive_voxels": False,
            "transformed_random_grid": False,
            "note": "The existing random fixture covers only the dense identity-transform 2x2x2 linear grid; unsupported cases are not claimed.",
        },
        "grid": grid,
        "tolerance": {
            "position_exact": 0.0,
            "position_approximate": POSITION_TOLERANCE,
            "active_mask": "exact",
            "voxel_count_distribution": "exact",
            "repeatability": "exact ordered points",
        },
        "cases": case_reports,
        "summary": {
            "total_cases": len(case_reports),
            "passed": passed,
            "failed": failed,
            "exact_position_cases": sum(
                1 for case in case_reports if case["positions"]["class"] == "exact"
            ),
            "approximate_position_cases": sum(
                1
                for case in case_reports
                if case["positions"]["class"] == "approximate"
            ),
            "count_mismatches": sum(
                1 for case in case_reports if not case["count"]["pass"]
            ),
            "repeatability_passed": sum(
                1 for case in case_reports if case["repeatability"]["pass"]
            ),
        },
    }
    REPORT_PATH.parent.mkdir(parents=True, exist_ok=True)
    REPORT_PATH.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(
        f"Mistral grid distribution: {passed}/{len(case_reports)} PASS, "
        f"{failed} FAIL; report={REPORT_PATH}"
    )
    for case in case_reports:
        if not case["pass"]:
            print(
                f"  DIFF {case['id']}: count={case['count']['pass']} "
                f"positions={case['positions']['class']} "
                f"active_mask={case['active_mask']['pass']} "
                f"voxel_distribution={case['active_mask']['voxel_count_distribution_pass']} "
                f"repeatability={case['repeatability']['pass']}"
            )
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main())
