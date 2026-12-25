"""Real Blender Mantaflow mesh replay from independently transcoded UNI data files.

Copies ONLY test-generated caches; configurations and .blend remain original and unchanged.
"""
import os,sys,subprocess,tempfile,shutil,gzip,json,hashlib,struct,math
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2];BLENDER=os.getenv("AETHER_BLENDER",r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe");TARGET=ROOT/"target/codex_w2_volumes"
LIQUID="import bpy,sys,json,os,gzip,struct\nfrom pathlib import Path\nassert bpy.app.build_hash==b'd13f752e3b9c'\nd=Path(sys.argv[-1])\nbpy.ops.wm.read_factory_settings(use_empty=True)\ns=bpy.context.scene\ns.render.fps=24;s.frame_start=1;s.frame_end=6\ndef box(name,loc,dimensions):\n    bpy.ops.mesh.primitive_cube_add(size=1,location=loc)\n    ob=bpy.context.object;ob.name=name;ob.dimensions=dimensions\n    bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)\n    return ob\ndomain=box('Domain',(1.5,1.5,1.5),(3.,3.,3.))\nmod=domain.modifiers.new('Fluid','FLUID');mod.fluid_type='DOMAIN';s.frame_set(1)\nst=mod.domain_settings;st.domain_type='LIQUID';st.resolution_max=16;st.cache_frame_start=1;st.cache_frame_end=6;st.cache_type='MODULAR';st.cache_data_format='UNI';st.cache_directory='//liquid_cache'\nst.use_mesh=True\nif hasattr(st,'use_flip_particles'):st.use_flip_particles=True\nsource=box('Liquid',(1.5,1.5,1.9),(0.85,0.85,0.85));mf=source.modifiers.new('Source','FLUID');mf.fluid_type='FLOW';s.frame_set(1)\nfs=mf.flow_settings;fs.flow_type='LIQUID';fs.flow_behavior='GEOMETRY';fs.surface_distance=0.\nbpy.ops.object.select_all(action='DESELECT');domain.select_set(True);bpy.context.view_layer.objects.active=domain;s.frame_set(1)\nprint(\"liquid settings\",st.resolution_max,st.cache_data_format,st.flip_ratio,flush=True)\nbpy.ops.wm.save_as_mainfile(filepath=str(d/'scene.blend'));print(\"bake\",bpy.ops.fluid.bake_data(),flush=True);bpy.ops.wm.save_as_mainfile(filepath=str(d/'scene.blend'))\nprint(\"files\",[(str(p.relative_to(d)),p.stat().st_size) for p in (d/'liquid_cache').rglob('*') if p.is_file()],flush=True)\n"
GAS="import bpy,sys,json,os,gzip,struct\nfrom pathlib import Path\nassert bpy.app.build_hash==b'd13f752e3b9c'\nd=Path(sys.argv[-1])\nbpy.ops.wm.read_factory_settings(use_empty=True)\ns=bpy.context.scene\ns.render.fps=24;s.frame_start=1;s.frame_end=6\ndef box(name,loc,dimensions):\n    bpy.ops.mesh.primitive_cube_add(size=1,location=loc)\n    ob=bpy.context.object;ob.name=name;ob.dimensions=dimensions\n    bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)\n    return ob\ndomain=box('Domain',(1.5,1.5,1.5),(3.,3.,3.))\nmod=domain.modifiers.new('Fluid','FLUID');mod.fluid_type='DOMAIN';s.frame_set(1)\nst=mod.domain_settings;st.domain_type='GAS';st.resolution_max=16;st.cache_frame_start=1;st.cache_frame_end=6;st.cache_type='MODULAR';st.cache_data_format='UNI';st.cache_directory=str(d/'gas_cache')\nst.use_adaptive_domain=False;st.use_dissolve_smoke=False\nsource=box('Liquid',(1.5,1.5,1.9),(0.85,0.85,0.85));mf=source.modifiers.new('Source','FLUID');mf.fluid_type='FLOW';s.frame_set(1)\nfs=mf.flow_settings;fs.flow_type='SMOKE';fs.flow_behavior='GEOMETRY';fs.surface_distance=1.5;fs.density=1.;fs.temperature=1.;fs.volume_density=1.\nbpy.ops.object.select_all(action='DESELECT');domain.select_set(True);bpy.context.view_layer.objects.active=domain;s.frame_set(1)\nprint(\"gas settings\",st.resolution_max,st.cache_data_format,st.alpha,st.beta,flush=True)\nprint(\"bake\",bpy.ops.fluid.bake_data(),flush=True)\nprint(\"files\",[(str(p.relative_to(d)),p.stat().st_size) for p in (d/'gas_cache').rglob('*') if p.is_file()],flush=True)\n"
REPLAY="import bpy,sys\nfrom pathlib import Path\nassert bpy.app.build_hash==b'd13f752e3b9c'\nd=Path(sys.argv[-1]);bpy.ops.wm.open_mainfile(filepath=str(d/'scene.blend'))\ndomain=bpy.data.objects['Domain'];bpy.ops.object.select_all(action='DESELECT');domain.select_set(True);bpy.context.view_layer.objects.active=domain\nst=domain.modifiers.get('Fluid').domain_settings;print(\"cache\",st.cache_directory,st.has_cache_baked_data,st.use_mesh,flush=True)\nprint(\"mesh bake\",bpy.ops.fluid.bake_mesh(),flush=True)\nprint(\"mesh files\",[(x.name,x.stat().st_size) for x in (d/'liquid_cache'/'mesh').glob('*')],flush=True)\n"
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
    if "--no-build" not in sys.argv:subprocess.run(["cargo","build","--offline","--jobs","2","-p","aether_io","--target-dir",str(TARGET),"--example","codex_w2_manta_cache"],cwd=ROOT,check=True)
    with tempfile.TemporaryDirectory(prefix="codex_w5_cacheplay_",dir=ROOT/"tests") as tmp:
        d=Path(tmp)/"original";d.mkdir();blender(d,LIQUID,"source_liquid");blender(d,GAS,"source_gas")
        subprocess.run([str(TARGET/"debug/examples/codex_w2_manta_cache.exe"),str(d)],check=True,timeout=120)
        clone=Path(tmp)/"transcoded";shutil.copytree(d,clone)
        modified=0
        for out in (d/"manta_roundtrip").glob("liquid_*.uni"):
            dest=clone/"liquid_cache/data"/out.name.removeprefix("liquid_")
            assert dest.resolve().is_relative_to(clone.resolve()) and dest.is_file()
            # Preserve config and scene. Replace only this isolated test copy's generated data.
            assert gzip.decompress(out.read_bytes())==gzip.decompress(dest.read_bytes())
            assert out.read_bytes()!=dest.read_bytes()
            dest.write_bytes(out.read_bytes());modified+=1
        assert modified==18
        # Both replay processes independently open saved .blend and generate liquid mesh from data.
        blender(d,REPLAY,"mesh_original");blender(clone,REPLAY,"mesh_transcoded")
        cases=[]
        for f in range(1,7):
            name=f"fluid_mesh_{f:04}.bobj.gz";a=gzip.decompress((d/"liquid_cache/mesh"/name).read_bytes());b=gzip.decompress((clone/"liquid_cache/mesh"/name).read_bytes())
            va,na,ta=bobj(a);vb,nb,tb=bobj(b)
            same=a==b;maxe=None
            if len(va)==len(vb) and len(na)==len(nb) and ta==tb:
                maxe=max((abs(x-y) for p,q in zip(va+na,vb+nb) for x,y in zip(p,q)),default=0.)
            status="EXACT_MATCH" if same else "NUMERICAL_MATCH" if maxe is not None and maxe<=1e-6 else "FAILED"
            cases.append(dict(id=f"mesh_replay_frame_{f}",status=status,vertices=[len(va),len(vb)],triangles=[len(ta),len(tb)],max_abs_error=maxe,sha256_original=hashlib.sha256(a).hexdigest(),sha256_transcoded=hashlib.sha256(b).hexdigest()))
        report=dict(reference="Blender 5.2.2 d13f752e3b9c actual bake_mesh after .blend reopen",reencoded_data_records=modified,config="original unchanged",cases=cases,passed=sum(c["status"]!="FAILED" for c in cases),failed=sum(c["status"]=="FAILED" for c in cases))
        (ROOT/"mapping/codex_w5_volumes_cacheplay_report.json").write_text(json.dumps(report,indent=2));print(json.dumps(report,indent=2));return int(report["failed"]!=0)
if __name__=="__main__":sys.exit(main())
