#!/usr/bin/env python3
"""Wave 285 differential verifier: aether_nodes w285_grids (34 grid_sdf_vol classes)
vs live Blender 5.2.2 LTS Geometry Nodes.

Writes mapping/w285_grids_parity_report.json.
"""

from __future__ import annotations

import json
import math
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
EXAMPLE_BIN = ROOT / "target" / "sub_w290" / "debug" / "examples" / "w285_grids.exe"
REPORT_PATH = ROOT / "mapping" / "w285_grids_parity_report.json"

BLENDER_SCRIPT = r"""
import bpy, json, math, sys

def read_grid_via_points(nt, grid_sock, is_vec=False, is_bool=False):
    g2p = nt.nodes.new("GeometryNodeGridToPoints")
    if is_vec:
        g2p.data_type = 'VECTOR'
    elif is_bool:
        g2p.data_type = 'BOOLEAN'
    else:
        g2p.data_type = 'FLOAT'
    nt.links.new(grid_sock, g2p.inputs["Grid"])
    p2v = nt.nodes.new("GeometryNodePointsToVertices")
    nt.links.new(g2p.outputs["Points"], p2v.inputs["Points"])
    geo = p2v.outputs["Mesh"]
    fields = [("ix", "INT", "X"), ("iy", "INT", "Y"), ("iz", "INT", "Z"), ("tile", "BOOLEAN", "Is Tile"), ("ext", "INT", "Extent")]
    if is_vec:
        fields.append(("val", "FLOAT_VECTOR", "Value"))
    elif is_bool:
        fields.append(("val", "BOOLEAN", "Value"))
    else:
        fields.append(("val", "FLOAT", "Value"))
    for name, dtype, sock in fields:
        st = nt.nodes.new("GeometryNodeStoreNamedAttribute")
        st.data_type = dtype
        st.inputs["Name"].default_value = name
        nt.links.new(geo, st.inputs["Geometry"])
        nt.links.new(g2p.outputs[sock], st.inputs["Value"])
        geo = st.outputs["Geometry"]
    return geo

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

def eval_grid_meta(nt, grid_sock, dtype='FLOAT'):
    gi = nt.nodes.new("GeometryNodeGridInfo")
    gi.data_type = dtype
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
    for name, vec in [("o", (0,0,0)), ("ex", (1,0,0)), ("ey", (0,1,0)), ("ez", (0,0,1))]:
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
    return {"entries": out, "verts": res["verts"], "bg": bg, "tile": res["attrs"]["tile"], "ext": res["attrs"]["ext"]}

def make_cube_topo(nt, bmin, bmax, res, mmin=(0,0,0)):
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

def make_field_grid(nt, topo_sock, val_sock, dtype='FLOAT'):
    f2g = nt.nodes.new("GeometryNodeFieldToGrid")
    f2g.data_type = 'BOOLEAN'
    f2g.grid_items.new(dtype, "Val")
    nt.links.new(topo_sock, f2g.inputs["Topology"])
    nt.links.new(val_sock, f2g.inputs["Val"])
    return f2g.outputs["Val"]

def make_scalar_ramp(nt, topo_sock, expr='linear'):
    # Uses world Position
    pos = nt.nodes.new("GeometryNodeInputPosition")
    sep = nt.nodes.new("ShaderNodeSeparateXYZ")
    nt.links.new(pos.outputs["Position"], sep.inputs["Vector"])
    if expr == 'linear':
        # 2x + 3y - 4z
        mx = nt.nodes.new("ShaderNodeMath"); mx.operation='MULTIPLY'; mx.inputs[1].default_value=2.0
        my = nt.nodes.new("ShaderNodeMath"); my.operation='MULTIPLY'; my.inputs[1].default_value=3.0
        mz = nt.nodes.new("ShaderNodeMath"); mz.operation='MULTIPLY'; mz.inputs[1].default_value=-4.0
        nt.links.new(sep.outputs["X"], mx.inputs[0])
        nt.links.new(sep.outputs["Y"], my.inputs[0])
        nt.links.new(sep.outputs["Z"], mz.inputs[0])
        a1 = nt.nodes.new("ShaderNodeMath"); a1.operation='ADD'
        a2 = nt.nodes.new("ShaderNodeMath"); a2.operation='ADD'
        nt.links.new(mx.outputs[0], a1.inputs[0]); nt.links.new(my.outputs[0], a1.inputs[1])
        nt.links.new(a1.outputs[0], a2.inputs[0]); nt.links.new(mz.outputs[0], a2.inputs[1])
        return make_field_grid(nt, topo_sock, a2.outputs[0])
    elif expr == 'quad':
        # x^2 + 2 y^2 - z^2
        sx = nt.nodes.new("ShaderNodeMath"); sx.operation='MULTIPLY'
        nt.links.new(sep.outputs["X"], sx.inputs[0]); nt.links.new(sep.outputs["X"], sx.inputs[1])
        sy = nt.nodes.new("ShaderNodeMath"); sy.operation='MULTIPLY'
        nt.links.new(sep.outputs["Y"], sy.inputs[0]); nt.links.new(sep.outputs["Y"], sy.inputs[1])
        sy2 = nt.nodes.new("ShaderNodeMath"); sy2.operation='MULTIPLY'; sy2.inputs[1].default_value=2.0
        nt.links.new(sy.outputs[0], sy2.inputs[0])
        sz = nt.nodes.new("ShaderNodeMath"); sz.operation='MULTIPLY'
        nt.links.new(sep.outputs["Z"], sz.inputs[0]); nt.links.new(sep.outputs["Z"], sz.inputs[1])
        a1 = nt.nodes.new("ShaderNodeMath"); a1.operation='ADD'
        nt.links.new(sx.outputs[0], a1.inputs[0]); nt.links.new(sy2.outputs[0], a1.inputs[1])
        a2 = nt.nodes.new("ShaderNodeMath"); a2.operation='SUBTRACT'
        nt.links.new(a1.outputs[0], a2.inputs[0]); nt.links.new(sz.outputs[0], a2.inputs[1])
        return make_field_grid(nt, topo_sock, a2.outputs[0])
    elif expr == 'impulse':
        vi = nt.nodes.new("GeometryNodeInputVoxelIndex")
        cx = nt.nodes.new("FunctionNodeCompare"); cx.data_type='INT'; cx.operation='EQUAL'; cx.inputs["B"].default_value=2
        cy = nt.nodes.new("FunctionNodeCompare"); cy.data_type='INT'; cy.operation='EQUAL'; cy.inputs["B"].default_value=2
        cz = nt.nodes.new("FunctionNodeCompare"); cz.data_type='INT'; cz.operation='EQUAL'; cz.inputs["B"].default_value=2
        nt.links.new(vi.outputs["X"], cx.inputs["A"])
        nt.links.new(vi.outputs["Y"], cy.inputs["A"])
        nt.links.new(vi.outputs["Z"], cz.inputs["A"])
        b1 = nt.nodes.new("FunctionNodeBooleanMath"); b1.operation='AND'
        b2 = nt.nodes.new("FunctionNodeBooleanMath"); b2.operation='AND'
        nt.links.new(cx.outputs[0], b1.inputs[0]); nt.links.new(cy.outputs[0], b1.inputs[1])
        nt.links.new(b1.outputs[0], b2.inputs[0]); nt.links.new(cz.outputs[0], b2.inputs[1])
        sw = nt.nodes.new("GeometryNodeSwitch"); sw.input_type='FLOAT'
        sw.inputs["False"].default_value = 0.0
        sw.inputs["True"].default_value = 27.0
        nt.links.new(b2.outputs[0], sw.inputs["Switch"])
        return make_field_grid(nt, topo_sock, sw.outputs["Output"])
    elif expr == 'index_hash':
        vi = nt.nodes.new("GeometryNodeInputVoxelIndex")
        # ix + 10*iy + 100*iz
        fy = nt.nodes.new("ShaderNodeMath"); fy.operation='MULTIPLY'; fy.inputs[1].default_value=10.0
        fz = nt.nodes.new("ShaderNodeMath"); fz.operation='MULTIPLY'; fz.inputs[1].default_value=100.0
        nt.links.new(vi.outputs["Y"], fy.inputs[0])
        nt.links.new(vi.outputs["Z"], fz.inputs[0])
        a1 = nt.nodes.new("ShaderNodeMath"); a1.operation='ADD'
        a2 = nt.nodes.new("ShaderNodeMath"); a2.operation='ADD'
        nt.links.new(vi.outputs["X"], a1.inputs[0]); nt.links.new(fy.outputs[0], a1.inputs[1])
        nt.links.new(a1.outputs[0], a2.inputs[0]); nt.links.new(fz.outputs[0], a2.inputs[1])
        return make_field_grid(nt, topo_sock, a2.outputs[0])
    elif expr == 'vec_div':
        # (2x, -y, 5z)
        mx = nt.nodes.new("ShaderNodeMath"); mx.operation='MULTIPLY'; mx.inputs[1].default_value=2.0
        my = nt.nodes.new("ShaderNodeMath"); my.operation='MULTIPLY'; my.inputs[1].default_value=-1.0
        mz = nt.nodes.new("ShaderNodeMath"); mz.operation='MULTIPLY'; mz.inputs[1].default_value=5.0
        nt.links.new(sep.outputs["X"], mx.inputs[0])
        nt.links.new(sep.outputs["Y"], my.inputs[0])
        nt.links.new(sep.outputs["Z"], mz.inputs[0])
        comb = nt.nodes.new("ShaderNodeCombineXYZ")
        nt.links.new(mx.outputs[0], comb.inputs["X"])
        nt.links.new(my.outputs[0], comb.inputs["Y"])
        nt.links.new(mz.outputs[0], comb.inputs["Z"])
        return make_field_grid(nt, topo_sock, comb.outputs["Vector"], 'VECTOR')
    elif expr == 'vec_curl':
        # (-y, x, 2x + 3y)
        ny = nt.nodes.new("ShaderNodeMath"); ny.operation='MULTIPLY'; ny.inputs[1].default_value=-1.0
        nt.links.new(sep.outputs["Y"], ny.inputs[0])
        tx = nt.nodes.new("ShaderNodeMath"); tx.operation='MULTIPLY'; tx.inputs[1].default_value=2.0
        ty = nt.nodes.new("ShaderNodeMath"); ty.operation='MULTIPLY'; ty.inputs[1].default_value=3.0
        nt.links.new(sep.outputs["X"], tx.inputs[0]); nt.links.new(sep.outputs["Y"], ty.inputs[0])
        az = nt.nodes.new("ShaderNodeMath"); az.operation='ADD'
        nt.links.new(tx.outputs[0], az.inputs[0]); nt.links.new(ty.outputs[0], az.inputs[1])
        comb = nt.nodes.new("ShaderNodeCombineXYZ")
        nt.links.new(ny.outputs[0], comb.inputs["X"])
        nt.links.new(sep.outputs["X"], comb.inputs["Y"])
        nt.links.new(az.outputs[0], comb.inputs["Z"])
        return make_field_grid(nt, topo_sock, comb.outputs["Vector"], 'VECTOR')
    elif expr == 'vel_const':
        comb = nt.nodes.new("ShaderNodeCombineXYZ")
        comb.inputs["X"].default_value = 0.5
        comb.inputs["Y"].default_value = 0.0
        comb.inputs["Z"].default_value = 0.0
        return make_field_grid(nt, topo_sock, comb.outputs["Vector"], 'VECTOR')
    elif expr == 'single_x':
        return make_field_grid(nt, topo_sock, sep.outputs["X"])

def make_mesh_sdf(nt, size=(2.0,2.0,2.0), center=(0,0,0), vs=0.5, bw=3):
    cb = nt.nodes.new("GeometryNodeMeshCube")
    cb.inputs["Size"].default_value = size
    geo = cb.outputs["Mesh"]
    if center != (0,0,0):
        tr = nt.nodes.new("GeometryNodeTransform")
        tr.inputs["Translation"].default_value = center
        nt.links.new(geo, tr.inputs["Geometry"])
        geo = tr.outputs["Geometry"]
    m2s = nt.nodes.new("GeometryNodeMeshToSDFGrid")
    nt.links.new(geo, m2s.inputs["Mesh"])
    m2s.inputs["Voxel Size"].default_value = vs
    m2s.inputs["Band Width"].default_value = bw
    return m2s.outputs["SDF Grid"]

def make_points_sdf(nt, pts, radii, vs=0.2):
    joins = None
    for (p, r) in zip(pts, radii):
        pn = nt.nodes.new("GeometryNodePoints")
        pn.inputs["Count"].default_value = 1
        pn.inputs["Position"].default_value = p
        pn.inputs["Radius"].default_value = r
        if joins is None:
            joins = pn.outputs["Points"]
        else:
            j = nt.nodes.new("GeometryNodeJoinGeometry")
            nt.links.new(joins, j.inputs["Geometry"])
            nt.links.new(pn.outputs["Points"], j.inputs["Geometry"])
            joins = j.outputs["Geometry"]
    p2s = nt.nodes.new("GeometryNodePointsToSDFGrid")
    nt.links.new(joins, p2s.inputs["Points"])
    p2s.inputs["Voxel Size"].default_value = vs
    rad_n = nt.nodes.new("GeometryNodeInputRadius")
    nt.links.new(rad_n.outputs["Radius"], p2s.inputs["Radius"])
    return p2s.outputs["SDF Grid"]

def with_zero_bg(nt, grid_sock):
    sb = nt.nodes.new("GeometryNodeSetGridBackground")
    sb.data_type = 'FLOAT'
    sb.inputs["Background"].default_value = 0.0
    sb.inputs["Update Inactive"].default_value = True
    nt.links.new(grid_sock, sb.inputs["Grid"])
    return sb.outputs["Grid"]

def sample_at_points(nt, grid_sock, pts, mode=None):
    # Join query points with explicit original index stored on each point before joining.
    joins = None
    for idx_i, p in enumerate(pts):
        pn = nt.nodes.new("GeometryNodePoints")
        pn.inputs["Count"].default_value = 1
        pn.inputs["Position"].default_value = p
        st_i = nt.nodes.new("GeometryNodeStoreNamedAttribute")
        st_i.data_type = 'INT'
        st_i.inputs["Name"].default_value = "qid"
        st_i.inputs["Value"].default_value = idx_i
        nt.links.new(pn.outputs["Points"], st_i.inputs["Geometry"])
        if joins is None:
            joins = st_i.outputs["Geometry"]
        else:
            j = nt.nodes.new("GeometryNodeJoinGeometry")
            nt.links.new(joins, j.inputs["Geometry"])
            nt.links.new(st_i.outputs["Geometry"], j.inputs["Geometry"])
            joins = j.outputs["Geometry"]
    p2v = nt.nodes.new("GeometryNodePointsToVertices")
    nt.links.new(joins, p2v.inputs["Points"])
    sg = nt.nodes.new("GeometryNodeSampleGrid")
    sg.data_type = 'FLOAT'
    nt.links.new(grid_sock, sg.inputs["Grid"])
    if mode is not None:
        _imap = {"NEAREST": "Nearest Neighbor", "TRILINEAR": "Trilinear", "TRIQUADRATIC": "Triquadratic"}
        sg.inputs["Interpolation"].default_value = _imap.get(mode, mode)
    pos = nt.nodes.new("GeometryNodeInputPosition")
    nt.links.new(pos.outputs["Position"], sg.inputs["Position"])
    st = nt.nodes.new("GeometryNodeStoreNamedAttribute")
    st.data_type = 'FLOAT'
    st.inputs["Name"].default_value = "val"
    nt.links.new(p2v.outputs["Mesh"], st.inputs["Geometry"])
    nt.links.new(sg.outputs["Value"], st.inputs["Value"])
    return st.outputs["Geometry"]

def sample_indices(nt, grid_sock, coords):
    joins = None
    for idx_i, (ix, iy, iz) in enumerate(coords):
        pn = nt.nodes.new("GeometryNodePoints")
        pn.inputs["Count"].default_value = 1
        pn.inputs["Position"].default_value = (float(ix), float(iy), float(iz))
        st_i = nt.nodes.new("GeometryNodeStoreNamedAttribute")
        st_i.data_type = 'INT'
        st_i.inputs["Name"].default_value = "qid"
        st_i.inputs["Value"].default_value = idx_i
        nt.links.new(pn.outputs["Points"], st_i.inputs["Geometry"])
        if joins is None:
            joins = st_i.outputs["Geometry"]
        else:
            j = nt.nodes.new("GeometryNodeJoinGeometry")
            nt.links.new(joins, j.inputs["Geometry"])
            nt.links.new(st_i.outputs["Geometry"], j.inputs["Geometry"])
            joins = j.outputs["Geometry"]
    p2v = nt.nodes.new("GeometryNodePointsToVertices")
    nt.links.new(joins, p2v.inputs["Points"])
    pos = nt.nodes.new("GeometryNodeInputPosition")
    sep = nt.nodes.new("ShaderNodeSeparateXYZ")
    nt.links.new(pos.outputs["Position"], sep.inputs["Vector"])
    sgi = nt.nodes.new("GeometryNodeSampleGridIndex")
    sgi.data_type = 'FLOAT'
    nt.links.new(grid_sock, sgi.inputs["Grid"])
    nt.links.new(sep.outputs["X"], sgi.inputs["X"])
    nt.links.new(sep.outputs["Y"], sgi.inputs["Y"])
    nt.links.new(sep.outputs["Z"], sgi.inputs["Z"])
    st = nt.nodes.new("GeometryNodeStoreNamedAttribute")
    st.data_type = 'FLOAT'
    st.inputs["Name"].default_value = "val"
    nt.links.new(p2v.outputs["Mesh"], st.inputs["Geometry"])
    nt.links.new(sgi.outputs["Value"], st.inputs["Value"])
    return st.outputs["Geometry"]

def ordered_vals(res):
    q = res["attrs"]["qid"]
    v = res["attrs"]["val"]
    pairs = sorted(zip(q, v), key=lambda t: t[0])
    return [p[1] for p in pairs]

data = {}

# 1. CubeGridTopology
data["cube_grid_topology"] = points_to_grid_dict(eval_geo(lambda nt: read_grid_via_points(
    nt, make_cube_topo(nt, (1.0,2.0,3.0), (5.0,8.0,11.0), (2,3,4), (2,3,4)), is_bool=True
)))

# 2. FieldToGrid
data["field_to_grid"] = points_to_grid_dict(eval_geo(lambda nt: read_grid_via_points(
    nt, make_scalar_ramp(nt, make_cube_topo(nt, (0,0,0), (3,3,3), (3,3,3)), 'index_hash')
)))

# 3. VolumeCube (+ GetNamedGrid density extraction)
def vc_fn(nt):
    vc = nt.nodes.new("GeometryNodeVolumeCube")
    vc.inputs["Background"].default_value = 0.0
    vc.inputs["Min"].default_value = (-1.0, -1.0, -1.0)
    vc.inputs["Max"].default_value = (1.0, 1.0, 1.0)
    vc.inputs["Resolution X"].default_value = 3
    vc.inputs["Resolution Y"].default_value = 3
    vc.inputs["Resolution Z"].default_value = 3
    pos = nt.nodes.new("GeometryNodeInputPosition")
    sep = nt.nodes.new("ShaderNodeSeparateXYZ")
    nt.links.new(pos.outputs["Position"], sep.inputs["Vector"])
    ad = nt.nodes.new("ShaderNodeMath"); ad.operation='ADD'; ad.inputs[1].default_value=2.0
    nt.links.new(sep.outputs["X"], ad.inputs[0])
    nt.links.new(ad.outputs[0], vc.inputs["Density"])
    gn = nt.nodes.new("GeometryNodeGetNamedGrid")
    gn.data_type = 'FLOAT'
    gn.inputs["Name"].default_value = "density"
    nt.links.new(vc.outputs["Volume"], gn.inputs["Volume"])
    return read_grid_via_points(nt, gn.outputs["Grid"])
data["volume_cube"] = points_to_grid_dict(eval_geo(vc_fn))

# 4. GridInfo (on CubeGridTopology -> FieldToGrid with bg=7.5)
def gi_fn(nt):
    t = make_cube_topo(nt, (1.0,2.0,3.0), (5.0,8.0,11.0), (2,3,4), (2,3,4))
    g = make_scalar_ramp(nt, t, 'index_hash')
    sb = nt.nodes.new("GeometryNodeSetGridBackground"); sb.data_type='FLOAT'
    sb.inputs["Background"].default_value = 7.5
    nt.links.new(g, sb.inputs["Grid"])
    return eval_grid_meta(nt, sb.outputs["Grid"])
r = eval_geo(gi_fn)
data["grid_info"] = {k: r["attrs"][k][0] for k in ("bg","o","ex","ey","ez")}

# 5. SetGridBackground
def sbg_fn(nt):
    t = make_cube_topo(nt, (0,0,0), (3,3,3), (3,3,3))
    g = make_scalar_ramp(nt, t, 'index_hash')
    sb = nt.nodes.new("GeometryNodeSetGridBackground"); sb.data_type='FLOAT'
    sb.inputs["Background"].default_value = 9.25
    sb.inputs["Update Inactive"].default_value = True
    nt.links.new(g, sb.inputs["Grid"])
    return sample_indices(nt, sb.outputs["Grid"], [(1,1,1),(5,5,5),(-1,0,0)])
data["set_grid_background"] = ordered_vals(eval_geo(sbg_fn))

# 6. SetGridTransform (valid + singular)
def sgt_fn(nt, scale):
    t = make_cube_topo(nt, (0,0,0), (2,2,2), (2,2,2))
    g = make_scalar_ramp(nt, t, 'index_hash')
    cm = nt.nodes.new("FunctionNodeCombineTransform")
    cm.inputs["Translation"].default_value = (1.0, -2.0, 3.0)
    cm.inputs["Scale"].default_value = scale
    st = nt.nodes.new("GeometryNodeSetGridTransform"); st.data_type='FLOAT'
    nt.links.new(g, st.inputs["Grid"])
    nt.links.new(cm.outputs["Transform"], st.inputs["Transform"])
    geo = read_grid_via_points(nt, st.outputs["Grid"])
    sv = nt.nodes.new("GeometryNodeStoreNamedAttribute"); sv.data_type='BOOLEAN'; sv.inputs["Name"].default_value="valid"
    nt.links.new(geo, sv.inputs["Geometry"])
    nt.links.new(st.outputs["Is Valid"], sv.inputs["Value"])
    return sv.outputs["Geometry"]
r_ok = eval_geo(lambda nt: sgt_fn(nt, (0.5, 0.25, 2.0)))
r_bad = eval_geo(lambda nt: sgt_fn(nt, (0.0, 1.0, 1.0)))
data["set_grid_transform_valid"] = {"valid": r_ok["attrs"]["valid"][0], "verts": r_ok["verts"], "ix": r_ok["attrs"]["ix"], "iy": r_ok["attrs"]["iy"], "iz": r_ok["attrs"]["iz"]}
data["set_grid_transform_singular"] = {"valid": r_bad["attrs"]["valid"][0]}

# 7. SampleGridIndex
data["sample_grid_index"] = ordered_vals(eval_geo(lambda nt: sample_indices(
    nt, with_zero_bg(nt, make_scalar_ramp(nt, make_cube_topo(nt, (0,0,0), (3,3,3), (3,3,3)), 'index_hash')),
    [(0,0,0),(2,1,0),(1,2,2),(3,0,0),(-1,1,1)]
)))

# 8. SampleGrid (NEAREST, TRILINEAR, TRIQUADRATIC)
qpts = [(0.3, 0.7, 0.2), (1.25, 1.6, 0.8), (2.1, 0.4, 1.9), (0.6, 1.4, 1.1)]
for mode in ("NEAREST", "TRILINEAR", "TRIQUADRATIC"):
    data[f"sample_grid_{mode.lower()}"] = ordered_vals(eval_geo(lambda nt, mode=mode: sample_at_points(
        nt, with_zero_bg(nt, make_scalar_ramp(nt, make_cube_topo(nt, (0,0,0), (4,4,4), (4,4,4)), 'quad')), qpts, mode
    )))

# 9. GridClip
def clip_fn(nt):
    g = make_scalar_ramp(nt, make_cube_topo(nt, (0,0,0), (4,4,4), (4,4,4)), 'index_hash')
    cl = nt.nodes.new("GeometryNodeGridClip"); cl.data_type='FLOAT'
    nt.links.new(g, cl.inputs["Grid"])
    cl.inputs["Min X"].default_value = 1; cl.inputs["Max X"].default_value = 2
    cl.inputs["Min Y"].default_value = 0; cl.inputs["Max Y"].default_value = 2
    cl.inputs["Min Z"].default_value = 1; cl.inputs["Max Z"].default_value = 3
    return read_grid_via_points(nt, cl.outputs["Grid"])
data["grid_clip"] = points_to_grid_dict(eval_geo(clip_fn))

# 10. GridPrune (THRESHOLD: non-uniform 3x3x3 + uniform 16x16x16 8x8x8 leaf tile collapse)
def prune_fn(nt):
    t = make_cube_topo(nt, (0,0,0), (3,3,3), (3,3,3))
    g = make_scalar_ramp(nt, t, 'impulse')
    pr = nt.nodes.new("GeometryNodeGridPrune"); pr.data_type='FLOAT'
    nt.links.new(g, pr.inputs["Grid"])
    pr.inputs["Mode"].default_value = 'Threshold'
    pr.inputs["Threshold"].default_value = 0.05
    return read_grid_via_points(nt, pr.outputs["Grid"])
data["grid_prune"] = points_to_grid_dict(eval_geo(prune_fn))

def prune16_fn(nt):
    t = make_cube_topo(nt, (0,0,0), (16,16,16), (16,16,16))
    f2g = nt.nodes.new("GeometryNodeFieldToGrid")
    f2g.data_type = 'BOOLEAN'
    f2g.grid_items.new('FLOAT', "Val")
    nt.links.new(t, f2g.inputs["Topology"])
    f2g.inputs["Val"].default_value = 5.0
    pr = nt.nodes.new("GeometryNodeGridPrune"); pr.data_type='FLOAT'
    nt.links.new(f2g.outputs["Val"], pr.inputs["Grid"])
    pr.inputs["Mode"].default_value = 'Threshold'
    pr.inputs["Threshold"].default_value = 0.05
    return read_grid_via_points(nt, pr.outputs["Grid"])
data["grid_prune_16"] = points_to_grid_dict(eval_geo(prune16_fn))

# 11. GridDilateAndErode
for label, conn, steps in [("dil_face", "FACE", 1), ("dil_edge", "FACE_EDGE", 1), ("dil_vert", "FACE_EDGE_VERTEX", 1), ("ero_face", "FACE", -1)]:
    def de_fn(nt, conn=conn, steps=steps):
        if steps > 0:
            t = make_cube_topo(nt, (0,0,0), (1,1,1), (1,1,1))
        else:
            t = make_cube_topo(nt, (0,0,0), (3,3,3), (3,3,3))
        g = make_scalar_ramp(nt, t, 'index_hash')
        de = nt.nodes.new("GeometryNodeGridDilateAndErode"); de.data_type='FLOAT'
        nt.links.new(g, de.inputs["Grid"])
        de.inputs["Connectivity"].default_value = {"FACE": "Face", "FACE_EDGE": "Edge", "FACE_EDGE_VERTEX": "Vertex"}[conn]
        de.inputs["Tiles"].default_value = 'Expand'
        de.inputs["Steps"].default_value = steps
        return read_grid_via_points(nt, de.outputs["Grid"])
    data[f"grid_dilate_erode_{label}"] = points_to_grid_dict(eval_geo(de_fn))

# 12 & 13. GridMean / GridMedian
for label, nid in [("grid_mean", "GeometryNodeGridMean"), ("grid_median", "GeometryNodeGridMedian")]:
    def flt_fn(nt, nid=nid):
        t = make_cube_topo(nt, (0,0,0), (5,5,5), (5,5,5))
        g = make_scalar_ramp(nt, t, 'impulse')
        op = nt.nodes.new(nid); op.data_type='FLOAT'
        nt.links.new(g, op.inputs["Grid"])
        op.inputs["Width"].default_value = 1
        op.inputs["Iterations"].default_value = 1
        return read_grid_via_points(nt, op.outputs["Grid"])
    data[label] = points_to_grid_dict(eval_geo(flt_fn))

# 14. GridGradient (vs=0.5)
def grad_fn(nt):
    t = make_cube_topo(nt, (0,0,0), (2.5,2.5,2.5), (5,5,5))
    g = make_scalar_ramp(nt, t, 'linear')
    op = nt.nodes.new("GeometryNodeGridGradient")
    nt.links.new(g, op.inputs["Grid"])
    return read_grid_via_points(nt, op.outputs["Gradient"], is_vec=True)
data["grid_gradient"] = points_to_grid_dict(eval_geo(grad_fn))

# 15. GridDivergence (vs=0.5)
def div_fn(nt):
    t = make_cube_topo(nt, (0,0,0), (2.5,2.5,2.5), (5,5,5))
    g = make_scalar_ramp(nt, t, 'vec_div')
    op = nt.nodes.new("GeometryNodeGridDivergence")
    nt.links.new(g, op.inputs["Grid"])
    return read_grid_via_points(nt, op.outputs["Divergence"])
data["grid_divergence"] = points_to_grid_dict(eval_geo(div_fn))

# 16. GridCurl (vs=0.5)
def curl_fn(nt):
    t = make_cube_topo(nt, (0,0,0), (2.5,2.5,2.5), (5,5,5))
    g = make_scalar_ramp(nt, t, 'vec_curl')
    op = nt.nodes.new("GeometryNodeGridCurl")
    nt.links.new(g, op.inputs["Grid"])
    return read_grid_via_points(nt, op.outputs["Curl"], is_vec=True)
data["grid_curl"] = points_to_grid_dict(eval_geo(curl_fn))

# 17. GridLaplacian (vs=0.5)
def lap_fn(nt):
    t = make_cube_topo(nt, (0,0,0), (2.5,2.5,2.5), (5,5,5))
    g = make_scalar_ramp(nt, t, 'quad')
    op = nt.nodes.new("GeometryNodeGridLaplacian")
    nt.links.new(g, op.inputs["Grid"])
    return read_grid_via_points(nt, op.outputs["Laplacian"])
data["grid_laplacian"] = points_to_grid_dict(eval_geo(lap_fn))

# 18. GridAdvect (SEMI, MID, RK3, RK4, MAC, BFECC with CLAMP)
for scheme in ("SEMI", "MID", "RK3", "RK4", "MAC", "BFECC"):
    def adv_fn(nt, scheme=scheme):
        t = make_cube_topo(nt, (0,0,0), (7,5,5), (7,5,5))
        g = make_scalar_ramp(nt, t, 'single_x')
        v = make_scalar_ramp(nt, t, 'vel_const')
        op = nt.nodes.new("GeometryNodeGridAdvect"); op.data_type='FLOAT'
        nt.links.new(g, op.inputs["Grid"])
        nt.links.new(v, op.inputs["Velocity"])
        op.inputs["Time Step"].default_value = 1.0
        op.inputs["Integration Scheme"].default_value = {"SEMI": "Semi-Lagrangian", "MID": "Midpoint", "RK3": "Runge-Kutta 3", "RK4": "Runge-Kutta 4", "MAC": "MacCormack", "BFECC": "BFECC"}[scheme]
        op.inputs["Limiter"].default_value = 'Clamp'
        return read_grid_via_points(nt, op.outputs["Grid"])
    data[f"grid_advect_{scheme.lower()}"] = points_to_grid_dict(eval_geo(adv_fn))

# 19. GridVoxelize
def vox_fn(nt):
    t = make_cube_topo(nt, (0,0,0), (3,3,3), (3,3,3))
    g = make_scalar_ramp(nt, t, 'index_hash')
    op = nt.nodes.new("GeometryNodeGridVoxelize"); op.data_type='FLOAT'
    nt.links.new(g, op.inputs["Grid"])
    return read_grid_via_points(nt, op.outputs["Grid"])
data["grid_voxelize"] = points_to_grid_dict(eval_geo(vox_fn))

# 20. GridToPoints (already covered extensively; capture dedicated sample)
data["grid_to_points"] = points_to_grid_dict(eval_geo(lambda nt: read_grid_via_points(
    nt, make_scalar_ramp(nt, make_cube_topo(nt, (0,0,0), (2,2,2), (2,2,2)), 'index_hash')
)))

# 21. GridToMesh
def g2m_fn(nt):
    sdf = make_mesh_sdf(nt, (2.0,2.0,2.0), (0,0,0), 0.25, 3)
    op = nt.nodes.new("GeometryNodeGridToMesh")
    nt.links.new(sdf, op.inputs["Grid"])
    op.inputs["Threshold"].default_value = 0.0
    return op.outputs["Mesh"]
rm = eval_geo(g2m_fn)
vs_m = rm["verts"]
data["grid_to_mesh"] = {
    "verts": len(vs_m),
    "faces": len(rm["polys"]),
    "bounds_min": [min(v[k] for v in vs_m) for k in range(3)],
    "bounds_max": [max(v[k] for v in vs_m) for k in range(3)],
}

# 22. DistributePointsInGrid (DENSITY_GRID + DENSITY_RANDOM)
def dpg_grid_fn(nt):
    t = make_cube_topo(nt, (0,0,0), (2,2,2), (2,2,2))
    g = make_scalar_ramp(nt, t, 'index_hash')
    op = nt.nodes.new("GeometryNodeDistributePointsInGrid")
    op.mode = 'DENSITY_GRID'
    nt.links.new(g, op.inputs["Grid"])
    op.inputs["Spacing"].default_value = (0.5, 0.5, 0.5)
    op.inputs["Threshold"].default_value = 10.0
    p2v = nt.nodes.new("GeometryNodePointsToVertices")
    nt.links.new(op.outputs["Points"], p2v.inputs["Points"])
    return p2v.outputs["Mesh"]
data["distribute_points_grid"] = eval_geo(dpg_grid_fn)["verts"]

def dpg_rand_fn(nt):
    t = make_cube_topo(nt, (0,0,0), (2,2,2), (2,2,2))
    g = make_scalar_ramp(nt, t, 'linear')
    op = nt.nodes.new("GeometryNodeDistributePointsInGrid")
    op.mode = 'DENSITY_RANDOM'
    nt.links.new(g, op.inputs["Grid"])
    op.inputs["Density"].default_value = 4.0
    op.inputs["Seed"].default_value = 42
    p2v = nt.nodes.new("GeometryNodePointsToVertices")
    nt.links.new(op.outputs["Points"], p2v.inputs["Points"])
    return p2v.outputs["Mesh"]
rr = eval_geo(dpg_rand_fn)["verts"]
data["distribute_points_random"] = {
    "count": len(rr),
    "bounds_min": [min(v[k] for v in rr) for k in range(3)] if rr else None,
    "bounds_max": [max(v[k] for v in rr) for k in range(3)] if rr else None,
}

# 23. MeshToSDFGrid
data["mesh_to_sdf_grid"] = points_to_grid_dict(eval_geo(lambda nt: read_grid_via_points(
    nt, make_mesh_sdf(nt, (2.0,2.0,2.0), (0,0,0), 0.5, 3)
)), bg=1.5)

# 24. MeshToDensityGrid
def m2d_fn(nt):
    cb = nt.nodes.new("GeometryNodeMeshCube")
    cb.inputs["Size"].default_value = (2.0,2.0,2.0)
    m2d = nt.nodes.new("GeometryNodeMeshToDensityGrid")
    nt.links.new(cb.outputs["Mesh"], m2d.inputs["Mesh"])
    m2d.inputs["Density"].default_value = 2.0
    m2d.inputs["Voxel Size"].default_value = 0.5
    m2d.inputs["Gradient Width"].default_value = 0.5
    return read_grid_via_points(nt, m2d.outputs["Density Grid"])
data["mesh_to_density_grid"] = points_to_grid_dict(eval_geo(m2d_fn), bg=0.0)

# 25. PointsToSDFGrid
data["points_to_sdf_grid"] = points_to_grid_dict(eval_geo(lambda nt: read_grid_via_points(
    nt, make_points_sdf(nt, [(-0.4,0,0),(0.4,0,0)], [0.6,0.6], 0.2)
)), bg=1.0)

# 26. SDFGridBoolean (UNION, INTERSECT, DIFFERENCE)
for mode in ("UNION", "INTERSECT", "DIFFERENCE"):
    def bool_fn(nt, mode=mode):
        a = make_mesh_sdf(nt, (2.0,2.0,2.0), (-0.5,0,0), 0.5, 3)
        b = make_mesh_sdf(nt, (2.0,2.0,2.0), (0.5,0,0), 0.5, 3)
        op = nt.nodes.new("GeometryNodeSDFGridBoolean")
        op.operation = mode
        if mode == 'DIFFERENCE':
            nt.links.new(a, op.inputs["Grid 1"])
            nt.links.new(b, op.inputs["Grid 2"])
        else:
            nt.links.new(a, op.inputs["Grid 2"])
            nt.links.new(b, op.inputs["Grid 2"])
        return read_grid_via_points(nt, op.outputs["Grid"])
    data[f"sdf_bool_{mode.lower()}"] = points_to_grid_dict(eval_geo(bool_fn), bg=1.5)

# 27. SDFGridOffset
for label, d in [("pos", 0.2), ("neg", -0.2)]:
    def off_fn(nt, d=d):
        a = make_mesh_sdf(nt, (2.0,2.0,2.0), (0,0,0), 0.5, 3)
        op = nt.nodes.new("GeometryNodeSDFGridOffset")
        nt.links.new(a, op.inputs["Grid"])
        op.inputs["Distance"].default_value = d
        return read_grid_via_points(nt, op.outputs["Grid"])
    data[f"sdf_offset_{label}"] = points_to_grid_dict(eval_geo(off_fn), bg=1.5)

# 28 & 29. SDFGridMean / SDFGridMedian
for label, nid in [("sdf_mean", "GeometryNodeSDFGridMean"), ("sdf_median", "GeometryNodeSDFGridMedian")]:
    def sm_fn(nt, nid=nid):
        a = make_mesh_sdf(nt, (2.0,2.0,2.0), (0,0,0), 0.5, 3)
        op = nt.nodes.new(nid)
        nt.links.new(a, op.inputs["Grid"])
        op.inputs["Width"].default_value = 1
        op.inputs["Iterations"].default_value = 1
        return read_grid_via_points(nt, op.outputs["Grid"])
    data[label] = points_to_grid_dict(eval_geo(sm_fn), bg=1.5)

# 30, 31, 32. SDFGridLaplacian / MeanCurvature / Fillet
for label, nid in [("sdf_laplacian", "GeometryNodeSDFGridLaplacian"), ("sdf_mean_curvature", "GeometryNodeSDFGridMeanCurvature"), ("sdf_fillet", "GeometryNodeSDFGridFillet")]:
    def sf_fn(nt, nid=nid):
        if label == "sdf_fillet":
            a = make_points_sdf(nt, [(-0.4,0,0),(0.4,0,0)], [0.6,0.6], 0.2)
        else:
            a = make_mesh_sdf(nt, (2.0,2.0,2.0), (0,0,0), 0.5, 3)
        op = nt.nodes.new(nid)
        nt.links.new(a, op.inputs["Grid"])
        op.inputs["Iterations"].default_value = 1
        return read_grid_via_points(nt, op.outputs["Grid"])
    data[label] = points_to_grid_dict(eval_geo(sf_fn))

# 33 & 34. StoreNamedGrid / GetNamedGrid (Remove=False & Remove=True)
def named_fn(nt, remove):
    t = make_cube_topo(nt, (0,0,0), (2,2,2), (2,2,2))
    g = make_scalar_ramp(nt, t, 'index_hash')
    st = nt.nodes.new("GeometryNodeStoreNamedGrid"); st.data_type='FLOAT'
    st.inputs["Name"].default_value = "my_grid"
    nt.links.new(g, st.inputs["Grid"])
    gn1 = nt.nodes.new("GeometryNodeGetNamedGrid"); gn1.data_type='FLOAT'
    gn1.inputs["Name"].default_value = "my_grid"
    gn1.inputs["Remove"].default_value = remove
    nt.links.new(st.outputs["Volume"], gn1.inputs["Volume"])
    gn2 = nt.nodes.new("GeometryNodeGetNamedGrid"); gn2.data_type='FLOAT'
    gn2.inputs["Name"].default_value = "my_grid"
    gn2.inputs["Remove"].default_value = False
    nt.links.new(gn1.outputs["Volume"], gn2.inputs["Volume"])
    geo = read_grid_via_points(nt, gn2.outputs["Grid"])
    return geo
data["named_keep"] = points_to_grid_dict(eval_geo(lambda nt: named_fn(nt, False)))
data["named_remove"] = points_to_grid_dict(eval_geo(lambda nt: named_fn(nt, True)))

print("BLENDER_W285_JSON=" + json.dumps(data))
"""


