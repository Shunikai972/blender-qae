"""Real BPHYSICS filtered Zstd cloth+softbody source, native raw cache replay.
Reference DLL: existing official libzstd only for independent oracle; native
production reader uses pure Rust ruzstd, no DLL or Python.
"""
import ctypes,os,sys,subprocess,tempfile,shutil,json,struct,hashlib
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2];BLENDER=os.getenv("AETHER_BLENDER",r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe");TARGET=ROOT/"target/codex_w2_volumes"
CLOTH="import bpy,sys,struct,json\nfrom pathlib import Path\nassert bpy.app.build_hash==b'd13f752e3b9c'\nd=Path(sys.argv[-1]);bpy.ops.wm.read_factory_settings(use_empty=True)\ns=bpy.context.scene;s.frame_start=1;s.frame_end=6;s.render.fps=24\nm=bpy.data.meshes.new(\"Cloth\");m.from_pydata([(x/3.,y/3.,1.5) for y in range(4) for x in range(4)],[],[(y*4+x,y*4+x+1,(y+1)*4+x+1,(y+1)*4+x) for y in range(3) for x in range(3)]);m.update()\no=bpy.data.objects.new(\"Cloth\",m);bpy.context.collection.objects.link(o);o.select_set(True);bpy.context.view_layer.objects.active=o\npins=o.vertex_groups.new(name=\"Pins\");pins.add([0,4,8,12],1.,\"REPLACE\")\nc=o.modifiers.new(\"Cloth\",\"CLOTH\");c.settings.vertex_group_mass=pins.name;c.collision_settings.use_collision=False\npc=c.point_cache;pc.frame_start=1;pc.frame_end=6\nbpy.ops.wm.save_as_mainfile(filepath=str(d/\"cloth.blend\"))\npc.use_disk_cache=True\nprint(\"pc settings\", [(p.identifier,p.type) for p in pc.bl_rna.properties],flush=True)\nif hasattr(pc,\"compression\"):\n print(\"comp options\",[x.identifier for x in pc.bl_rna.properties[\"compression\"].enum_items],flush=True)\npc.name=\"ProofCloth\"\nwith bpy.context.temp_override(point_cache=pc):\n print(\"BAKE\",bpy.ops.ptcache.bake(bake=True),flush=True)\nbpy.ops.wm.save_as_mainfile(filepath=str(d/\"cloth.blend\"))\n\n"
SOFT="import bpy,sys\nfrom pathlib import Path\nassert bpy.app.build_hash==b'd13f752e3b9c'\nd=Path(sys.argv[-1]);bpy.ops.wm.read_factory_settings(use_empty=True)\ns=bpy.context.scene;s.frame_start=1;s.frame_end=6;s.render.fps=24\nbpy.ops.mesh.primitive_cube_add(size=1,location=(0,0,2));o=bpy.context.object;o.name=\"Soft\"\nm=o.modifiers.new(\"Soft\",\"SOFT_BODY\");m.settings.use_goal=False;m.settings.use_edges=True\npc=m.point_cache;pc.frame_start=1;pc.frame_end=6\nbpy.ops.wm.save_as_mainfile(filepath=str(d/\"soft.blend\"))\npc.use_disk_cache=True;pc.name=\"ProofSoft\"\nprint(\"pc\",pc.use_disk_cache,pc.name,flush=True)\nwith bpy.context.temp_override(point_cache=pc):\n print(\"BAKE\",bpy.ops.ptcache.bake(bake=True),flush=True)\nbpy.ops.wm.save_as_mainfile(filepath=str(d/\"soft.blend\"))\n\n"
REPLAY="import bpy,sys,json\nfrom pathlib import Path\nassert bpy.app.build_hash==b'd13f752e3b9c'\nd=Path(sys.argv[-1]);label=sys.argv[-2];bpy.ops.wm.open_mainfile(filepath=str(d/(label+\".blend\")))\nobj_name=\"Cloth\" if label==\"cloth\" else \"Soft\"\no=bpy.data.objects[obj_name];pc=o.modifiers[obj_name].point_cache;assert pc.is_baked and pc.use_disk_cache\ns=bpy.context.scene;out={}\nfor f in range(1,7):\n s.frame_set(f);bpy.context.view_layer.update();ev=o.evaluated_get(bpy.context.evaluated_depsgraph_get());m=ev.data;out[str(f)]=[list(v.co) for v in m.vertices]\n(d/\"replay.json\").write_text(json.dumps(out))\n"
def ref_raw(b,lib):
    assert b[:8]==b"BPHYSICS"
    tf,n,mask=struct.unpack_from("<3I",b,8);assert tf&0x10000 and mask in (0x16,0x6)
    p=20;channels=[]
    widths={0:4,1:12,2:12,3:16,4:12,5:4,6:12}
    for i,w in widths.items():
        if not mask&(1<<i):continue
        typ=b[p];size=struct.unpack_from("<I",b,p+1)[0];p+=5
        assert typ==3;dst=ctypes.create_string_buffer(n*w);assert lib.ZSTD_decompress(dst,n*w,b[p:p+size],size)==n*w;p+=size
        raw=bytearray(n*w);t=dst.raw
        for k in range(w):
            v=0
            for j in range(n):
                v=(v+t[k*n+j])&255;raw[j*w+k]=v
        channels.append((w,raw))
    assert p==len(b)
    return b"BPHYSICS"+struct.pack("<3I",tf&0xffff,n,mask)+b"".join(q[j*w:(j+1)*w] for j in range(n) for w,q in channels)
def blender(d,code,name,label):
    p=d/(name+".py");p.write_text(code)
    subprocess.run([BLENDER,"--background","--factory-startup","--threads","2","--python-exit-code","1","--python",str(p),"--",label,str(d)],cwd=ROOT,check=True,timeout=120)
def main():
    if "--no-build" not in sys.argv:subprocess.run(["cargo","build","--offline","--jobs","2","-p","aether_io","--target-dir",str(TARGET),"--example","codex_w9_bphys"],cwd=ROOT,check=True)
    libpath=Path(os.getenv("AETHER_ZSTD_REFERENCE_DLL",r"D:\msys64\ucrt64\bin\libzstd.dll"))
    if not libpath.is_file():raise RuntimeError("Independent official libzstd reference missing; set AETHER_ZSTD_REFERENCE_DLL")
    os.add_dll_directory(str(libpath.parent));lib=ctypes.CDLL(str(libpath));lib.ZSTD_decompress.argtypes=[ctypes.c_void_p,ctypes.c_size_t,ctypes.c_void_p,ctypes.c_size_t];lib.ZSTD_decompress.restype=ctypes.c_size_t
    with tempfile.TemporaryDirectory(prefix="codex_w9_bphys_",dir=ROOT/"tests") as tmp:
        d=Path(tmp);(d/"original").mkdir();setup=[("cloth",CLOTH,"blendcache_cloth"),("soft",SOFT,"blendcache_soft")]
        for label,src,cache in setup:
            a=d/"original"/label;a.mkdir();blender(a,src,"bake",label)
        subprocess.run([str(TARGET/"debug/examples/codex_w9_bphys.exe"),str(d)],check=True,timeout=120)
        cases=[]
        for label,_,cache in setup:
            a=d/"original"/label;b=d/"clone"/label;b.parent.mkdir(exist_ok=True);shutil.copytree(a,b)
            fs=sorted((d/"native"/label).glob("*.bphys"));assert len(fs)==6
            for p in fs:
                source=a/cache/p.name;expect=ref_raw(source.read_bytes(),lib);actual=p.read_bytes()
                cases.append(dict(id=label+"_"+p.stem+"_raw",status="EXACT_MATCH" if expect==actual else "FAILED",sha256_sdk=hashlib.sha256(expect).hexdigest(),sha256_native=hashlib.sha256(actual).hexdigest(),bytes=len(actual)))
                dest=b/cache/p.name;assert dest.resolve().is_relative_to(b.resolve()) and dest.is_file();shutil.copyfile(p,dest)
            blender(a,REPLAY,"replay",label);blender(b,REPLAY,"replay",label)
            x,y=[json.loads((q/"replay.json").read_text()) for q in [a,b]]
            for f in range(1,7):
                aa=x[str(f)];bb=y[str(f)];cases.append(dict(id=label+"_replay_"+str(f),status="EXACT_MATCH" if aa==bb else "FAILED",vertices=len(aa),actual=bb,expected=aa))
            if label=="cloth":
                neg=d/"negative";shutil.copytree(a,neg);p=neg/cache/"ProofCloth_000003_00.bphys";assert p.is_file();shutil.copyfile(d/"negative.bphys",p);blender(neg,REPLAY,"replay","cloth")
                z=json.loads((neg/"replay.json").read_text());delta=z["3"][3][2]-x["3"][3][2];neighbor=z["3"][2]==x["3"][2]
                cases.append(dict(id="cache_consumption_negative_control",status="NUMERICAL_MATCH" if abs(delta-.125)<1e-6 and neighbor else "FAILED",expected_delta_m=.125,observed_delta_m=delta,neighbor_unchanged=neighbor))
        report=dict(reference="Blender 5.2.2 d13f752e3b9c actual BPHYS filtered-Zstd + independent official libzstd; real .blend disk cache reopen",reference_lib_sha256=hashlib.sha256(libpath.read_bytes()).hexdigest(),cases=cases,passed=sum(c["status"]!="FAILED" for c in cases),failed=sum(c["status"]=="FAILED" for c in cases))
        (ROOT/"mapping/codex_w9_bphys_report.json").write_text(json.dumps(report,indent=2));print({k:v for k,v in report.items() if k!="cases"});print([c for c in cases if c["status"]=="FAILED"]);return int(report["failed"]!=0)
if __name__=="__main__":sys.exit(main())
