"""Wave 280 verifier for aether_volumes (analytic PDE invariants + live Blender 5.2.2 LTS OpenVDB GN)."""
import json
import math
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
TARGET_DIR = ROOT / "target" / "sub_io_dna"
REPORT = ROOT / "mapping" / "w280_volumes_parity_report.json"

BLENDER_VOL_SCRIPT = r'''
import bpy, bmesh, json, sys
argv = sys.argv[sys.argv.index("--") + 1:]
payload = json.loads(argv[0])

bpy.ops.wm.read_factory_settings(use_empty=True)

def signed_vol_and_bounds(obj):
    dg = bpy.context.evaluated_depsgraph_get()
    eo = obj.evaluated_get(dg)
    me = eo.to_mesh()
    bm = bmesh.new()
    bm.from_mesh(me)
    vol = bm.calc_volume(signed=True)
    xs = [v.co.x for v in me.vertices]
    ys = [v.co.y for v in me.vertices]
    zs = [v.co.z for v in me.vertices]
    bmin = [min(xs), min(ys), min(zs)] if xs else [0,0,0]
    bmax = [max(xs), max(ys), max(zs)] if xs else [0,0,0]
    bm.free()
    nv = len(me.vertices)
    eo.to_mesh_clear()
    return float(vol), bmin, bmax, nv

# 1. Sphere MeshToVolume -> VolumeToMesh at voxel_size = 0.15
bpy.ops.mesh.primitive_uv_sphere_add(segments=32, ring_count=16, radius=1.0)
so = bpy.context.active_object
mod = so.modifiers.new("M2V", "NODES")
nt = bpy.data.node_groups.new("VolSphere", "GeometryNodeTree")
nt.interface.new_socket("Geometry", in_out="INPUT", socket_type="NodeSocketGeometry")
nt.interface.new_socket("Geometry", in_out="OUTPUT", socket_type="NodeSocketGeometry")
gi = nt.nodes.new("NodeGroupInput")
go = nt.nodes.new("NodeGroupOutput")
m2v = nt.nodes.new("GeometryNodeMeshToVolume")
if "Resolution Mode" in m2v.inputs:
    m2v.inputs["Resolution Mode"].default_value = "Size"
m2v.inputs["Voxel Size"].default_value = 0.15
if "Interior Band Width" in m2v.inputs:
    m2v.inputs["Interior Band Width"].default_value = 0.15
v2m = nt.nodes.new("GeometryNodeVolumeToMesh")
if "Resolution Mode" in v2m.inputs:
    v2m.inputs["Resolution Mode"].default_value = "Grid"
nt.links.new(gi.outputs[0], m2v.inputs["Mesh"])
nt.links.new(m2v.outputs["Volume"], v2m.inputs["Volume"])
nt.links.new(v2m.outputs["Mesh"], go.inputs[0])
mod.node_group = nt
sp_vol, sp_min, sp_max, sp_verts = signed_vol_and_bounds(so)

# 2. 6-point cluster PointsToVolume -> VolumeToMesh at voxel_size = 0.25, radius = 0.45
pme = bpy.data.meshes.new("ClusterPts")
pme.from_pydata(payload["cluster_pts"], [], [])
po = bpy.data.objects.new("ClusterObj", pme)
bpy.context.scene.collection.objects.link(po)
pmod = po.modifiers.new("P2V", "NODES")
pnt = bpy.data.node_groups.new("VolCluster", "GeometryNodeTree")
pnt.interface.new_socket("Geometry", in_out="INPUT", socket_type="NodeSocketGeometry")
pnt.interface.new_socket("Geometry", in_out="OUTPUT", socket_type="NodeSocketGeometry")
pgi = pnt.nodes.new("NodeGroupInput")
pgo = pnt.nodes.new("NodeGroupOutput")
p2v = pnt.nodes.new("GeometryNodePointsToVolume")
if "Resolution Mode" in p2v.inputs:
    p2v.inputs["Resolution Mode"].default_value = "Size"
p2v.inputs["Voxel Size"].default_value = 0.25
p2v.inputs["Radius"].default_value = payload["cluster_radius"]
pv2m = pnt.nodes.new("GeometryNodeVolumeToMesh")
if "Resolution Mode" in pv2m.inputs:
    pv2m.inputs["Resolution Mode"].default_value = "Grid"
pnt.links.new(pgi.outputs[0], p2v.inputs["Points"])
pnt.links.new(p2v.outputs["Volume"], pv2m.inputs["Volume"])
pnt.links.new(pv2m.outputs["Mesh"], pgo.inputs[0])
pmod.node_group = pnt
cl_vol, cl_min, cl_max, cl_verts = signed_vol_and_bounds(po)

print("BLENDER_JSON:" + json.dumps({
    "blender_version": bpy.app.version_string,
    "build_hash": bpy.app.build_hash.decode(),
    "sphere": {"vol": sp_vol, "min": sp_min, "max": sp_max, "verts": sp_verts},
    "cluster": {"vol": cl_vol, "min": cl_min, "max": cl_max, "verts": cl_verts},
}))
'''


