"""Real reference frame graph evaluation with Blender and native AETHER.
Native-only invariants are not included in the differential denominator."""
import argparse, json, math, os, pathlib, subprocess, sys, time
ROOT=pathlib.Path(__file__).resolve().parents[2]
BLENDER=pathlib.Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
TARGET=ROOT/"target"/"codex_w2_core"
ATOL=2e-5; RTOL=5e-6

def reference():
    import bpy
    from mathutils import Matrix
    assert bpy.app.version == (5,2,2),bpy.app.version
    assert bpy.app.build_hash.decode().startswith("d13f752e3b9c"), bpy.app.build_hash
    bpy.ops.wm.read_factory_settings(use_empty=True)
    s=bpy.context.scene
    result={}
    def obj(name,data,l=(0,0,0),r=(0,0,0),scale=(1,1,1),col=None):
        o=bpy.data.objects.new(name,data)
        (col or s.collection).objects.link(o)
        o.location=l;o.rotation_euler=r;o.scale=scale
        return o
    mesh=bpy.data.meshes.new("Triangle")
    mesh.from_pydata([(0,0,0),(1,.25,0),(0,1,.5)],[],[(0,1,2)])
    mesh.update()
    p=obj("Parent",None,(2,-1,3),(.2,.3,-.4),(2,1.5,.75))
    c=obj("Child",mesh,(.3,1,2),(-.2,.1,.3),(1,.7,1.4))
    g=obj("Grandchild",mesh,(-1,.5,.1),(.1,.4,0),(.8,1,1))
    sh=obj("Shared",mesh,(8,0,0))
    c.parent=p;c.matrix_parent_inverse=Matrix.Translation((-.2,.4,-.1));g.parent=c
    mod=c.modifiers.new("Array",'ARRAY');mod.count=3;mod.use_relative_offset=False
    mod.use_constant_offset=True;mod.constant_offset_displace=(1.2,-.3,.1);mod.use_merge_vertices=False
    p.keyframe_insert(data_path="location",frame=1)
    p.location=(6,1,-2);p.keyframe_insert(data_path="location",frame=11)
    ad=p.animation_data
    curves=ad.action.layers[0].strips[0].channelbag(ad.action_slot).fcurves
    for curve in curves:
        for key in curve.keyframe_points:key.interpolation='LINEAR'
    target=obj("Target",None,(5,-2,4))
    copy=g.constraints.new('COPY_LOCATION');copy.target=target;copy.use_x=True;copy.use_y=False;copy.use_z=True
    copy.invert_x=True;copy.use_offset=True;copy.influence=.4
    inner=bpy.data.collections.new("Inner");inner.instance_offset=(.2,.3,-.4)
    leaf=obj("Part",mesh,(.5,.25,1),(.1,-.2,.3),col=inner)
    outer=bpy.data.collections.new("Outer");outer.instance_offset=(1,-.1,.2)
    nested=obj("Nested",None,(1,0,2),(0,0,.6),(1.2,1.1,1),col=outer)
    nested.instance_type='COLLECTION';nested.instance_collection=inner
    root=obj("Instancer",None,(7,3,1),(.1,.5,-.2),(1.1,1.3,1))
    root.instance_type='COLLECTION';root.instance_collection=outer
    def rows(m):return [list(row) for row in m]
    def vertices(o,dg):
        ev=o.evaluated_get(dg)
        me=ev.to_mesh()
        try:return [list(ev.matrix_world @ v.co) for v in me.vertices]
        finally:ev.to_mesh_clear()
    for i,frame in enumerate([1,7,4.5,11,1,1]):
        s.frame_set(int(frame),subframe=frame-int(frame))
        dg=bpy.context.evaluated_depsgraph_get()
        k=f"frame.{i}"
        for o in [p,c,g,sh]:
            result[f"{k}.{o.name}.matrix"]=rows(o.evaluated_get(dg).matrix_world)
            if o is not p:result[f"{k}.{o.name}.vertices"]=vertices(o,dg)
        matches=[rows(inst.matrix_world.copy()) for inst in dg.object_instances if inst.is_instance and inst.object.original.name=="Part"]
        assert len(matches)==1,matches
        result[f"{k}.instance"]=matches[0]
    mesh.vertices[0].co.z=.7;mesh.update()
    bpy.context.view_layer.update()
    dg=bpy.context.evaluated_depsgraph_get()
    for o in [c,g,sh]:result[f"mutation.{o.name}.vertices"]=vertices(o,dg)
    print("CODEX_W2_CORE_JSON="+json.dumps(result,allow_nan=False))