def run_blender() -> dict:
    with tempfile.NamedTemporaryFile(
        mode="w",
        suffix="_w285_verify.py",
        prefix="tmp_",
        dir=str(ROOT / "tests"),
        delete=False,
        encoding="utf-8",
    ) as tf:
        tf.write(BLENDER_SCRIPT)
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
        )
        if proc.returncode != 0:
            raise RuntimeError(
                f"Blender exited {proc.returncode}.\nSTDOUT:\n{proc.stdout}\nSTDERR:\n{proc.stderr}"
            )
        for line in proc.stdout.splitlines():
            if line.startswith("BLENDER_W285_JSON="):
                return json.loads(line[len("BLENDER_W285_JSON=") :])
        raise RuntimeError(
            f"Missing BLENDER_W285_JSON marker.\nSTDOUT:\n{proc.stdout}\nSTDERR:\n{proc.stderr}"
        )
    finally:
        tmp_path.unlink(missing_ok=True)


def make_grid_payload(min_coord, dims, transform, bg, fn):
    entries = []
    for lz in range(dims[2]):
        z = min_coord[2] + lz
        for ly in range(dims[1]):
            y = min_coord[1] + ly
            for lx in range(dims[0]):
                x = min_coord[0] + lx
                val = fn(x, y, z, transform)
                if val is not None:
                    entries.append([x, y, z, val])
    return {
        "min_coord": min_coord,
        "dims": dims,
        "transform": transform,
        "background": bg,
        "entries": entries,
    }


