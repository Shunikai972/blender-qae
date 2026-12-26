"""Live Blender 5.2.2 differential for geometry, sparse grids and implicit cloth."""
import json
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
SCRIPT = r"""
import bmesh,json
import bpy
sc=bpy.context.scene
m=bpy.data.meshes.new("point")
m.from_pydata([(0,0,0)],[],[])
ob=bpy.data.objects.new("point",m)
sc.collection.objects.link(ob)
t=bpy.data.node_groups.new('t','GeometryNodeTree')
for io in ['INPUT','OUTPUT']: t.interface.new_socket(name="Geometry",in_out=io,socket_type='NodeSocketGeometry')
ob.modifiers.new("gn","NODES").node_group=t
node=t.nodes.new
link=t.links.new
geo=node("NodeGroupInput").outputs[0]
out=node("NodeGroupOutput")
sdf=node("GeometryNodePointsToSDFGrid")
link(geo,sdf.inputs[0])
sdf.inputs["Voxel Size"].default_value=0.25
grad=node('GeometryNodeGridGradient')
lap=node('GeometryNodeGridLaplacian')
link(sdf.outputs[0],grad.inputs[0])
link(sdf.outputs[0],lap.inputs[0])
for name,source in [('distance',sdf),('gradient',grad),('laplace',lap)]:
 sample=node("GeometryNodeSampleGridIndex")
 if name=='gradient': sample.data_type='VECTOR'
 link(source.outputs[0],sample.inputs[0])
 sample.inputs['X'].default_value=8
 store=node('GeometryNodeStoreNamedAttribute')
 if name=='gradient': store.data_type='FLOAT_VECTOR'
 link(geo,store.inputs[0])
 store.inputs['Name'].default_value=name
 link(sample.outputs[0],store.inputs['Value'])
 geo=store.outputs[0]
link(geo,out.inputs[0])
rows=[]
for f in range(1,4):
 sc.frame_set(f)
 sdf.inputs['Radius'].default_value=1.75+0.125*f
 ev=ob.evaluated_get(bpy.context.evaluated_depsgraph_get())
 a=ev.data.attributes
 rows.append([a['distance'].data[0].value,*a['gradient'].data[0].vector,a['laplace'].data[0].value])

bm=bmesh.new()
vs=[bm.verts.new(p) for p in [(0,0,0),(2,0,0),(0,1,0),(1,1,0),(2,1,0)]]
edges=[bm.edges.new((vs[i],vs[j])) for i,j in [(0,1),(2,3),(3,4),(0,2),(1,4)]]
bm.verts.index_update()
bmesh.ops.grid_fill(bm,edges=edges[:3],use_interp_simple=True)
rails=sorted(sorted(v.index for v in f.verts) for f in bm.faces)
bm.free()
def run_cube(pressure, pfactor, frames=6):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.mesh.primitive_cube_add(size=2.0)
    ob = bpy.context.active_object
    sc = bpy.context.scene
    sc.gravity = (0.0,0.0,-9.81 if pressure==0 else 0.0)
    sc.frame_start = 1; sc.frame_end = frames
    mod = ob.modifiers.new("Cloth", 'CLOTH')
    mod.settings.use_pressure = True
    mod.settings.uniform_pressure_force = pressure
    mod.settings.pressure_factor = pfactor
    mod.settings.mass = 1.0
    mod.settings.tension_stiffness = 15.0
    mod.settings.compression_stiffness = 15.0
    mod.settings.shear_stiffness = 15.0
    mod.settings.bending_stiffness = 0.5
    mod.settings.air_damping = 1.0
    mod.settings.quality = 5
    mod.point_cache.frame_start = 1; mod.point_cache.frame_end = frames
    out = []
    for f in range(1, frames + 1):
        sc.frame_set(f)
        deps = bpy.context.evaluated_depsgraph_get()
        ev = ob.evaluated_get(deps)
        me = ev.to_mesh()
        bm = bmesh.new(); bm.from_mesh(me)
        out.append(sum(v.co.z for v in bm.verts)/8 if pressure==0 else bm.calc_volume(signed=True))
        bm.free(); ev.to_mesh_clear()
    return out


print("CODEX_GEOM:"+json.dumps(dict(grid=rows, rails=rails, version=bpy.app.version_string,
      build=bpy.app.build_hash.decode(), physics=[run_cube(p,1.) for p in [0.,3.,-3.]])))
"""

def run():
    with tempfile.NamedTemporaryFile("w", dir=ROOT/"tests", prefix="codex_geom_", suffix=".py",
                                     delete=False, encoding="utf-8") as tmp:
        tmp.write(SCRIPT)
    try:
        log=subprocess.check_output([BLENDER,"--background","--factory-startup","--python-exit-code",
                                    "1","--python",tmp.name],cwd=ROOT,text=True)
    finally:
        Path(tmp.name).unlink(missing_ok=True)
    ref=json.loads(next(l.split(":",1)[1] for l in log.splitlines() if l.startswith("CODEX_GEOM:")))
    assert ref["build"]=="d13f752e3b9c" and ref["version"]=="5.2.2 LTS"
    print(ref,flush=True)
    def rust(crate,example):
        return json.loads(subprocess.check_output(["cargo","run","--offline","--quiet","-j","2",
                  "--target-dir","target/codex_geom_phys","-p","aether_"+crate,"--example","codex_"+example],
                  cwd=ROOT,text=True))
    checks=[]
    def compare(name,a,b,tol):
        err=max(abs(x-y) for x,y in zip(a,b,strict=True))
        checks.append(dict(name=name,rust=a,blender=b,error=err,tolerance=tol,status="PASS" if err<=tol else "FAIL"))
    for i,(a,b) in enumerate(zip(rust("volumes","grid"),ref["grid"],strict=True)):
        compare(f"SDF_gradient_laplacian_frame_{i+1}",a,b,1e-4)
    rails=rust("bmesh","rails")
    checks.append(dict(name="grid_fill_faces",rust=rails,blender=ref["rails"],error=int(rails!=ref["rails"]),
                       tolerance=0,status="PASS" if rails==ref["rails"] else "FAIL"))
    for name,a,b in zip(["free_fall_z","pressure_3_volume","pressure_minus3_volume"],
                         rust("physics","cg"),ref["physics"],strict=True):
        compare(name,a,b,1e-5)
    passed=sum(c["status"]=="PASS" for c in checks)
    report=dict(build=ref["build"],version=ref["version"],checks=checks,passed=passed,
                failed=len(checks)-passed,max_abs_error=max(c["error"] for c in checks))
    (ROOT/"mapping/codex_geom_phys_parity_report.json").write_text(json.dumps(report,indent=2),encoding="utf-8")
    print(report)
    return int(passed!=len(checks))

if __name__=="__main__":
    raise SystemExit(run())