def run():
    tmp_dir = tempfile.mkdtemp(prefix="w280_vol_", dir=str(ROOT / "tests"))
    try:
        env = os.environ.copy()
        env["PYTHONUTF8"] = "1"
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        env["CARGO_NET_OFFLINE"] = "true"
        env["TMP"] = str(ROOT / "tests")
        env["TEMP"] = str(ROOT / "tests")
        reg = ROOT / "target" / "cargo-home" / "registry"
        if reg.exists():
            env["CARGO_HOME"] = str(ROOT / "target" / "cargo-home")
        r = subprocess.run(
            ["cargo", "run", "--offline", "--target-dir", str(TARGET_DIR),
             "-p", "aether_volumes", "--example", "w280_volumes", "--quiet"],
            cwd=ROOT, env=env, capture_output=True, text=True, check=False,
        )
        if r.returncode != 0:
            print(r.stdout, r.stderr, file=sys.stderr)
            sys.exit(r.returncode)
        ae = json.loads(r.stdout.strip().splitlines()[-1])

        script_path = Path(tmp_dir) / "vol_ref.py"
        script_path.write_text(BLENDER_VOL_SCRIPT, encoding="utf-8")
        payload = json.dumps({
            "cluster_pts": ae["surface_nets"]["cluster_pts"],
            "cluster_radius": ae["surface_nets"]["cluster_radius"],
        })
        bl = subprocess.run(
            [str(BLENDER), "--background", "--factory-startup", "--python-exit-code", "1",
             "--python", str(script_path), "--", payload],
            cwd=ROOT, env=env, capture_output=True, text=True, check=False,
        )
        line = next((l for l in bl.stdout.splitlines() if l.startswith("BLENDER_JSON:")), None)
        if bl.returncode != 0 or line is None or "Error: script failed" in bl.stderr:
            print(bl.stdout, bl.stderr, file=sys.stderr)
            sys.exit(1)
        ref = json.loads(line[len("BLENDER_JSON:"):])

        checks = []

        def check(cid, kind, ok, max_err=0.0, detail=None):
            checks.append({
                "id": cid,
                "kind": kind,
                "status": "PASS" if ok else "FAIL",
                "max_abs_error": float(max_err),
                "detail": detail or {},
            })

        # Analytic PDE & conservation invariants (NOT claimed as Mantaflow bitwise parity!)
        mac = ae["mac"]
        check("mac.open_divergence_free", "analytic_invariant",
              mac["open_div_after"] < 1e-9 and mac["open_div_after"] < mac["open_div_before"] * 1e-9,
              mac["open_div_after"], mac)
        check("mac.closed_gauge_divergence_free", "analytic_invariant",
              mac["closed_div_after"] < 1e-9 and mac["closed_wall_leak"] == 0.0,
              mac["closed_div_after"], mac)
        check("mac.obstacle_divergence_free", "analytic_invariant",
              mac["obstacle_div_after"] < 1e-9,
              mac["obstacle_div_after"], mac)

        gas = ae["gas"]
        check("gas.mass_conservation_with_obstacle", "analytic_invariant",
              gas["mass_abs_err"] < 1e-12,
              gas["mass_abs_err"], {"before": gas["mass_before"], "after": gas["mass_after"]})
        check("gas.buoyancy_positivity_no_solid_leak", "analytic_invariant",
              gas["com_z_after"] > gas["com_z_before"] + 0.1 and gas["min_scalar"] >= 0.0
              and gas["solid_leak"] == 0.0 and gas["max_div_after"] < 1e-8,
              gas["max_div_after"], gas)
        check("gas.reaction_kinetics_exact", "analytic_invariant",
              gas["reaction_burned_err"] < 1e-12 and gas["reaction_smoke_err"] < 1e-12,
              max(gas["reaction_burned_err"], gas["reaction_smoke_err"]))
        check("gas.cfl_transactional_guard", "analytic_invariant",
              gas["cfl_transactional_rejected"] is True, 0.0)

        liq = ae["liquid"]
        check("liquid.reseed_determinism", "analytic_invariant",
              liq["reseed_deterministic"] is True and liq["reseed_after"] == 4, 0.0, liq)
        check("liquid.marker_sdf_exact_sphere", "analytic_invariant",
              liq["marker_sdf_max_err"] < 1e-6, liq["marker_sdf_max_err"])
        check("liquid.flip_bounds_and_divergence", "analytic_invariant",
              liq["flip_in_bounds"] is True and liq["flip_particles_after"] == 8 and liq["flip_max_div"] < 1e-7,
              liq["flip_max_div"], liq)

        # Analytic sphere convergence vs actual input UV-sphere mesh volume (4.1219) — verifies O(h^2) convergence
        sn = ae["surface_nets"]
        coarse_err = abs(sn["coarse_vol"] - sn["input_mesh_vol"])
        fine_err = abs(sn["fine_vol"] - sn["input_mesh_vol"])
        check("liquid.surface_nets_sphere_convergence", "analytic_invariant",
              fine_err < coarse_err * 0.35 and fine_err < 0.12, fine_err,
              {"analytic_sphere": sn["analytic_sphere_vol"], "input_mesh_vol": sn["input_mesh_vol"], "coarse": sn["coarse_vol"], "fine": sn["fine_vol"], "ratio": fine_err / max(coarse_err, 1e-9)})

        # Live Blender 5.2.2 LTS OpenVDB Geometry Nodes differential comparison (1-voxel band width)
        bl_sp = ref["sphere"]
        sp_vol_rel = abs(sn["fine_vol"] - bl_sp["vol"]) / max(bl_sp["vol"], 1e-6)
        sp_bmin_err = max(abs(a - b) for a, b in zip(sn["fine_min"], bl_sp["min"]))
        sp_bmax_err = max(abs(a - b) for a, b in zip(sn["fine_max"], bl_sp["max"]))
        sp_bbox_err = max(sp_bmin_err, sp_bmax_err)
        check("openvdb.sphere_mesh_to_volume_to_mesh", "live_blender_openvdb",
              sp_vol_rel < 0.05 and sp_bbox_err < 0.15, sp_bbox_err,
              {"aether_vol": sn["fine_vol"], "blender_vol": bl_sp["vol"], "rel_vol_err": sp_vol_rel, "bbox_err": sp_bbox_err})

        bl_cl = ref["cluster"]
        cl_vol_rel = abs(sn["cluster_vol"] - bl_cl["vol"]) / max(bl_cl["vol"], 1e-6)
        cl_bbox_err = max(
            max(abs(a - b) for a, b in zip(sn["cluster_min"], bl_cl["min"])),
            max(abs(a - b) for a, b in zip(sn["cluster_max"], bl_cl["max"])),
        )
        check("openvdb.cluster_points_to_volume_to_mesh", "live_blender_openvdb",
              cl_vol_rel < 0.12 and cl_bbox_err < 0.25, cl_bbox_err,
              {"aether_vol": sn["cluster_vol"], "blender_vol": bl_cl["vol"], "rel_vol_err": cl_vol_rel, "bbox_err": cl_bbox_err})

        passed = sum(1 for c in checks if c["status"] == "PASS")
        failed = len(checks) - passed
        report = {
            "wave": "W280",
            "suite": "volumes_analytic_and_openvdb_gn",
            "blender_version": ref["blender_version"],
            "build_hash": ref["build_hash"],
            "note": "Mantaflow C++ solver internals are not compared bitwise; live Blender checks use OpenVDB Geometry Nodes (MeshToVolume/PointsToVolume/VolumeToMesh), while MAC/gas/FLIP dynamics are verified against analytic PDE/conservation invariants.",
            "passed": passed,
            "failed": failed,
            "total": len(checks),
            "max_abs_error": max((c["max_abs_error"] for c in checks if math.isfinite(c["max_abs_error"])), default=0.0),
            "checks": checks,
        }
        REPORT.write_text(json.dumps(report, indent=2), encoding="utf-8")
        print(f"W280 volumes parity: {passed}/{len(checks)} PASS, failed={failed}, max_abs_error={report['max_abs_error']:.3e}")
        for c in checks:
            if c["status"] != "PASS":
                print(f"  FAIL {c['id']}: err={c['max_abs_error']} {c['detail']}")
        sys.exit(0 if failed == 0 else 1)
    finally:
        shutil.rmtree(tmp_dir, ignore_errors=True)


if __name__ == "__main__":
    run()