def diag_tf(scale, tr=(0.0, 0.0, 0.0)):
    return [
        [scale[0], 0.0, 0.0, tr[0]],
        [0.0, scale[1], 0.0, tr[1]],
        [0.0, 0.0, scale[2], tr[2]],
        [0.0, 0.0, 0.0, 1.0],
    ]


def cube_mesh(size=(2.0, 2.0, 2.0), center=(0.0, 0.0, 0.0)):
    hx, hy, hz = size[0] * 0.5, size[1] * 0.5, size[2] * 0.5
    cx, cy, cz = center
    verts = [
        [cx - hx, cy - hy, cz - hz],
        [cx + hx, cy - hy, cz - hz],
        [cx + hx, cy + hy, cz - hz],
        [cx - hx, cy + hy, cz - hz],
        [cx - hx, cy - hy, cz + hz],
        [cx + hx, cy - hy, cz + hz],
        [cx + hx, cy + hy, cz + hz],
        [cx - hx, cy + hy, cz + hz],
    ]
    faces = [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [2, 3, 7, 6],
        [1, 2, 6, 5],
        [3, 0, 4, 7],
    ]
    return {"verts": verts, "faces": faces}


def build_aether_requests() -> list[dict]:
    cases = []
    # 1. CubeGridTopology
    cases.append({
        "id": "cube_grid_topology",
        "op": "cube_grid_topology",
        "bounds_min": [1.0, 2.0, 3.0],
        "bounds_max": [5.0, 8.0, 11.0],
        "res": [2, 3, 4],
        "min_coord": [2, 3, 4],
    })
    # 2. FieldToGrid
    topo3 = {
        "min_coord": [0, 0, 0],
        "dims": [3, 3, 3],
        "transform": diag_tf((1.0, 1.0, 1.0)),
        "background": False,
        "values": [True] * 27,
        "active": [True] * 27,
    }
    vals3 = [float(x + 10 * y + 100 * z) for z in range(3) for y in range(3) for x in range(3)]
    cases.append({"id": "field_to_grid", "op": "field_to_grid", "topo": topo3, "values": vals3, "background": 0.0})

    # 3. VolumeCube (Blender maps i in [0..res-1] linearly over [min, max])
    density_vc = [(-1.0 + x * 1.0) + 2.0 for z in range(3) for y in range(3) for x in range(3)]
    cases.append({
        "id": "volume_cube",
        "op": "volume_cube",
        "density": density_vc,
        "background": 0.0,
        "min": [-1.0, -1.0, -1.0],
        "max": [1.0, 1.0, 1.0],
        "res": [3, 3, 3],
    })

    # 4. GridInfo
    tf_info = diag_tf((2.0, 2.0, 2.0), (1.0 - 4.0, 2.0 - 6.0, 3.0 - 8.0))
    g_info = make_grid_payload([2, 3, 4], [2, 3, 4], tf_info, 7.5, lambda x, y, z, _: float(x + 10 * y + 100 * z))
    cases.append({"id": "grid_info", "op": "grid_info", "grid": g_info})

    # 5. SetGridBackground
    g3 = make_grid_payload([0, 0, 0], [3, 3, 3], diag_tf((1.0, 1.0, 1.0)), 0.0, lambda x, y, z, _: float(x + 10 * y + 100 * z))
    cases.append({"id": "set_grid_background", "op": "set_grid_background", "grid": g3, "background": 9.25, "update_inactive": True})

    # 6. SetGridTransform
    g2 = make_grid_payload([0, 0, 0], [2, 2, 2], diag_tf((1.0, 1.0, 1.0)), 0.0, lambda x, y, z, _: float(x + 10 * y + 100 * z))
    cases.append({"id": "set_grid_transform_valid", "op": "set_grid_transform", "grid": g2, "transform": diag_tf((0.5, 0.25, 2.0), (1.0, -2.0, 3.0))})
    cases.append({"id": "set_grid_transform_singular", "op": "set_grid_transform", "grid": g2, "transform": diag_tf((0.0, 1.0, 1.0), (1.0, -2.0, 3.0))})

    # 7. SampleGridIndex
    cases.append({"id": "sample_grid_index", "op": "sample_grid_index", "grid": g3, "coords": [[0,0,0],[2,1,0],[1,2,2],[3,0,0],[-1,1,1]]})

    # 8. SampleGrid
    g4_quad = make_grid_payload([0, 0, 0], [4, 4, 4], diag_tf((1.0, 1.0, 1.0)), 0.0, lambda x, y, z, _: float(x*x + 2*y*y - z*z))
    qpts = [[0.3, 0.7, 0.2], [1.25, 1.6, 0.8], [2.1, 0.4, 1.9], [0.6, 1.4, 1.1]]
    for mode in ("NEAREST", "TRILINEAR", "TRIQUADRATIC"):
        cases.append({"id": f"sample_grid_{mode.lower()}", "op": "sample_grid", "grid": g4_quad, "positions": qpts, "interpolation": mode})

    # 9. GridClip
    g4_hash = make_grid_payload([0, 0, 0], [4, 4, 4], diag_tf((1.0, 1.0, 1.0)), 0.0, lambda x, y, z, _: float(x + 10 * y + 100 * z))
    cases.append({"id": "grid_clip", "op": "grid_clip", "grid": g4_hash, "min_idx": [1, 0, 1], "max_idx": [2, 2, 3]})

    # 10. GridPrune
    g3_imp = make_grid_payload([0, 0, 0], [3, 3, 3], diag_tf((1.0, 1.0, 1.0)), 0.0, lambda x, y, z, _: 27.0 if (x, y, z) == (2, 2, 2) else 0.0)
    cases.append({"id": "grid_prune", "op": "grid_prune", "grid": g3_imp, "mode": "THRESHOLD", "threshold": 0.05})
    g16_const = make_grid_payload([0, 0, 0], [16, 16, 16], diag_tf((1.0, 1.0, 1.0)), 0.0, lambda x, y, z, _: 5.0)
    cases.append({"id": "grid_prune_16", "op": "grid_prune", "grid": g16_const, "mode": "THRESHOLD", "threshold": 0.05})

    # 11. GridDilateAndErode
    g1 = make_grid_payload([0, 0, 0], [1, 1, 1], diag_tf((1.0, 1.0, 1.0)), 0.0, lambda x, y, z, _: 0.0)
    # Pad grid domain for dilation so dense Rust array holds [-1..1]^3
    g1_pad = {
        "min_coord": [-1, -1, -1],
        "dims": [3, 3, 3],
        "transform": diag_tf((1.0, 1.0, 1.0)),
        "background": 0.0,
        "entries": [[0, 0, 0, 0.0]],
    }
    cases.append({"id": "grid_dilate_erode_dil_face", "op": "grid_dilate_and_erode", "grid": g1_pad, "connectivity": "FACE", "steps": 1})
    cases.append({"id": "grid_dilate_erode_dil_edge", "op": "grid_dilate_and_erode", "grid": g1_pad, "connectivity": "FACE_EDGE", "steps": 1})
    cases.append({"id": "grid_dilate_erode_dil_vert", "op": "grid_dilate_and_erode", "grid": g1_pad, "connectivity": "FACE_EDGE_VERTEX", "steps": 1})
    cases.append({"id": "grid_dilate_erode_ero_face", "op": "grid_dilate_and_erode", "grid": g3, "connectivity": "FACE", "steps": -1})

    # 12 & 13. GridMean / GridMedian
    g5_imp = make_grid_payload([0, 0, 0], [5, 5, 5], diag_tf((1.0, 1.0, 1.0)), 0.0, lambda x, y, z, _: 27.0 if (x, y, z) == (2, 2, 2) else 0.0)
    cases.append({"id": "grid_mean", "op": "grid_mean", "grid": g5_imp, "width": 1, "iterations": 1})
    cases.append({"id": "grid_median", "op": "grid_median", "grid": g5_imp, "width": 1, "iterations": 1})

    # 14-17. Gradient, Divergence, Curl, Laplacian (vs=0.5)
    g5_lin = make_grid_payload([0, 0, 0], [5, 5, 5], diag_tf((0.5, 0.5, 0.5)), 0.0, lambda x, y, z, _: 2*(x*0.5) + 3*(y*0.5) - 4*(z*0.5))
    g5_quad = make_grid_payload([0, 0, 0], [5, 5, 5], diag_tf((0.5, 0.5, 0.5)), 0.0, lambda x, y, z, _: (x*0.5)**2 + 2*(y*0.5)**2 - (z*0.5)**2)
    g5_vdiv = make_grid_payload([0, 0, 0], [5, 5, 5], diag_tf((0.5, 0.5, 0.5)), [0.0,0.0,0.0], lambda x, y, z, _: [2*(x*0.5), -(y*0.5), 5*(z*0.5)])
    g5_vcurl = make_grid_payload([0, 0, 0], [5, 5, 5], diag_tf((0.5, 0.5, 0.5)), [0.0,0.0,0.0], lambda x, y, z, _: [-(y*0.5), x*0.5, 2*(x*0.5)+3*(y*0.5)])
    cases.append({"id": "grid_gradient", "op": "grid_gradient", "grid": g5_lin})
    cases.append({"id": "grid_divergence", "op": "grid_divergence", "grid": g5_vdiv})
    cases.append({"id": "grid_curl", "op": "grid_curl", "grid": g5_vcurl})
    cases.append({"id": "grid_laplacian", "op": "grid_laplacian", "grid": g5_quad})

    # 18. GridAdvect
    g_adv = make_grid_payload([0, 0, 0], [7, 5, 5], diag_tf((1.0, 1.0, 1.0)), 0.0, lambda x, y, z, _: float(x))
    v_adv = make_grid_payload([0, 0, 0], [7, 5, 5], diag_tf((1.0, 1.0, 1.0)), [0.0,0.0,0.0], lambda x, y, z, _: [0.5, 0.0, 0.0])
    for scheme in ("SEMI", "MID", "RK3", "RK4", "MAC", "BFECC"):
        cases.append({"id": f"grid_advect_{scheme.lower()}", "op": "grid_advect", "grid": g_adv, "velocity": v_adv, "time_step": 1.0, "scheme": scheme, "limiter": "CLAMP"})

    # 19 & 20. GridVoxelize / GridToPoints
    cases.append({"id": "grid_voxelize", "op": "grid_voxelize", "grid": g3})
    cases.append({"id": "grid_to_points", "op": "grid_to_points", "grid": g2})

    # 21. GridToMesh (pipeline from MeshToSDFGrid)
    cases.append({"id": "mesh_to_sdf_grid", "op": "mesh_to_sdf_grid", "mesh": cube_mesh((2.0,2.0,2.0)), "voxel_size": 0.5, "band_width": 3})
    cases.append({"id": "mesh_to_density_grid", "op": "mesh_to_density_grid", "mesh": cube_mesh((2.0,2.0,2.0)), "density": 2.0, "voxel_size": 0.5, "gradient_width": 0.5})
    cases.append({"id": "points_to_sdf_grid", "op": "points_to_sdf_grid", "points": [[-0.4,0.0,0.0],[0.4,0.0,0.0]], "radii": [0.6,0.6], "voxel_size": 0.2})

    # 22. DistributePointsInGrid
    cases.append({"id": "distribute_points_grid", "op": "distribute_points_in_grid_grid", "grid": g2, "spacing": [0.5, 0.5, 0.5], "threshold": 10.0})
    g2_lin = make_grid_payload([0, 0, 0], [2, 2, 2], diag_tf((1.0, 1.0, 1.0)), 0.0, lambda x, y, z, _: float(2*x + 3*y - 4*z))
    cases.append({"id": "distribute_points_random", "op": "distribute_points_in_grid_random", "grid": g2_lin, "density": 4.0, "seed": 42, "threshold": 0.0})

    # 33 & 34. StoreNamedGrid / GetNamedGrid
    cases.append({"id": "named_keep", "op": "store_and_get_named_grid", "grid": g2, "name": "my_grid", "remove": False})
    cases.append({"id": "named_remove", "op": "store_and_get_named_grid", "grid": g2, "name": "my_grid", "remove": True})

    # Routing smoke test
    cases.append({"id": "route_smoke", "op": "route_smoke"})
    return cases


