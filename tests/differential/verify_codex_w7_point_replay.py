"""Real full-width PointDataGrid + velocity archive replay through Mantaflow."""
import os,sys,subprocess,tempfile,shutil,gzip,json,hashlib,struct
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2];BLENDER=os.getenv("AETHER_BLENDER",r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe");TARGET=ROOT/"target/codex_w2_volumes"
LIQUID="import bpy,sys,json,os,gzip,struct\nfrom pathlib import Path\nassert bpy.app.build_hash==b'd13f752e3b9c'\nd=Path(sys.argv[-1])\nbpy.ops.wm.read_factory_settings(use_empty=True)\ns=bpy.context.scene\ns.render.fps=24;s.frame_start=1;s.frame_end=6\ndef box(name,loc,dimensions):\n    bpy.ops.mesh.primitive_cube_add(size=1,location=loc)\n    ob=bpy.context.object;ob.name=name;ob.dimensions=dimensions\n    bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)\n    return ob\ndomain=box('Domain',(1.5,1.5,1.5),(3.,3.,3.))\nmod=domain.modifiers.new('Fluid','FLUID');mod.fluid_type='DOMAIN';s.frame_set(1)\nst=mod.domain_settings;st.domain_type='LIQUID';st.resolution_max=16;st.cache_frame_start=1;st.cache_frame_end=6;st.cache_type='MODULAR';st.cache_data_format='OPENVDB';st.openvdb_cache_compress_type='NONE';st.openvdb_data_depth='32';st.cache_directory='//liquid_cache'\nst.use_mesh=True\nif hasattr(st,'use_flip_particles'):st.use_flip_particles=True\nsource=box('Liquid',(1.5,1.5,1.9),(0.85,0.85,0.85));mf=source.modifiers.new('Source','FLUID');mf.fluid_type='FLOW';s.frame_set(1)\nfs=mf.flow_settings;fs.flow_type='LIQUID';fs.flow_behavior='GEOMETRY';fs.surface_distance=0.\nbpy.ops.object.select_all(action='DESELECT');domain.select_set(True);bpy.context.view_layer.objects.active=domain;s.frame_set(1)\nprint(\"liquid settings\",st.resolution_max,st.cache_data_format,st.flip_ratio,flush=True)\nbpy.ops.wm.save_as_mainfile(filepath=str(d/'scene.blend'));print(\"bake\",bpy.ops.fluid.bake_data(),flush=True);bpy.ops.wm.save_as_mainfile(filepath=str(d/'scene.blend'))\nprint(\"files\",[(str(p.relative_to(d)),p.stat().st_size) for p in (d/'liquid_cache').rglob('*') if p.is_file()],flush=True)\n"
REPLAY="import bpy,sys\nfrom pathlib import Path\nassert bpy.app.build_hash==b'd13f752e3b9c'\nd=Path(sys.argv[-1]);bpy.ops.wm.open_mainfile(filepath=str(d/'scene.blend'))\ndomain=bpy.data.objects['Domain'];bpy.ops.object.select_all(action='DESELECT');domain.select_set(True);bpy.context.view_layer.objects.active=domain\nst=domain.modifiers.get('Fluid').domain_settings;print(\"cache\",st.cache_directory,st.has_cache_baked_data,st.use_mesh,flush=True)\nprint(\"mesh bake\",bpy.ops.fluid.bake_mesh(),flush=True)\nprint(\"mesh files\",[(x.name,x.stat().st_size) for x in (d/'liquid_cache'/'mesh').glob('*')],flush=True)\n"
SDK="\nimport bpy,sys,openvdb as v,json\nfrom pathlib import Path\nassert bpy.app.build_hash==b'd13f752e3b9c'\nd=Path(sys.argv[-1]);out={}\nfor f in range(1,7):\n p=d/'liquid_cache/data'/f'fluid_data_{f:04}.vdb';gs,_=v.readAll(str(p));g=next(g for g in gs if g.name=='particles');vel=next(g for g in gs if g.name=='velocity')\n coords=[[list(a.min),a.value] for a in g.citerOnValues()]\n out[str(f)]={\"leaf_count\":g.leafCount(),\"active\":sorted(coords),\"active_count\":g.activeVoxelCount(),\"metadata\":{k:g.metadata[k] for k in [\"file_base_resolution\",\"file_voxel_size\"]},\"velocity_metadata\":{k:vel.metadata[k] for k in [\"file_base_resolution\",\"file_voxel_size\"]},\"half\":bool(g.saveFloatAsHalf),\"transform\":[list(g.transform.indexToWorld(p)) for p in [(0,0,0),(1,0,0),(0,1,0),(0,0,1)]]}\n(d/\"sdk.json\").write_text(json.dumps(out))\n"
def blender(d,code,name):
    p=d/(name+".py");p.write_text(code)
    subprocess.run([BLENDER,"--background","--factory-startup","--threads","2","--python-exit-code","1","--python",str(p),"--",str(d)],check=True,timeout=120,cwd=ROOT)
def bobj(b):
    pos=0
    def n():
        nonlocal pos
        v=struct.unpack_from("<I",b,pos)[0];pos+=4;assert v>0 and v<=1000000;return v
    def array(fmt,count):
        nonlocal pos
        size=struct.calcsize(fmt)*count;assert pos+size<=len(b);r=list(struct.iter_unpack(fmt,b[pos:pos+size]));pos+=size;return r
    v=array("<3f",n());normals=array("<3f",n());tri=array("<3i",n());assert pos==len(b)
    return v,normals,tri

def main():
    if "--no-build" not in sys.argv:subprocess.run(["cargo","build","--offline","--jobs","2","-p","aether_io","--target-dir",str(TARGET),"--example","codex_w7_point_replay"],cwd=ROOT,check=True)
    with tempfile.TemporaryDirectory(prefix="codex_w7_pointreplay_",dir=ROOT/"tests") as tmp:
        d=Path(tmp);original=d/"original";original.mkdir();blender(original,LIQUID,"source_liquid")
        subprocess.run([str(TARGET/"debug/examples/codex_w7_point_replay.exe"),str(d)],check=True,timeout=120)
        clone=d/"transcoded";shutil.copytree(original,clone)
        modified=0
        for p in (d/"native").glob("fluid_data_*.vdb"):
            dest=clone/"liquid_cache/data"/p.name;assert dest.resolve().is_relative_to(clone.resolve()) and dest.is_file();assert p.read_bytes()!=dest.read_bytes()
            shutil.copyfile(p,dest);modified+=1
        assert modified==6
        # Fresh separate cache copy for a negative control; untouched original/positive.
        neg=d/"negative";shutil.copytree(original,neg)
        shutil.copyfile(d/"native/fluid_data_0001.vdb",neg/"liquid_cache/data/fluid_data_0003.vdb")
        blender(original,SDK,"sdk");blender(clone,SDK,"sdk")
        a,b=[json.loads((x/"sdk.json").read_text()) for x in [original,clone]]
        blender(original,REPLAY,"mesh");blender(clone,REPLAY,"mesh")
        cases=[]
        for f in range(1,7):
            cases.append(dict(id=f"sdk_point_data_{f}",status="EXACT_MATCH" if a[str(f)]==b[str(f)] else "FAILED",source=a[str(f)],native=b[str(f)]))
            fn=f"liquid_cache/mesh/fluid_mesh_{f:04}.bobj.gz";raw=[gzip.decompress((x/fn).read_bytes()) for x in [original,clone]];p,q=[bobj(x) for x in raw]
            cases.append(dict(id=f"mesh_replay_{f}",status="EXACT_MATCH" if raw[0]==raw[1] else "FAILED",vertices=[len(p[0]),len(q[0])],triangles=[len(p[2]),len(q[2])],sha256_source=hashlib.sha256(raw[0]).hexdigest(),sha256_native=hashlib.sha256(raw[1]).hexdigest()))
        # Negative control: copy a valid but different native frame into frame3.
        # This verifies Blender actually consumed disk data instead of a fallback.
        blender(neg,REPLAY,"mesh_negative")
        fn="liquid_cache/mesh/fluid_mesh_0003.bobj.gz"
        a=gzip.decompress((original/fn).read_bytes());b=gzip.decompress((neg/fn).read_bytes())
        cases.append(dict(id="disk_cache_negative_control",status="EXACT_MATCH" if a!=b else "FAILED",source_sha256=hashlib.sha256(a).hexdigest(),different_native_frame_sha256=hashlib.sha256(b).hexdigest(),consumption_proved=(a!=b)))
        report=dict(reference="Blender 5.2.2 d13f752e3b9c actual OpenVDB + Mantaflow mesh replay",reencoded_vdb_frames=modified,cases=cases,matched_source_payload_cases=sum(c["status"]=="EXACT_MATCH" and c["id"]!="disk_cache_negative_control" for c in cases),consumption_control_passed=cases[-1]["consumption_proved"],passed=sum(c["status"]=="EXACT_MATCH" for c in cases),failed=sum(c["status"]=="FAILED" for c in cases))
        (ROOT/"mapping/codex_w7_point_replay_report.json").write_text(json.dumps(report,indent=2));print({k:v for k,v in report.items() if k!="cases"});print([{"id":c["id"],"status":c["status"]} for c in cases]);return int(report["failed"]!=0)
if __name__=="__main__":sys.exit(main())
