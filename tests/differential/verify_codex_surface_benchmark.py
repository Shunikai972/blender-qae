"""Differential: every world vertex & triangle normal on ten parented, faced meshes.
Run from project root, after cargo build --release --example codex_surface_benchmark.
Sizes are selected explicitly for reproducibility. A comparison is not a GPU benchmark.
"""
import hashlib,json,subprocess,tempfile,time,sys,threading,shutil
from pathlib import Path
import numpy as np
import psutil
ROOT=Path(__file__).resolve().parents[2]
BLENDER=Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
ORACLE='''
import bpy,sys,numpy as np,json
from pathlib import Path
root,n=Path(sys.argv[-2]),int(sys.argv[-1])//10
assert bpy.app.version==(5,2,2) and bpy.app.build_hash.decode().startswith('d13f752e3b9c')
mesh=bpy.data.meshes.new('source')
k=np.arange(n,dtype='i4')
co=np.column_stack(((k%100)/8.,(k//100)/8.,(k%100+k//100)%8/16.)).astype('f4')
a=k[(k%100<99)&(k//100<n//100-1)]; faces=np.stack([a,a+1,a+101,a,a+101,a+100],axis=1).reshape(-1,3)
mesh.from_pydata(co.tolist(),[],faces.tolist());mesh.update()
objs=[]
for i in range(10):
    o=bpy.data.objects.new('part'+str(i),mesh);bpy.context.scene.collection.objects.link(o)
    if i:o.parent=objs[0]
    o.location=((i+1)/4.,-i/2.,(i%3)/8.);o.scale=(1.25,1.5,.75);objs.append(o)
with (root/'blender.f32').open('wb') as f:
    for frame in (1,2):
        bpy.context.scene.frame_set(frame)
        if frame==2:
            from mathutils import Vector
            objs[0].location+=Vector((.5,-1.,2.))
        bpy.context.view_layer.update(); dg=bpy.context.evaluated_depsgraph_get()
        for o in objs:
            eo=o.evaluated_get(dg);tmp=eo.to_mesh()
            try:
                # Mesh.transform applies the actual Blender matrix to all vertices,
                # and Blender calculates polygon normals on that transformed geometry.
                tmp.transform(eo.matrix_world);tmp.update()
                pts=np.empty(len(tmp.vertices)*3,dtype='f4');tmp.vertices.foreach_get('co',pts);pts.tofile(f)
                norms=np.empty(len(tmp.polygons)*3,dtype='f4');tmp.polygons.foreach_get('normal',norms);norms.tofile(f)
                assert len(tmp.vertices)==n and len(tmp.polygons)==len(faces)
            finally:eo.to_mesh_clear()
(root/'oracle.json').write_text(json.dumps({'version':bpy.app.version_string,'commit':bpy.app.build_hash.decode(),'objects':10,'frames':2,'faces_per_object':len(faces),'vertices_per_object':n}))
'''
def measure(size):
    with tempfile.TemporaryDirectory(dir=ROOT/"tests",prefix="codex_surface_") as folder:
        d=Path(folder);source=d/"codex_reference.py";source.write_text(ORACLE,encoding="utf-8")
        cache=ROOT/"target/codex_core_ui/codex_secondary_d/oracles"/str(size)
        abi=hashlib.sha256(ORACLE.encode()).hexdigest()
        if use_cache:
            record=json.loads((cache/"manifest.json").read_text())
            assert record["script_sha256"]==abi and record["size"]==size
            with (cache/"blender.f32").open("rb") as f:assert hashlib.file_digest(f,"sha256").hexdigest()==record["data_sha256"]
            ref=json.loads((cache/"oracle.json").read_text())
            native=cache/"blender.f32"
        else:
            c=[str(BLENDER),"--background","--factory-startup","--python-exit-code","1","--python",str(source),"--",str(d),str(size)]
            subprocess.run(c,check=True,timeout=420)
            ref=json.loads((d/"oracle.json").read_text())
            native=d/"blender.f32"
        if prepare_only:
            assert ref["commit"].startswith("d13f752e3b9c") and ref["vertices_per_object"]==size//10
            assert native.stat().st_size==20*(size//10+ref["faces_per_object"])*3*4
            cache.mkdir(parents=True,exist_ok=True)
            with native.open("rb") as f:sha=hashlib.file_digest(f,"sha256").hexdigest()
            native.replace(cache/"blender.f32")
            shutil.copyfile(d/"oracle.json",cache/"oracle.json")
            rec={"size":size,"script_sha256":abi,"data_sha256":sha,"reference":ref}
            (cache/"manifest.json").write_text(json.dumps(rec,indent=2))
            return rec
        n=size//10;nf=ref["faces_per_object"]
        out=d/"rust.f64"
        with subprocess.Popen([str(ROOT/"target/codex_core_ui"/("codex_secondary_d/surface" if isolated else "release/examples")/"codex_surface_benchmark.exe"),str(size),str(out)],stdout=subprocess.PIPE,text=True) as p:
            rss=[0];done=threading.Event()
            def poll():
                try:
                    pp=psutil.Process(p.pid)
                    while not done.is_set():
                        info=pp.memory_info();rss[0]=max(rss[0],info.peak_wset);done.wait(.015)
                except psutil.NoSuchProcess:pass
            worker=threading.Thread(target=poll,daemon=True);worker.start()
            try:stdout,_=p.communicate(timeout=420)
            finally:done.set();worker.join()
            if p.returncode:raise RuntimeError(f"Rust executable exit {p.returncode}")
        a=np.memmap(out,dtype="<f8",mode="r",shape=(2,10,n+nf,3))
        b=np.memmap(native,dtype="<f4",mode="r",shape=(2,10,n+nf,3))
        try:
            assert out.stat().st_size==a.nbytes and native.stat().st_size==b.nbytes
            vp=max(float(np.max(np.abs(a[t,i,:n,:]-b[t,i,:n,:]))) for t in range(2) for i in range(10))
            np_err=max(float(np.max(np.abs(a[t,i,n:,:]-b[t,i,n:,:]))) for t in range(2) for i in range(10))
        finally:del a,b
        result=json.loads(stdout);result.update(reference=ref,peak_working_set_sampled_bytes=rss[0],
            max_position_component_error=vp,max_face_normal_component_error=np_err,
            compared_vertices=2*size,compared_face_normals=20*nf,
            status="PASS" if vp==0 and np_err<=1e-6 else "FAIL")
        return result
if __name__=="__main__":
    isolated="--isolated-rustc" in sys.argv[1:]
    prepare_only="--prepare-reference" in sys.argv[1:]
    use_cache="--use-reference" in sys.argv[1:]
    if prepare_only and use_cache:raise ValueError("choose preparation or consumption")
    sizes=[int(x) for x in sys.argv[1:] if x not in ("--isolated-rustc","--prepare-reference","--use-reference")] or [10000,100000,1000000]
    if not set(sizes)<=set([10000,100000,1000000]):raise ValueError("unexpected size")
    report={"isolated_rustc":isolated,"scope":"all coordinates, all triangle normals on parented indexed relief meshes; no GPU or animated deformers",
            "limits":{"position":0.0,"normal_component":1e-6},
            "tolerance_basis":"Dyadic scale/translation/positions are exactly representable. Direction normalization uses Blender float32 vs Rust float64; fixed budget of about eight float32 epsilons at unit magnitude.",
            "rows":[]}
    out=ROOT/"mapping"/("codex_surface_reference.json" if prepare_only else "codex_surface_benchmark_parity_report.json")
    try:
        for size in sizes:
            if psutil.virtual_memory().available<max(2_000_000_000,size*3500):
                raise RuntimeError(f"insufficient free RAM for {size}, not run")
            row=measure(size);report["rows"].append(row);print(json.dumps(row),flush=True)
            out.write_text(json.dumps(report,indent=2),encoding="utf-8")
            if not prepare_only and row["status"]!="PASS":raise AssertionError("differential exceeded fixed tolerance")
    except Exception as e:
        report["error"]=str(e);out.write_text(json.dumps(report,indent=2),encoding="utf-8");raise
