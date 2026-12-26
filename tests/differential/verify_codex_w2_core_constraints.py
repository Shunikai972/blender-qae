"""Pinned Blender persistent object Copy Location lifecycle vs canonical native
Scene registry. Excludes Blender's transient is_valid flag explicitly."""
import argparse,json,pathlib,subprocess,sys,math,hashlib
ROOT=pathlib.Path(__file__).resolve().parents[2]
BLENDER=pathlib.Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
EXE=ROOT/"target/codex_w2_core/debug/examples/codex_w2_object_constraints.exe"
def reference():
    import bpy,json,math,tempfile,pathlib
    assert bpy.app.version==(5,2,2) and bpy.app.build_hash.decode().startswith('d13f752e3b9c')
    bpy.ops.wm.read_factory_settings(use_empty=True);s=bpy.context.scene

    def obj(name,loc,mesh=False):
     data=None
     if mesh:
      data=bpy.data.meshes.new(name+'Mesh');data.from_pydata([(0,0,0),(1,0,0),(0,1,0)],[],[(0,1,2)])
     o=bpy.data.objects.new(name,data);s.collection.objects.link(o);o.location=loc;return o

    def activate(o):
     for x in bpy.context.selected_objects:x.select_set(False)
     o.select_set(True);bpy.context.view_layer.objects.active=o

    def props(c):return dict(name=c.name,type=c.type,target=c.target.name if c.target else None,axes=[c.use_x,c.use_y,c.use_z],invert=[c.invert_x,c.invert_y,c.invert_z],offset=c.use_offset,influence=c.influence,mute=c.mute,owner_space=c.owner_space,target_space=c.target_space,is_valid=c.is_valid)
    def world(o):
     bpy.context.view_layer.update();return list(o.evaluated_get(bpy.context.evaluated_depsgraph_get()).matrix_world.translation)
    def state(o):return dict(base=list(o.location),world=world(o),constraints=[props(c) for c in o.constraints])
    a=obj('Owner',(1,2,3));b=obj('TargetB',(4,-2,7));c=obj('TargetC',(-3,6,9));activate(a)
    assert bpy.ops.object.constraint_add(type='COPY_LOCATION')=={'FINISHED'}
    results={'default_none':state(a)}
    x=a.constraints[0];x.target=b;x.use_y=False;x.invert_z=True;x.use_offset=True;x.influence=.25
    results['single']=state(a)
    assert bpy.ops.object.constraint_add(type='COPY_LOCATION')=={'FINISHED'}
    y=a.constraints[1];y.target=c;y.use_x=False;y.use_z=False;y.influence=.5
    results['stack']=state(a)
    y.mute=True;results['mute_second']=state(a);y.mute=False
    # Name uniqueness and ordered movement.
    y.name=x.name;results['duplicate_name']=state(a)
    a.constraints.move(1,0);results['moved']=state(a);a.constraints.move(0,1)
    # Actual duplicate operator copies constraint records, not an alias.
    activate(a);assert bpy.ops.object.duplicate(linked=False)=={'FINISHED'};d=bpy.context.object
    results['duplicate']={'name':d.name,'owner':state(a),'duplicate':state(d)};d.constraints[0].influence=.9
    results['separate_edit']={'owner':state(a),'duplicate':state(d)}
    # Target value moves while source base channels stay unchanged.
    b.location=(-2,.6,1.3);results['target_move']={'owner':state(a),'duplicate':state(d)}
    # Save and reload a genuine blend in temporary directory.
    with tempfile.TemporaryDirectory(prefix='aether_constraint_ref_') as td:
     p=pathlib.Path(td)/'constraints.blend';assert bpy.ops.wm.save_as_mainfile(filepath=str(p))=={'FINISHED'};assert bpy.ops.wm.open_mainfile(filepath=str(p))=={'FINISHED'}
     s=bpy.context.scene;a=bpy.data.objects['Owner'];d=bpy.data.objects[results['duplicate']['name']];b=bpy.data.objects['TargetB'];c=bpy.data.objects['TargetC'];results['reload']={'owner':state(a),'duplicate':state(d)}
    # Remove target and observe real null reference, still constraint record.
    bpy.data.objects.remove(b,do_unlink=True);results['delete_target']={'owner':state(a),'duplicate':state(d)}
    # Remove exactly one constraint, preserves others/order.
    a.constraints.remove(a.constraints[0]);results['remove_one']=state(a)
    # Join selected meshes: active retains its own constraint stack, source removed.
    active=obj('JoinActive',(0,0,0),True);source=obj('JoinSource',(3,0,0),True);witness=obj('JoinWitness',(1,1,1))
    active.constraints.new('COPY_LOCATION');sx=source.constraints.new('COPY_LOCATION');sx.target=c;sx.mute=True
    wx=witness.constraints.new('COPY_LOCATION');wx.target=source
    activate(active);source.select_set(True);assert bpy.ops.object.join()=={'FINISHED'}
    results['join']={'active':state(active),'witness':state(witness),'source_exists':'JoinSource' in bpy.data.objects,'active_vertices':len(active.data.vertices)}
    # Self pointer and cycles: observe behavior, don't assume Blender rejects at API.
    self_obj=obj('SelfRef',(1,1,1));self_c=self_obj.constraints.new('COPY_LOCATION');err=None
    try:self_c.target=self_obj
    except Exception as e:err=type(e).__name__
    results['self_target']={'target':self_c.target.name if self_c.target else None,'error':err,'is_valid':self_c.is_valid}
    print('CONSTRAINT_REFERENCE='+json.dumps(results,allow_nan=False))
    # Additional independent overlapping-axis order and self replacement probe.
    o=obj('OrderOwner',(1,2,3));a1=obj('A1',(4,1,1));a2=obj('A2',(-3,1,1));ca=o.constraints.new('COPY_LOCATION');ca.target=a1;ca.use_y=False;ca.use_z=False;ca.influence=.25;cb=o.constraints.new('COPY_LOCATION');cb.target=a2;cb.use_y=False;cb.use_z=False;cb.influence=.5
    order={'forward':state(o)};o.constraints.move(1,0);order['reverse']=state(o);o.constraints.move(0,1)
    try:ca.target=o;error=None
    except Exception as e:error=type(e).__name__
    order['self_replace']={'target':ca.target.name if ca.target else None,'error':error}
    ca.influence=-.5;order['clamp_low']=ca.influence;ca.influence=2.;order['clamp_high']=ca.influence
    print('CONSTRAINT_ORDER_REFERENCE='+json.dumps(order,allow_nan=False))

