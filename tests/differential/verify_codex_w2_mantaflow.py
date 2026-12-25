"""Authentic Mantaflow 16^3 UNI caches, native byte transcodes and replay of frame-1 fields."""
import os,sys,subprocess,tempfile,gzip,struct,json,hashlib,math
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
BLENDER=os.getenv("AETHER_BLENDER",r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
TARGET=ROOT/"target/codex_w2_volumes"
LIQUID="import bpy,sys,json,os,gzip,struct\nfrom pathlib import Path\nassert bpy.app.build_hash==b'd13f752e3b9c'\nd=Path(sys.argv[-1])\nbpy.ops.wm.read_factory_settings(use_empty=True)\ns=bpy.context.scene\ns.render.fps=24;s.frame_start=1;s.frame_end=6\ndef box(name,loc,dimensions):\n    bpy.ops.mesh.primitive_cube_add(size=1,location=loc)\n    ob=bpy.context.object;ob.name=name;ob.dimensions=dimensions\n    bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)\n    return ob\ndomain=box('Domain',(1.5,1.5,1.5),(3.,3.,3.))\nmod=domain.modifiers.new('Fluid','FLUID');mod.fluid_type='DOMAIN';s.frame_set(1)\nst=mod.domain_settings;st.domain_type='LIQUID';st.resolution_max=16;st.cache_frame_start=1;st.cache_frame_end=6;st.cache_type='MODULAR';st.cache_data_format='UNI';st.cache_directory=str(d/'liquid_cache')\nst.use_mesh=False\nif hasattr(st,'use_flip_particles'):st.use_flip_particles=True\nsource=box('Liquid',(1.5,1.5,1.9),(0.85,0.85,0.85));mf=source.modifiers.new('Source','FLUID');mf.fluid_type='FLOW';s.frame_set(1)\nfs=mf.flow_settings;fs.flow_type='LIQUID';fs.flow_behavior='GEOMETRY';fs.surface_distance=0.\nbpy.ops.object.select_all(action='DESELECT');domain.select_set(True);bpy.context.view_layer.objects.active=domain;s.frame_set(1)\nprint(\"liquid settings\",st.resolution_max,st.cache_data_format,st.flip_ratio,flush=True)\nprint(\"bake\",bpy.ops.fluid.bake_data(),flush=True)\nprint(\"files\",[(str(p.relative_to(d)),p.stat().st_size) for p in (d/'liquid_cache').rglob('*') if p.is_file()],flush=True)\n"
GAS="import bpy,sys,json,os,gzip,struct\nfrom pathlib import Path\nassert bpy.app.build_hash==b'd13f752e3b9c'\nd=Path(sys.argv[-1])\nbpy.ops.wm.read_factory_settings(use_empty=True)\ns=bpy.context.scene\ns.render.fps=24;s.frame_start=1;s.frame_end=6\ndef box(name,loc,dimensions):\n    bpy.ops.mesh.primitive_cube_add(size=1,location=loc)\n    ob=bpy.context.object;ob.name=name;ob.dimensions=dimensions\n    bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)\n    return ob\ndomain=box('Domain',(1.5,1.5,1.5),(3.,3.,3.))\nmod=domain.modifiers.new('Fluid','FLUID');mod.fluid_type='DOMAIN';s.frame_set(1)\nst=mod.domain_settings;st.domain_type='GAS';st.resolution_max=16;st.cache_frame_start=1;st.cache_frame_end=6;st.cache_type='MODULAR';st.cache_data_format='UNI';st.cache_directory=str(d/'gas_cache')\nst.use_adaptive_domain=False;st.use_dissolve_smoke=False\nsource=box('Liquid',(1.5,1.5,1.9),(0.85,0.85,0.85));mf=source.modifiers.new('Source','FLUID');mf.fluid_type='FLOW';s.frame_set(1)\nfs=mf.flow_settings;fs.flow_type='SMOKE';fs.flow_behavior='GEOMETRY';fs.surface_distance=1.5;fs.density=1.;fs.temperature=1.;fs.volume_density=1.\nbpy.ops.object.select_all(action='DESELECT');domain.select_set(True);bpy.context.view_layer.objects.active=domain;s.frame_set(1)\nprint(\"gas settings\",st.resolution_max,st.cache_data_format,st.alpha,st.beta,flush=True)\nprint(\"bake\",bpy.ops.fluid.bake_data(),flush=True)\nprint(\"files\",[(str(p.relative_to(d)),p.stat().st_size) for p in (d/'gas_cache').rglob('*') if p.is_file()],flush=True)\n"
def blender(d,src,name):
    p=d/(name+".py");p.write_text(src)
    subprocess.run([BLENDER,"--background","--factory-startup","--threads","2","--python-exit-code","1","--python",str(p),"--",str(d)],check=True,timeout=240)
def payload(d,key,name,f):
    b=gzip.decompress((d/(key+"_cache")/"data"/f"{name}_{f:04}.uni").read_bytes());return b[:4],struct.unpack_from("<6i",b,4),b[292:]
def main():
    if "--no-build" not in sys.argv:
        for pkg,ex in [("aether_io","codex_w2_manta_cache"),("aether_volumes","codex_w2_mantaflow")]:
            subprocess.run(["cargo","build","--offline","--jobs","2","-p",pkg,"--target-dir",str(TARGET),"--example",ex],cwd=ROOT,check=True)
    with tempfile.TemporaryDirectory(prefix="codex_w2_mantaflow_",dir=ROOT/"tests") as tmp:
        d=Path(tmp);blender(d,LIQUID,"liquid");blender(d,GAS,"gas")
        cases=[]
        def case(name,ok,details,kind="EXACT_MATCH"):
            cases.append(dict(id=name,status=kind if ok else "FAILED",details=details))
        subprocess.run([str(TARGET/"debug/examples/codex_w2_manta_cache.exe"),str(d)],check=True,timeout=120)
        for key in ["liquid","gas"]:
            for f in sorted((d/(key+"_cache")/"data").glob("*.uni")):
                original=gzip.decompress(f.read_bytes());copy=gzip.decompress((d/"manta_roundtrip"/(key+"_"+f.name)).read_bytes())
                case("uni_"+key+"_"+f.name,original==copy,dict(bytes=len(original),sha256=hashlib.sha256(original).hexdigest(),magic=original[:4].decode(),sample_count=struct.unpack_from("<I",original,4)[0]))
        h=3./16.
        # Blender source fluid.cc DT_DEFAULT=0.1, fps=24; frame_length=0.1*25/24.
        # Manta positions are grid coordinates. Its velocity unit is cells / solver-time.
        scale=h*(0.1*25/24)/(1/24)
        liquid=[];gas=[]
        for frame in range(1,7):
            magic,head,p=payload(d,"liquid","pp",frame);assert magic==b"PB02" and head[1:4]==(16,16,16)
            pp=list(struct.iter_unpack("<3fi",p));_,_,p=payload(d,"liquid","pVel",frame);pv=list(struct.iter_unpack("<3f",p));assert len(pp)==len(pv)==head[0]>0
            if frame==1:
                (d/"flip_seed.txt").write_text("\n".join(" ".join(map(str,[*(h*x for x in p[:3]),*(scale*x for x in v)])) for p,v in zip(pp,pv)))
            center=[sum(p[a] for p in pp)*h/len(pp) for a in range(3)]
            liquid.append([frame,len(pp),*center,min(p[2] for p in pp)*h,max(p[2] for p in pp)*h])
            magic,head,p=payload(d,"gas","density",frame);assert magic==b"MNT3" and head[:3]==(16,16,16);rho=[v[0] for v in struct.iter_unpack("<f",p)]
            _,_,p=payload(d,"gas","heat",frame);heat=[v[0] for v in struct.iter_unpack("<f",p)]
            _,_,p=payload(d,"gas","vel",frame);vel=list(struct.iter_unpack("<3f",p));assert len(rho)==len(heat)==len(vel)==4096 and sum(rho)>0
            if frame==1:(d/"gas_seed.txt").write_text("\n".join(" ".join(map(str,[r,t,*(scale*x for x in v)])) for r,t,v in zip(rho,heat,vel)))
            gas.append([frame,sum(rho),sum(v*((i//256)+0.5)*h for i,v in enumerate(rho))/sum(rho)])
        subprocess.run([str(TARGET/"debug/examples/codex_w2_mantaflow.exe"),str(d)],check=True,timeout=120)
        lines=lambda n:[list(map(float,x.split())) for x in (d/n).read_text().splitlines()]
        nl,ng=lines("native_flip.txt"),lines("native_gas.txt")
        error=max(math.dist(a[2:5],b[2:5]) for a,b in zip(liquid,nl));pressure=max(x[7] for x in nl)
        case("liquid_frame1_initialized_free_fall",error<=0.12 and pressure<1e-6 and nl[-1][4]<nl[0][4] and liquid[-1][4]<liquid[0][4] and all(p[5]>=0.0 and p[6]<=3.0 for p in nl),dict(com_max_abs_m=error,pressure_divergence_max=pressure,blender=liquid,native=nl,count_drift=liquid[-1][1]-nl[-1][1]),"QUALITY_COMPARISON")
        massdrift=abs(ng[-1][1]-ng[0][1])/ng[0][1]
        err=max(abs(a[2]-b[2]) for a,b in zip(gas,ng))
        case("gas_frame1_initialized_buoyancy",ng[-1][2]>ng[0][2] and gas[-1][2]>gas[0][2] and massdrift<0.01 and max(x[3] for x in ng)<1e-6 and err<=0.20,dict(com_max_abs_m=err,mass_relative_drift=massdrift,blender=gas,native=ng),"QUALITY_COMPARISON")
    report=dict(reference="Blender 5.2.2 d13f752e3b9c actual 16^3 six-frame UNI fluid bakes",cases=cases,passed=sum(c["status"]!="FAILED" for c in cases),failed=sum(c["status"]=="FAILED" for c in cases))
    (ROOT/"mapping/codex_w2_volumes_mantaflow_report.json").write_text(json.dumps(report,indent=2))
    print(json.dumps({k:v for k,v in report.items() if k!="cases"}));print(json.dumps(cases[-2:],indent=2))
    return int(report["failed"]!=0)
if __name__=="__main__":sys.exit(main())
