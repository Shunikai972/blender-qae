"""Real Mantaflow PointDataGrid multi-pass reader differential, typed attrs.
Independent actual Blender/OpenVDB SDK active voxel offsets and transforms,
paired real UNI PB02/PD01 bake positions/flags/velocities, bijective matching.
No external package or DLL in production or reference runner.
"""
import os,sys,subprocess,tempfile,json,math,gzip,struct
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
BLENDER=os.getenv("AETHER_BLENDER",r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
TARGET=ROOT/"target/codex_w2_volumes"
SRC="import bpy,sys,json,os,gzip,struct\nfrom pathlib import Path\nassert bpy.app.build_hash==b'd13f752e3b9c'\nd=Path(sys.argv[-1])\nbpy.ops.wm.read_factory_settings(use_empty=True)\ns=bpy.context.scene\ns.render.fps=24;s.frame_start=1;s.frame_end=2\ndef box(name,loc,dimensions):\n    bpy.ops.mesh.primitive_cube_add(size=1,location=loc)\n    ob=bpy.context.object;ob.name=name;ob.dimensions=dimensions\n    bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)\n    return ob\ndomain=box('Domain',(1.5,1.5,1.5),(3.,3.,3.))\nmod=domain.modifiers.new('Fluid','FLUID');mod.fluid_type='DOMAIN';s.frame_set(1)\nst=mod.domain_settings;st.domain_type='LIQUID';st.openvdb_cache_compress_type=sys.argv[-3];st.openvdb_data_depth=sys.argv[-2];st.resolution_max=16;st.cache_frame_start=1;st.cache_frame_end=2;st.cache_type='MODULAR';st.cache_data_format=sys.argv[-4];st.cache_directory=str(d/'liquid_cache')\nst.use_mesh=False\nif hasattr(st,'use_flip_particles'):st.use_flip_particles=True\nsource=box('Liquid',(1.5,1.5,1.9),(0.85,0.85,0.85));mf=source.modifiers.new('Source','FLUID');mf.fluid_type='FLOW';s.frame_set(1)\nfs=mf.flow_settings;fs.flow_type='LIQUID';fs.flow_behavior='GEOMETRY';fs.surface_distance=0.\nbpy.ops.object.select_all(action='DESELECT');domain.select_set(True);bpy.context.view_layer.objects.active=domain;s.frame_set(1)\nprint(\"liquid settings\",st.resolution_max,st.cache_data_format,st.flip_ratio,flush=True)\nprint(\"bake\",bpy.ops.fluid.bake_data(),flush=True)\nprint(\"files\",[(str(p.relative_to(d)),p.stat().st_size) for p in (d/'liquid_cache').rglob('*') if p.is_file()],flush=True)\n\n\nif st.cache_data_format=='OPENVDB':\n import openvdb as v\n out={}\n for f in [1,2]:\n  gs,_=v.readAll(str(d/\"liquid_cache/data\"/f\"fluid_data_{f:04}.vdb\"))\n  g=next(g for g in gs if g.name=='particles')\n  a=[]\n  for x in g.citerOnValues():\n   assert x.active and x.depth==3 and x.min==x.max and x.count==1\n   a.append([list(x.min),x.value])\n  transform=[list(g.transform.indexToWorld(p)) for p in [(0,0,0),(1,0,0),(0,1,0),(0,0,1)]]\n  out[str(f)]={\"active\":a,\"active_count\":g.activeVoxelCount(),\"leaves\":g.leafCount(),\"transform\":transform,\"half_tag\":bool(g.saveFloatAsHalf)}\n (d/\"sdk.json\").write_text(json.dumps(out))\n"
def bake(d,fmt,comp,depth):
    d.mkdir();p=d/"bake.py";p.write_text(SRC)
    subprocess.run([BLENDER,"--background","--factory-startup","--threads","2","--python-exit-code","1","--python",str(p),"--",fmt,comp,depth,str(d)],cwd=ROOT,check=True,timeout=120)
def uni(d,f):
    p=d/"liquid_cache/data"
    a=gzip.decompress((p/f"pp_{f:04}.uni").read_bytes());b=gzip.decompress((p/f"pVel_{f:04}.uni").read_bytes())
    assert a[:4]==b"PB02" and b[:4]==b"PD01"
    n=struct.unpack_from("<I",a,4)[0];assert struct.unpack_from("<I",b,4)[0]==n
    assert n>0 and n<=100000 and struct.unpack_from("<I",a,24)[0]==16 and struct.unpack_from("<I",b,24)[0]==12
    return [(x[:3],x[3],v) for x,v in zip(struct.iter_unpack("<3fi",a[-n*16:]),struct.iter_unpack("<3f",b[-n*12:]))]
def bijection(actual,reference,tol):
    if len(actual)!=len(reference):return None
    n=len(reference);cand=[]
    for p in actual:
        u=[(math.dist(p["position"],r[0]),j) for j,r in enumerate(reference)]
        cand.append([j for err,j in sorted(u) if err<=tol])
    # Deterministic maximum matching: every source and every decoded point used once.
    matches=[-1]*n
    def add(i,seen):
        for j in cand[i]:
            if j in seen:continue
            seen.add(j)
            if matches[j]==-1 or add(matches[j],seen):matches[j]=i;return True
        return False
    if not all(add(i,set()) for i in sorted(range(n),key=lambda i:(len(cand[i]),i))):return None
    out=[-1]*n
    for j,i in enumerate(matches):out[i]=j
    assert len(set(out))==n and min(out)>=0
    return out
def quantize_velocity(v,depth):
    if depth=="32":return v
    return tuple(struct.unpack("<e",struct.pack("<e",x))[0] for x in v)
def main():
    if "--no-build" not in sys.argv:subprocess.run(["cargo","build","--offline","--jobs","2","-p","aether_io","--target-dir",str(TARGET),"--example","codex_w6_point_data"],cwd=ROOT,check=True)
    with tempfile.TemporaryDirectory(prefix="codex_w6_points_",dir=ROOT/"tests") as tmp:
        d=Path(tmp);bake(d/"UNI","UNI","NONE","32")
        for mode in ["NONE","ZIP","BLOSC"]:
            for depth in ["32","16","8"]:bake(d/f"{mode}_{depth}","OPENVDB",mode,depth)
        subprocess.run([str(TARGET/"debug/examples/codex_w6_point_data.exe"),str(d)],check=True,timeout=120)
        native=json.loads((d/"native.json").read_text())
        ref={f:uni(d/"UNI",f) for f in [1,2]}
        assert any(math.dist(v,[0,0,0])>0.1 for _,_,v in ref[2]),"reference frame2 must actually move"
        cases=[]
        for mode in ["NONE","ZIP","BLOSC"]:
            for depth in ["32","16","8"]:
                sdk=json.loads((d/f"{mode}_{depth}"/"sdk.json").read_text())
                tol={"32":1.5e-6,"16":0.00025,"8":0.0069}[depth]
                for f in [1,2]:
                    id=f"{mode}_{depth}_{f}";n=native[id];a=sdk[str(f)]
                    compare=sorted(n["active"])==sorted(a["active"]) and a["active_count"]==len(a["active"]) and n["leaves"]==a["leaves"]
                    matrix=n["matrix"];transform=[matrix[3][:3]]+[[matrix[3][j]+matrix[k][j] for j in range(3)] for k in range(3)]
                    compare=compare and a["transform"]==transform and a["half_tag"]==n["half_tag"]
                    expected_cols={"P":("vec3s",{"32":"null","16":"trnc","8":"fxpt8"}[depth]),"U":("int32","null" if depth=="32" else "trnc"),"particles_velocity":("vec3s","null" if depth=="32" else "trnc")}
                    compare=compare and {c[0]:tuple(c[1:]) for c in n["columns"]}==expected_cols
                    cases.append(dict(id=id+"_sdk_sparse",status="EXACT_MATCH" if compare else "FAILED",active_voxels=[len(n["active"]),a["active_count"]],leaf_blocks=[n["leaves"],a["leaves"]],attribute_descriptors=n["columns"],matrix=matrix,sdk=a))
                    m=bijection(n["points"],ref[f],tol);flagerr=0;worst=velerr=unquantvel=worlderr=0.;ok=m is not None
                    if m is not None:
                        for i,j in enumerate(m):
                            p=n["points"][i];q,flag,vel=ref[f][j]
                            worst=max(worst,math.dist(p["position"],q))
                            velerr=max(velerr,math.dist(p["velocity"],quantize_velocity(vel,depth)))
                            unquantvel=max(unquantvel,math.dist(p["velocity"],vel))
                            expected_world=[matrix[3][j]+sum(q[k]*matrix[k][j] for k in range(3)) for j in range(3)]
                            worlderr=max(worlderr,math.dist(p["world"],expected_world))
                            flagerr+=p["flag"]!=flag
                        ok=worst<=tol and velerr==0 and flagerr==0 and len(m)==n["count"]==len(ref[f])
                    cases.append(dict(id=id+"_points",status="NUMERICAL_MATCH" if ok else "FAILED",count=[n["count"],len(ref[f])],bijective=m is not None,max_position_error_voxel=worst,max_world_error_m=worlderr,max_velocity_vs_codec_error=velerr,max_velocity_vs_unquantized_error=unquantvel,flag_mismatches=flagerr,position_tolerance_voxel=tol))
        report=dict(reference="Blender 5.2.2 d13f752e3b9c actual OpenVDB SDK + independent Mantaflow UNI bakes",cases=cases,passed=sum(c["status"]!="FAILED" for c in cases),failed=sum(c["status"]=="FAILED" for c in cases))
        (ROOT/"mapping/codex_w6_point_data_report.json").write_text(json.dumps(report,indent=2))
        print(json.dumps({k:v for k,v in report.items() if k!="cases"}));print([c for c in cases if c["status"]=="FAILED"])
        return int(report["failed"]!=0)
if __name__=="__main__":sys.exit(main())