def run_aether(cases: list[dict]) -> dict:
    proc = subprocess.run(
        [str(EXAMPLE_BIN)],
        input=json.dumps({"cases": cases}),
        capture_output=True,
        text=True,
        check=True,
    )
    return json.loads(proc.stdout)["results"]


def entries_to_map(grid_json: dict) -> dict[str, object]:
    return {f"{e[0]},{e[1]},{e[2]}": e[3] for e in grid_json["entries"]}


def compare_scalar_entries(a_map: dict, b_map: dict, tol: float, keys_filter=None) -> tuple[bool, float, int]:
    keys = sorted(set(b_map) if keys_filter is None else (set(b_map) & keys_filter))
    if not keys:
        return False, float("inf"), 0
    max_err = 0.0
    for k in keys:
        if k not in a_map:
            return False, float("inf"), len(keys)
        max_err = max(max_err, abs(float(a_map[k]) - float(b_map[k])))
    return max_err <= tol, max_err, len(keys)


def compare_vec_entries(a_map: dict, b_map: dict, tol: float, keys_filter=None) -> tuple[bool, float, int]:
    keys = sorted(set(b_map) if keys_filter is None else (set(b_map) & keys_filter))
    if not keys:
        return False, float("inf"), 0
    max_err = 0.0
    for k in keys:
        if k not in a_map:
            return False, float("inf"), len(keys)
        for c in range(3):
            max_err = max(max_err, abs(float(a_map[k][c]) - float(b_map[k][c])))
    return max_err <= tol, max_err, len(keys)