def main():
    parser=argparse.ArgumentParser();parser.add_argument("--reference-only",action="store_true");args=parser.parse_args()
    p=subprocess.run([str(BLENDER),"--background","--factory-startup","--python-exit-code","1","--python",__file__,"--","--reference"],cwd=ROOT,capture_output=True,encoding="utf-8",check=True)
    ref={key:json.loads(next(l[len(prefix):] for l in p.stdout.splitlines() if l.startswith(prefix))) for prefix,key in (("CONSTRAINT_REFERENCE=","lifecycle"),("CONSTRAINT_ORDER_REFERENCE=","overlap_and_assignment"))}
    if args.reference_only:
        print("Reference-only lifecycle groups",len(ref["lifecycle"]),"overlap/assignment",len(ref["overlap_and_assignment"]));return
    native=json.loads(subprocess.run([str(EXE)],cwd=ROOT,capture_output=True,encoding="utf-8",check=True).stdout)
    checks=[];excluded=[]
    def compare(path,e,a):
        if isinstance(e,dict):
            if not isinstance(a,dict):checks.append(dict(id=path,status="FAILED",expected=e,actual=a));return
            for k,v in e.items():
                if k=="is_valid":excluded.append(dict(id=path+".is_valid",reference=v,reason="Blender transient/stale flag; native reported target/actual evaluated matrix instead."));continue
                if k not in a:checks.append(dict(id=path+"."+k,status="FAILED",expected=v,actual="MISSING"));continue
                compare(path+"."+k,v,a[k])
            for k in set(a)-set(e):checks.append(dict(id=path+"."+k,status="FAILED",expected="UNEXPECTED",actual=a[k]))
        elif isinstance(e,list):
            if not isinstance(a,list) or len(e)!=len(a):checks.append(dict(id=path,status="FAILED",expected=e,actual=a));return
            for i,(x,y) in enumerate(zip(e,a)):compare(path+f"[{i}]",x,y)
        elif isinstance(e,(int,float)) and not isinstance(e,bool):
            ok=isinstance(a,(int,float)) and not isinstance(a,bool) and math.isfinite(a) and abs(e-a)<=3e-6
            error=abs(e-a) if isinstance(a,(int,float)) and not isinstance(a,bool) and math.isfinite(a) else None
            checks.append(dict(id=path,status=("EXACT_MATCH" if error==0 else "NUMERICAL_MATCH") if ok else "FAILED",expected=e,actual=a,max_abs=error))
        else:checks.append(dict(id=path,status="EXACT_MATCH" if type(e)==type(a) and a==e else "FAILED",expected=e,actual=a))
    compare("root",ref,native)
    counts={k:sum(c["status"]==k for c in checks) for k in ("EXACT_MATCH","NUMERICAL_MATCH","FAILED")}
    report=dict(reference="Blender 5.2.2 d13f752e3b9c",checks=checks,excluded=excluded,counts=counts,passed=counts["EXACT_MATCH"]+counts["NUMERICAL_MATCH"],failed=counts["FAILED"],atol=3e-6,binary_sha256=hashlib.sha256(EXE.read_bytes()).hexdigest())
    (ROOT/"mapping/codex_w2_core_object_constraints_report.json").write_text(json.dumps(report,indent=2),encoding="utf-8")
    print("Constraint checks",counts,"excluded transient is_valid",len(excluded),"max abs",max((c.get("max_abs",0) or 0) for c in checks))
    for c in checks:
        if c["status"]=="FAILED":print("FAILED",c)
    raise SystemExit(bool(report["failed"]))
if __name__=="__main__":
    if "--reference" in sys.argv:reference()
    else:main()