def run(args,prefix=None):
    start=time.perf_counter()
    p=subprocess.run([str(x) for x in args],cwd=ROOT,text=True,encoding="utf-8",errors="replace",capture_output=True,check=True)
    if prefix:
        lines=[l[len(prefix):] for l in p.stdout.splitlines() if l.startswith(prefix)]
        if len(lines)!=1:raise RuntimeError(p.stdout+"\n"+p.stderr)
        text=lines[0]
    else:text=p.stdout
    return json.loads(text),time.perf_counter()-start

def flatten(value):
    if isinstance(value,list):
        return [v for a in value for v in flatten(a)]
    return [value]

def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("--reference-only",action="store_true")
    parser.add_argument("--built",action="store_true")
    args=parser.parse_args()
    ref,ref_time=run([BLENDER,"--background","--factory-startup","--python-exit-code","1","--python",__file__,"--","--reference"],"CODEX_W2_CORE_JSON=")
    if args.reference_only:
        print("Reference keys",len(ref));return
    if not args.built:
        env=dict(os.environ,CARGO_BUILD_JOBS="2",CARGO_PROFILE_DEV_DEBUG="0",CARGO_PROFILE_TEST_DEBUG="0")
        subprocess.run(["cargo","build","--offline","--target-dir",str(TARGET),"-p","aether_scene","--example","codex_w2_frame"],cwd=ROOT,env=env,check=True)
    exe=TARGET/"debug"/"examples"/"codex_w2_frame.exe"
    native,native_time=run([exe])
    invariants=native.pop("invariants")
    assert set(ref)==set(native),(set(ref)-set(native),set(native)-set(ref))
    checks=[]
    for k,row in ref.items():
        a,b=flatten(row),flatten(native[k])
        if len(a)!=len(b):
            checks.append(dict(id=k,status="FAILED",expected=row,actual=native[k],reason="shape"));continue
        err=max([abs(x-y) for x,y in zip(a,b)] or [0])
        ok=all(math.isfinite(y) and abs(x-y)<=ATOL+RTOL*abs(x) for x,y in zip(a,b))
        checks.append(dict(id=k,status=("EXACT_MATCH" if err==0 else "NUMERICAL_MATCH") if ok else "FAILED",expected=row,actual=native[k],max_abs=err,values=len(a)))
    result=dict(reference="Blender 5.2.2 d13f752e3b9c",atol=ATOL,rtol=RTOL,frames=6,checks=checks,native_invariants=invariants,reference_seconds=ref_time,native_seconds=native_time)
    result["passed"]=sum(c["status"]!="FAILED" for c in checks);result["failed"]=len(checks)-result["passed"]
    out=ROOT/"mapping"/"codex_w2_core_frame_report.json"
    out.write_text(json.dumps(result,indent=2),encoding="utf-8")
    print(f'{result["passed"]}/{len(checks)} checks; {sum(c.get("values",0) for c in checks)} values; max_abs={max(c.get("max_abs",0) for c in checks):g}; {out}')
    for c in checks:
        if c["status"]=="FAILED":print(c["id"],c.get("max_abs"),c["expected"],c["actual"])
    raise SystemExit(bool(result["failed"]))

if __name__=="__main__":
    if "--reference" in sys.argv:reference()
    else:main()