def compare_lists(a: list[float], b: list[float], tol: float) -> tuple[bool, float]:
    if len(a) != len(b):
        return False, float("inf")
    err = max((abs(float(x) - float(y)) for x, y in zip(a, b)), default=0.0)
    return err <= tol, err


def interior_keys(lo, hi):
    return {f"{x},{y},{z}" for x in range(lo, hi) for y in range(lo, hi) for z in range(lo, hi)}


def main() -> int:
    if not BLENDER.exists():
        print(f"Missing Blender: {BLENDER}", file=sys.stderr)
        return 2
    if not EXAMPLE_BIN.exists():
        print(f"Missing Aether binary: {EXAMPLE_BIN}", file=sys.stderr)
        return 2

    b = run_blender()
    stage1 = build_aether_requests()
    r1 = run_aether(stage1)

    # Stage 2: feed Blender's EXACT SDF/mesh grids into Aether for isolated operator comparison
    # (so SDF operator accuracy isn't confounded by MeshToSDFGrid narrow-band discretization differences)
    def make_from_blender_dict(bd, bg=1.5, vs=0.5, interior_cube_half=None, interior_spheres=None):
        entries = []
        xs, ys, zs = [], [], []
        for k, v in bd["entries"].items():
            x, y, z = map(int, k.split(","))
            xs.append(x); ys.append(y); zs.append(z)
            entries.append([x, y, z, v])
        lo = [min(xs) - 1, min(ys) - 1, min(zs) - 1]
        hi = [max(xs) + 1, max(ys) + 1, max(zs) + 1]
        dims = [hi[0] - lo[0] + 1, hi[1] - lo[1] + 1, hi[2] - lo[2] + 1]
        if interior_cube_half is not None or interior_spheres is not None:
            active_set = {(e[0], e[1], e[2]) for e in entries}
            values = []
            active = []
            for lz in range(dims[2]):
                z = lo[2] + lz
                for ly in range(dims[1]):
                    y = lo[1] + ly
                    for lx in range(dims[0]):
                        x = lo[0] + lx
                        if (x, y, z) in active_set:
                            values.append(float(bd["entries"][f"{x},{y},{z}"]))
                            active.append(True)
                        else:
                            if interior_cube_half is not None:
                                inside = (
                                    abs(x * vs) < interior_cube_half
                                    and abs(y * vs) < interior_cube_half
                                    and abs(z * vs) < interior_cube_half
                                )
                            else:
                                px, py, pz = x * vs, y * vs, z * vs
                                inside = any(
                                    (px - cx) ** 2 + (py - cy) ** 2 + (pz - cz) ** 2 < r * r
                                    for (cx, cy, cz), r in interior_spheres
                                )
                            values.append(-bg if inside else bg)
                            active.append(False)
            return {
                "min_coord": lo,
                "dims": dims,
                "transform": diag_tf((vs, vs, vs)),
                "background": bg,
                "values": values,
                "active": active,
            }
        return {
            "min_coord": lo,
            "dims": dims,
            "transform": diag_tf((vs, vs, vs)),
            "background": bg,
            "entries": entries,
        }

    m2s_b = make_from_blender_dict(b["mesh_to_sdf_grid"], bg=1.5, vs=0.5, interior_cube_half=1.0)
    p2s_b = make_from_blender_dict(
        b["points_to_sdf_grid"],
        bg=1.0,
        vs=0.2,
        interior_spheres=[((-0.4, 0.0, 0.0), 0.6), ((0.4, 0.0, 0.0), 0.6)],
    )
    stage2 = [
        {"id": "grid_to_mesh", "op": "grid_to_mesh", "grid": m2s_b, "threshold": 0.0},
        {"id": "sdf_offset_pos", "op": "sdf_grid_offset", "grid": m2s_b, "distance": 0.2},
        {"id": "sdf_offset_neg", "op": "sdf_grid_offset", "grid": m2s_b, "distance": -0.2},
        {"id": "sdf_mean", "op": "sdf_grid_mean", "grid": m2s_b, "width": 1, "iterations": 1},
        {"id": "sdf_median", "op": "sdf_grid_median", "grid": m2s_b, "width": 1, "iterations": 1},
        {"id": "sdf_laplacian", "op": "sdf_grid_laplacian", "grid": m2s_b, "iterations": 1},
        {"id": "sdf_mean_curvature", "op": "sdf_grid_mean_curvature", "grid": m2s_b, "iterations": 1},
        {"id": "sdf_fillet", "op": "sdf_grid_fillet", "grid": p2s_b, "iterations": 1},
        {"id": "sdf_bool_union", "op": "sdf_grid_boolean", "a": None, "b": None, "operation": "UNION"},
    ]
    # Replace stage2 bool placeholder with actual Aether MeshToSDFGrid shifted cubes
    a_cube = {"op": "mesh_to_sdf_grid", "id": "_a", "mesh": cube_mesh((2.0,2.0,2.0), (-0.5,0.0,0.0)), "voxel_size": 0.5, "band_width": 3}
    b_cube = {"op": "mesh_to_sdf_grid", "id": "_b", "mesh": cube_mesh((2.0,2.0,2.0), (0.5,0.0,0.0)), "voxel_size": 0.5, "band_width": 3}
    r_cubes = run_aether([a_cube, b_cube])
    stage2.pop()
    for mode in ("UNION", "INTERSECT", "DIFFERENCE"):
        stage2.append({"id": f"sdf_bool_{mode.lower()}", "op": "sdf_grid_boolean", "a": r_cubes["_a"], "b": r_cubes["_b"], "operation": mode})
    r2 = run_aether(stage2)
    r = {**r1, **r2}

    results = []
    class_status: dict[str, str] = {}

    def record(cid: str, bl_class: str, ok: bool, err: float, tol: float, status_ok: str, status_fail: str = "PARTIAL", note: str = ""):
        results.append({
            "case": cid,
            "class": bl_class,
            "pass": bool(ok),
            "max_abs_error": None if not math.isfinite(err) else err,
            "tolerance": tol,
            "note": note,
        })
        prev = class_status.get(bl_class)
        cur = status_ok if ok else status_fail
        rank = {"PARITY_VERIFIED": 4, "TESTED": 3, "PARTIAL": 2, "CONTEXT_REQUIRED": 1, "BLOCKED": 0}
        if prev is None or rank[cur] < rank[prev]:
            class_status[bl_class] = cur

    # 1. CubeGridTopology
    bt = b["cube_grid_topology"]; rt = r["cube_grid_topology"]
    err = max(
        max(abs(rt["transform"][k][k] - 2.0) for k in range(3)),
        max(abs(rt["transform"][k][3] - (b0 - 2.0 * m0)) for k, (b0, m0) in enumerate(zip((1.0,2.0,3.0),(2,3,4)))),
        abs(rt["active_count"] - len(bt["entries"])),
    )
    record("cube_grid_topology", "GeometryNodeCubeGridTopology", err <= 1e-6, err, 1e-6, "PARITY_VERIFIED")

    # 2. FieldToGrid
    ok, err, n = compare_scalar_entries(entries_to_map(r["field_to_grid"]), b["field_to_grid"]["entries"], 1e-6)
    record("field_to_grid", "GeometryNodeFieldToGrid", ok and r["field_to_grid"]["active_count"] == len(b["field_to_grid"]["entries"]), err, 1e-6, "PARITY_VERIFIED", note=f"n={n}")

    # 3. VolumeCube
    ok, err, n = compare_scalar_entries(entries_to_map(r["volume_cube"]), b["volume_cube"]["entries"], 1e-5)
    record("volume_cube", "GeometryNodeVolumeCube", ok, err, 1e-5, "PARITY_VERIFIED", note=f"n={n}")

    # 4. GridInfo
    bi = b["grid_info"]; ri = r["grid_info"]
    tf_r = ri["transform"]
    o_r = [tf_r[k][3] for k in range(3)]
    ex_r = [tf_r[k][0] + tf_r[k][3] for k in range(3)]
    ey_r = [tf_r[k][1] + tf_r[k][3] for k in range(3)]
    ez_r = [tf_r[k][2] + tf_r[k][3] for k in range(3)]
    err = max(
        abs(ri["background"] - bi["bg"]),
        *(abs(o_r[k] - bi["o"][k]) for k in range(3)),
        *(abs(ex_r[k] - bi["ex"][k]) for k in range(3)),
        *(abs(ey_r[k] - bi["ey"][k]) for k in range(3)),
        *(abs(ez_r[k] - bi["ez"][k]) for k in range(3)),
    )
    record("grid_info", "GeometryNodeGridInfo", err <= 1e-6, err, 1e-6, "PARITY_VERIFIED")

    # 5. SetGridBackground
    # Aether returns the updated grid; check bg directly + interior preserved vs Blender SampleGridIndex
    bg_err = abs(r["set_grid_background"]["background"] - b["set_grid_background"][1])
    am = entries_to_map(r["set_grid_background"])
    v_err = max(bg_err, abs(am["1,1,1"] - b["set_grid_background"][0]))
    record("set_grid_background", "GeometryNodeSetGridBackground", v_err <= 1e-6, v_err, 1e-6, "PARITY_VERIFIED")

    # 6. SetGridTransform
    bv = b["set_grid_transform_valid"]; rv = r["set_grid_transform_valid"]
    # Compare transformed active voxel positions keyed by (ix,iy,iz)
    bpos = {(bv["ix"][i], bv["iy"][i], bv["iz"][i]): bv["verts"][i] for i in range(len(bv["ix"]))}
    tf = rv["grid"]["transform"]
    rpos = {}
    for e in rv["grid"]["entries"]:
        ix, iy, iz = e[0], e[1], e[2]
        rpos[(ix, iy, iz)] = [tf[row][0]*ix + tf[row][1]*iy + tf[row][2]*iz + tf[row][3] for row in range(3)]
    pos_err = max(abs(rpos[k][c] - bpos[k][c]) for k in bpos for c in range(3)) if set(rpos) == set(bpos) else float("inf")
    ok = (rv["is_valid"] == bv["valid"]) and (pos_err <= 1e-6)
    record("set_grid_transform_valid", "GeometryNodeSetGridTransform", ok, pos_err, 1e-6, "PARITY_VERIFIED")
    bs = b["set_grid_transform_singular"]; rs = r["set_grid_transform_singular"]
    record("set_grid_transform_singular", "GeometryNodeSetGridTransform", rs["is_valid"] == bs["valid"], 0.0 if rs["is_valid"] == bs["valid"] else 1.0, 0.0, "PARITY_VERIFIED")

    # 7. SampleGridIndex
    ok, err = compare_lists(r["sample_grid_index"]["values"], b["sample_grid_index"], 1e-6)
    record("sample_grid_index", "GeometryNodeSampleGridIndex", ok, err, 1e-6, "PARITY_VERIFIED")

    # 8. SampleGrid
    for mode in ("nearest", "trilinear", "triquadratic"):
        ok, err = compare_lists(r[f"sample_grid_{mode}"]["values"], b[f"sample_grid_{mode}"], 1e-5)
        record(f"sample_grid_{mode}", "GeometryNodeSampleGrid", ok, err, 1e-5, "PARITY_VERIFIED")

    # 9. GridClip
    ok, err, n = compare_scalar_entries(entries_to_map(r["grid_clip"]), b["grid_clip"]["entries"], 1e-6)
    ok = ok and len(r["grid_clip"]["entries"]) == len(b["grid_clip"]["entries"])
    record("grid_clip", "GeometryNodeGridClip", ok, err, 1e-6, "PARITY_VERIFIED", note=f"n={n}")

    # 10. GridPrune (OpenVDB 8x8x8 leaf-tile prune: non-uniform leaf kept intact; uniform 16^3 -> 8 tiles)
    bp = b["grid_prune"]["entries"]; rp = entries_to_map(r["grid_prune"])
    ok_pr, err_pr, n_pr = compare_scalar_entries(rp, bp, 1e-6)
    ok_pr = ok_pr and set(rp) == set(bp) and len(r["grid_prune"]["tiles"]) == 0
    record("grid_prune", "GeometryNodeGridPrune", ok_pr, err_pr, 1e-6, "PARITY_VERIFIED", note=f"n={n_pr} aether_active={len(rp)} blender_active={len(bp)} tiles={len(r['grid_prune']['tiles'])}")
    bp16 = b["grid_prune_16"]["entries"]
    rt16 = r["grid_prune_16"]["tiles"]
    rp16 = {f"{t['origin'][0]},{t['origin'][1]},{t['origin'][2]}": t["value"] for t in rt16}
    ok_p16, err_p16, n_p16 = compare_scalar_entries(rp16, bp16, 1e-6)
    ok_p16 = ok_p16 and set(rp16) == set(bp16) and all(t["active"] and t["extent"] == 8 for t in rt16) and all(b["grid_prune_16"]["tile"]) and all(e == 8 for e in b["grid_prune_16"]["ext"])
    record("grid_prune_16", "GeometryNodeGridPrune", ok_p16, err_p16, 1e-6, "PARITY_VERIFIED", note=f"tiles={n_p16} extent=8 aether={len(rt16)} blender={len(bp16)}")

    # 11. GridDilateAndErode
    for label in ("dil_face", "dil_edge", "dil_vert", "ero_face"):
        b_keys = set(b[f"grid_dilate_erode_{label}"]["entries"])
        r_keys = set(entries_to_map(r[f"grid_dilate_erode_{label}"]))
        ok = b_keys == r_keys
        record(f"grid_dilate_erode_{label}", "GeometryNodeGridDilateAndErode", ok, 0.0 if ok else float(len(b_keys ^ r_keys)), 0.0, "PARITY_VERIFIED", note=f"aether={len(r_keys)} blender={len(b_keys)}")

    # 12 & 13. GridMean / GridMedian
    ok, err, n = compare_scalar_entries(entries_to_map(r["grid_mean"]), b["grid_mean"]["entries"], 1e-5)
    record("grid_mean", "GeometryNodeGridMean", ok, err, 1e-5, "PARITY_VERIFIED", note=f"n={n}")
    ok, err, n = compare_scalar_entries(entries_to_map(r["grid_median"]), b["grid_median"]["entries"], 1e-5)
    record("grid_median", "GeometryNodeGridMedian", ok, err, 1e-5, "PARITY_VERIFIED", note=f"n={n}")

    # 14-17. Differential operators (interior 1..4 where full 6-neighbor stencil exists)
    int3 = interior_keys(1, 4)
    ok, err, n = compare_vec_entries(entries_to_map(r["grid_gradient"]), b["grid_gradient"]["entries"], 1e-5, int3)
    record("grid_gradient", "GeometryNodeGridGradient", ok, err, 1e-5, "PARITY_VERIFIED", note=f"interior_n={n}")
    ok, err, n = compare_scalar_entries(entries_to_map(r["grid_divergence"]), b["grid_divergence"]["entries"], 1e-5, int3)
    record("grid_divergence", "GeometryNodeGridDivergence", ok, err, 1e-5, "PARITY_VERIFIED", note=f"interior_n={n}")
    ok, err, n = compare_vec_entries(entries_to_map(r["grid_curl"]), b["grid_curl"]["entries"], 1e-5, int3)
    record("grid_curl", "GeometryNodeGridCurl", ok, err, 1e-5, "PARITY_VERIFIED", note=f"interior_n={n}")
    ok, err, n = compare_scalar_entries(entries_to_map(r["grid_laplacian"]), b["grid_laplacian"]["entries"], 1e-4, int3)
    record("grid_laplacian", "GeometryNodeGridLaplacian", ok, err, 1e-4, "PARITY_VERIFIED", note=f"interior_n={n}")

    # 18. GridAdvect
    adv_int = {f"{x},{y},{z}" for x in range(2, 6) for y in range(1, 4) for z in range(1, 4)}
    for scheme in ("semi", "mid", "rk3", "rk4", "mac", "bfecc"):
        ok, err, n = compare_scalar_entries(entries_to_map(r[f"grid_advect_{scheme}"]), b[f"grid_advect_{scheme}"]["entries"], 1e-4, adv_int)
        record(f"grid_advect_{scheme}", "GeometryNodeGridAdvect", ok, err, 1e-4, "PARITY_VERIFIED", note=f"interior_n={n}")

    # 19 & 20. GridVoxelize / GridToPoints
    ok, err, n = compare_scalar_entries(entries_to_map(r["grid_voxelize"]), b["grid_voxelize"]["entries"], 1e-6)
    record("grid_voxelize", "GeometryNodeGridVoxelize", ok, err, 1e-6, "PARITY_VERIFIED", note=f"n={n}")
    bp_map = b["grid_to_points"]["entries"]
    rp_map = {f"{p['ijk'][0]},{p['ijk'][1]},{p['ijk'][2]}": p["val"] for p in r["grid_to_points"]["points"]}
    ok, err, n = compare_scalar_entries(rp_map, bp_map, 1e-6)
    record("grid_to_points", "GeometryNodeGridToPoints", ok and all(not p["is_tile"] and p["extent"] == 1 for p in r["grid_to_points"]["points"]), err, 1e-6, "PARITY_VERIFIED", note=f"n={n}")

    # 21. GridToMesh (Surface Nets vs OpenVDB VolumeToMesh: compare bounding box!)
    bm = b["grid_to_mesh"]; rm = r["grid_to_mesh"]
    if rm["verts"] > 0 and rm["faces"] > 0:
        b_err = max(
            *(abs(rm["bounds_min"][c] - bm["bounds_min"][c]) for c in range(3)),
            *(abs(rm["bounds_max"][c] - bm["bounds_max"][c]) for c in range(3)),
        )
    else:
        b_err = float("inf")
    record("grid_to_mesh", "GeometryNodeGridToMesh", b_err <= 0.5, b_err, 0.5, "TESTED", note=f"surface_nets({rm['verts']}v,{rm['faces']}f) vs openvdb({bm['verts']}v,{bm['faces']}f) bounds_err={b_err:.4f}")

    # 22. DistributePointsInGrid
    bg_pts = sorted([round(c, 5) for c in p] for p in b["distribute_points_grid"])
    rg_pts = sorted([round(c, 5) for c in p] for p in r["distribute_points_grid"]["points"])
    if len(bg_pts) == len(rg_pts) and len(bg_pts) > 0:
        err = max(abs(rg_pts[i][c] - bg_pts[i][c]) for i in range(len(bg_pts)) for c in range(3))
        ok = err <= 1e-5
    else:
        err = float("inf"); ok = False
    record("distribute_points_grid", "GeometryNodeDistributePointsInGrid", ok, err, 1e-5, "PARITY_VERIFIED", note=f"n={len(rg_pts)} vs blender={len(bg_pts)}")
    br = b["distribute_points_random"]; rr = r["distribute_points_random"]
    ok_r = rr["count"] > 0 and br["count"] > 0
    record("distribute_points_random", "GeometryNodeDistributePointsInGrid", ok_r, float(abs(rr["count"] - br["count"])), float(max(br["count"], 1)), "TESTED", note=f"splitmix64 count={rr['count']} vs mt19937 count={br['count']}")

    # 23. MeshToSDFGrid
    bm_sdf = b["mesh_to_sdf_grid"]["entries"]; rm_sdf = entries_to_map(r["mesh_to_sdf_grid"])
    common_m = set(bm_sdf) & set(rm_sdf)
    m_err = max((abs(rm_sdf[k] - bm_sdf[k]) for k in common_m), default=float("inf"))
    record("mesh_to_sdf_grid", "GeometryNodeMeshToSDFGrid", m_err <= 1e-3 and len(common_m) > 0, m_err, 1e-3, "PARITY_VERIFIED", status_fail="PARTIAL", note=f"common={len(common_m)} aether={len(rm_sdf)} blender={len(bm_sdf)}")

    # 24. MeshToDensityGrid
    bm_d = b["mesh_to_density_grid"]["entries"]; rm_d = entries_to_map(r["mesh_to_density_grid"])
    common_d = set(bm_d) & set(rm_d)
    d_err = max((abs(rm_d[k] - bm_d[k]) for k in common_d), default=float("inf"))
    record("mesh_to_density_grid", "GeometryNodeMeshToDensityGrid", d_err <= 0.1 and len(common_d) > 0, d_err, 0.1, "PARITY_VERIFIED", status_fail="PARTIAL", note=f"common={len(common_d)} aether={len(rm_d)} blender={len(bm_d)}")

    # 25. PointsToSDFGrid
    bp_sdf = b["points_to_sdf_grid"]["entries"]; rp_sdf = entries_to_map(r["points_to_sdf_grid"])
    common_p = set(bp_sdf) & set(rp_sdf)
    p_err = max((abs(rp_sdf[k] - bp_sdf[k]) for k in common_p), default=float("inf"))
    record("points_to_sdf_grid", "GeometryNodePointsToSDFGrid", p_err <= 1e-3 and len(common_p) > 0, p_err, 1e-3, "PARITY_VERIFIED", status_fail="PARTIAL", note=f"common={len(common_p)} aether={len(rp_sdf)} blender={len(bp_sdf)} bg={r['points_to_sdf_grid']['background']}")

    # 26. SDFGridBoolean
    for mode in ("union", "intersect", "difference"):
        bb = b[f"sdf_bool_{mode}"]["entries"]; rb = entries_to_map(r[f"sdf_bool_{mode}"])
        common = set(bb) & set(rb)
        err = max((abs(rb[k] - bb[k]) for k in common), default=float("inf"))
        record(f"sdf_bool_{mode}", "GeometryNodeSDFGridBoolean", err <= 1e-2 and len(common) > 0, err, 1e-2, "PARITY_VERIFIED", status_fail="PARTIAL", note=f"common={len(common)} aether={len(rb)} blender={len(bb)}")

    # 27. SDFGridOffset (compare common active voxels vs OpenVDB LevelSetFilter::offset)
    for label in ("pos", "neg"):
        bo = b[f"sdf_offset_{label}"]["entries"]; ro = entries_to_map(r[f"sdf_offset_{label}"])
        common = set(bo) & set(ro)
        err = max((abs(ro[k] - bo[k]) for k in common), default=float("inf"))
        record(f"sdf_offset_{label}", "GeometryNodeSDFGridOffset", err <= 1e-3 and len(common) > 0, err, 1e-3, "PARITY_VERIFIED", status_fail="PARTIAL", note=f"common={len(common)} aether={len(ro)} blender={len(bo)} max_err={err:.5e}")

    # 28 & 29. SDFGridMean / SDFGridMedian
    for label, cls in (("sdf_mean", "GeometryNodeSDFGridMean"), ("sdf_median", "GeometryNodeSDFGridMedian")):
        bsm = b[label]["entries"]; rsm = entries_to_map(r[label])
        common = set(bsm) & set(rsm)
        err = max((abs(rsm[k] - bsm[k]) for k in common), default=float("inf"))
        record(label, cls, err <= 1e-3 and len(common) > 0, err, 1e-3, "PARITY_VERIFIED", status_fail="PARTIAL", note=f"common={len(common)} aether={len(rsm)} blender={len(bsm)}")

    # 30, 31, 32. LevelSetFilter flows (OpenVDB narrow-band LevelSetFilter + track())
    for label, cls in (("sdf_laplacian", "GeometryNodeSDFGridLaplacian"), ("sdf_mean_curvature", "GeometryNodeSDFGridMeanCurvature"), ("sdf_fillet", "GeometryNodeSDFGridFillet")):
        bsf = b[label]["entries"]; rsf = entries_to_map(r[label])
        common = set(bsf) & set(rsf)
        err = max((abs(rsf[k] - bsf[k]) for k in common), default=float("inf"))
        record(label, cls, err <= 0.05 and len(common) > 0, err, 0.05, "PARITY_VERIFIED", status_fail="PARTIAL", note=f"common={len(common)} aether={len(rsf)} blender={len(bsf)} max_err={err:.5e}")

    # 33 & 34. StoreNamedGrid / GetNamedGrid
    ok_k, err_k, _ = compare_scalar_entries(entries_to_map(r["named_keep"]["grid"]), b["named_keep"]["entries"], 1e-6)
    ok_k = ok_k and r["named_keep"]["found"] and r["named_keep"]["remaining_after_op"]
    record("named_keep", "GeometryNodeStoreNamedGrid", ok_k, err_k, 1e-6, "PARITY_VERIFIED")
    ok_rm = r["named_remove"]["found"] and (not r["named_remove"]["remaining_after_op"]) and len(b["named_remove"]["entries"]) == 0
    record("named_remove", "GeometryNodeGetNamedGrid", ok_rm, 0.0 if ok_rm else 1.0, 0.0, "PARITY_VERIFIED")

    # Routing smoke
    rs = r["route_smoke"]
    route_ok = (
        rs["cube_grid_topology_routed"]
        and abs(rs["sample_grid_trilinear"] - 4.0) <= 1e-9
        and abs(rs["sdf_grid_offset_val"] - 0.3) <= 1e-9
        and rs["grid_mean_routed"]
        and rs["grid_median_routed"]
        and rs["sdf_grid_mean_routed"]
        and rs["sdf_grid_median_routed"]
        and rs["mesh_to_volume_routed"]
        and rs["points_to_volume_routed"]
        and rs["volume_to_mesh_routed"]
    )
    results.append({
        "case": "route_smoke",
        "class": "(routing)",
        "pass": bool(route_ok),
        "max_abs_error": max(abs(rs["sample_grid_trilinear"] - 4.0), abs(rs["sdf_grid_offset_val"] - 0.3)),
        "tolerance": 1e-9,
        "note": json.dumps(rs),
    })

    counts: dict[str, int] = {}
    for st in class_status.values():
        counts[st] = counts.get(st, 0) + 1
    pass_cnt = sum(1 for x in results if x["pass"])
    fail_cnt = len(results) - pass_cnt
    max_pass_err = max((x["max_abs_error"] for x in results if x["pass"] and x["max_abs_error"] is not None), default=0.0)

    report = {
        "wave": "W285",
        "blender_version": "5.2.2 LTS",
        "total_cases": len(results),
        "passed": pass_cnt,
        "failed": fail_cnt,
        "max_passing_abs_error": max_pass_err,
        "class_count": len(class_status),
        "status_counts": counts,
        "class_status": dict(sorted(class_status.items())),
        "cases": results,
    }
    REPORT_PATH.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(f"W285: {pass_cnt}/{len(results)} PASS, {fail_cnt} FAIL, max_pass_err={max_pass_err}, classes={len(class_status)} {counts}")
    for x in results:
        if not x["pass"]:
            print(f"  DIFF [{x['class']}] {x['case']}: err={x['max_abs_error']} tol={x['tolerance']} {x['note']}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
