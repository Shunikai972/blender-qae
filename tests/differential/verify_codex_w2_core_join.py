import argparse,json,pathlib,subprocess,sys
ROOT=pathlib.Path(__file__).resolve().parents[2]
BLENDER=pathlib.Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
EXE=ROOT/"target/codex_w2_core/debug/examples/codex_w2_join.exe"
ATTRS={"PointFloat":("FLOAT","POINT"),"EdgeTag":("BOOLEAN","EDGE"),"FaceIndex":("INT","FACE"),"CornerV":("FLOAT_VECTOR","CORNER")}
TYPES={"FLOAT":"Float","BOOLEAN":"Bool","INT":"Int","FLOAT_VECTOR":"Vec3"}
UVS=["UV","Detail"];COLORS=["Color","Accent"]

def reference():
    import bpy
    assert bpy.app.version==(5,2,2) and bpy.app.build_hash.decode().startswith("d13f752e3b9c")
    bpy.ops.wm.read_factory_settings(use_empty=True)
    s=bpy.context.scene
    def ob(name,data,location,rotation,scale):
        o=bpy.data.objects.new(name,data);s.collection.objects.link(o)
        o.location=location;o.rotation_euler=rotation;o.scale=scale;return o
    def transform(o):return dict(location=list(o.location),rotation_euler=list(o.rotation_euler),scale=list(o.scale))
    red=bpy.data.materials.new("Red");blue=bpy.data.materials.new("Blue")
    p=ob("ParentA",None,(2,-1,.3),(.25,-.1,.4),(1.2,.7,1.1))
    q=ob("ParentB",None,(-1,2,.5),(.1,.3,-.25),(.8,1.1,.9))
    def mesh(name,offset,other=False):
        m=bpy.data.meshes.new(name)
        m.from_pydata([(0,0,0),(1,.2,0),(.1,1,.4),(2,0,0),(2,1,.1)],[(3,4)],[(0,1,2)])
        m.update()
        for key,(t,d) in ATTRS.items():
            if key=="EdgeTag" and not other:continue
            if key=="FaceIndex" and other:continue
            a=m.attributes.new(key,t,d)
            for i,v in enumerate(a.data):
                if t=="FLOAT":v.value=offset+i*.5
                elif t=="BOOLEAN":v.value=i%2==0
                elif t=="INT":v.value=7
                elif t=="FLOAT_VECTOR":v.vector=(offset+i,1+i*.25,-i)
        for key in UVS:
            if key=="Detail" and not other:continue
            uv=m.uv_layers.new(name=key)
            for i,d in enumerate(uv.data):d.uv=(.1*i+offset*.01,.2*i)
        for key in COLORS:
            if key=="Accent" and not other:continue
            col=m.color_attributes.new(name=key,type="FLOAT_COLOR",domain="POINT")
            for i,d in enumerate(col.data):d.color=(.05*i,.1+offset*.01,.2,.6)
        no_material=(("--null-other" in sys.argv or "--null-other-implicit" in sys.argv) and other) or ("--null-active" in sys.argv and not other)
        if not no_material:
            m.materials.append(blue if other else red)
            if other:m.materials.append(red)
        if not (other and "--null-other-implicit" in sys.argv):m.polygons[0].material_index=0
        m.polygons[0].use_smooth=other
        return m
    a=ob("Active",mesh("AData",1),(1,.2,.3),(.1,.25,-.3),(1,.8,1.2));a.parent=p
    b=ob("Other",mesh("BData",6,True),(-.3,1,.8),(.2,-.4,.15),(.9,1.3,1));b.parent=q
    linked=ob("Linked",a.data, (8,0,0),(0,0,0),(1,1,1))
    def group(o,name,weights):
        g=o.vertex_groups.new(name=name)
        for i,w in weights:g.add([i],w,"REPLACE")
    group(a,"common",[(0,.25),(1,.5)]);group(a,"active",[(4,.9)])
    group(b,"common",[(2,.75)]);group(b,"other",[(3,.8)])
    if "--shape-keys" in sys.argv:
        for i,o in enumerate([a,b]):
            o.shape_key_add(name="Basis",from_mix=False)
            common=o.shape_key_add(name="Common",from_mix=False);common.data[0].co.x+=1.+i;common.value=.2+i*.3
            unique=o.shape_key_add(name="Active" if i==0 else "Other",from_mix=False);unique.data[1].co.z+=.5+i;unique.value=.3+i*.3
    for o,count in [(a,2),(b,3)]:
        ar=o.modifiers.new("Array","ARRAY");ar.count=count
    bpy.context.view_layer.update()
    def raw(o):
        m=o.data
        attrs=[]
        for key,(t,d) in ATTRS.items():
            a1=m.attributes.get(key)
            if a1 is None:continue
            vals=[list(v.vector) if t=="FLOAT_VECTOR" else v.value for v in a1.data]
            attrs.append(dict(name=key,domain=a1.domain,values={TYPES[t]:vals}))
        uv_layers=[]
        for key in UVS:
            layer=m.uv_layers.get(key)
            if layer:
                uv_layers.append(dict(name=key,face_corner_uvs=[[list(layer.data[i].uv) for i in f.loop_indices] for f in m.polygons]))
        vertex_colors={key:[list(d.color) for d in m.color_attributes[key].data] for key in COLORS if key in m.color_attributes}
        groups={g.name:[] for g in o.vertex_groups}
        for v in m.vertices:
            for g in v.groups:
                if g.group<len(o.vertex_groups):groups[o.vertex_groups[g.group].name].append([v.index,g.weight])
        shape_keys=[]
        if m.shape_keys:
            basis=m.shape_keys.key_blocks[0]
            for k in m.shape_keys.key_blocks[1:]:
                assert k.relative_key==basis
                shape_keys.append(dict(name=k.name,value=k.value,offsets=[list(p.co-basis.data[i].co) for i,p in enumerate(k.data)]))
        return dict(name=m.name,source_precision="F32",vertices=[list(v.co) for v in m.vertices],
            edges=[list(e.vertices) for e in m.edges],faces=[dict(vertices=list(f.vertices),material_index=f.material_index,smooth=f.use_smooth) for f in m.polygons],
            vertex_normals=[],face_normals=[],uv_layers=uv_layers,vertex_colors=vertex_colors,
            vertex_groups=[dict(name=k,weights=v) for k,v in groups.items()],custom_attributes=attrs,
            shape_keys=shape_keys,material_slots=[mat.name if mat else "" for mat in m.materials],regions=[],analytical_source=None)
    # Force raw edge order/attribute alignment from Blender, and actual local TRS.
    job=dict(parent_a=transform(p),parent_b=transform(q),active=transform(a),other=transform(b),active_mesh=raw(a),other_mesh=raw(b),id_mode=("--null-other" not in sys.argv and "--null-other-implicit" not in sys.argv and "--null-active" not in sys.argv),active_material_index_present=a.data.attributes.get("material_index") is not None,other_material_index_present=b.data.attributes.get("material_index") is not None)
    bpy.ops.object.select_all(action="DESELECT");a.select_set(True);b.select_set(True);bpy.context.view_layer.objects.active=a
    result=bpy.ops.object.join();assert result=={"FINISHED"}
    bpy.context.view_layer.update()
    out=raw(a);evaluated=a.evaluated_get(bpy.context.evaluated_depsgraph_get());me=evaluated.to_mesh()
    expected=dict(mesh=out,linked_vertices=len(linked.data.vertices),linked_same_data=(linked.data==a.data),
        active_modifiers=[m.name for m in a.modifiers],evaluated_vertices=len(me.vertices),
        parent=a.parent.name,active_world_matrix=[list(row) for row in a.matrix_world])
    evaluated.to_mesh_clear()
    print("CODEX_W2_JOIN_JSON="+json.dumps(dict(job=job,expected=expected),allow_nan=False))

def canonical(mesh):
    # Edge order is implementation-dependent; compare edge identity together with
    # edge-domain data. Sort named layers/groups, preserving face and corner order.
    result={k:mesh[k] for k in ["vertices","faces","material_slots","vertex_colors","shape_keys"]}
    edges=[tuple(sorted(e)) for e in mesh["edges"]]
    result["edges"]=sorted(edges)
    attrs={}
    for attr in mesh["custom_attributes"]:
        values=next(iter(attr["values"].values()))
        if attr["domain"]=="EDGE":values=[v for _,v in sorted(zip(edges,values))]
        attrs[attr["name"]]={"domain":attr["domain"],"type":next(iter(attr["values"])),"values":values}
    result["custom_attributes"]=attrs
    result["uv_layers"]={u["name"]:u["face_corner_uvs"] for u in mesh["uv_layers"]}
    result["vertex_groups"]={g["name"]:sorted(g["weights"]) for g in mesh["vertex_groups"]}
    return result

def main():
    parser=argparse.ArgumentParser();parser.add_argument("--reference-only",action="store_true");parser.add_argument("--shape-keys",action="store_true");parser.add_argument("--null-other",action="store_true");parser.add_argument("--null-active",action="store_true");parser.add_argument("--null-other-implicit",action="store_true");args=parser.parse_args()
    assert sum([args.shape_keys,args.null_other,args.null_active,args.null_other_implicit])<=1
    variant="_shapes" if args.shape_keys else "_null_other" if args.null_other else "_null_other_implicit" if args.null_other_implicit else "_null_active" if args.null_active else ""
    p=subprocess.run([str(BLENDER),"--background","--factory-startup","--python-exit-code","1","--python",__file__,"--","--reference"]+(["--shape-keys"] if args.shape_keys else ["--null-other"] if args.null_other else ["--null-other-implicit"] if args.null_other_implicit else ["--null-active"] if args.null_active else []),cwd=ROOT,capture_output=True,text=True,encoding="utf-8",check=True)
    ref=json.loads(next(l.split("=",1)[1] for l in p.stdout.splitlines() if l.startswith("CODEX_W2_JOIN_JSON=")))
    if args.reference_only:
        print("Blender join raw vertices",len(ref["expected"]["mesh"]["vertices"]),"evaluated",ref["expected"]["evaluated_vertices"],"linked",ref["expected"]["linked_vertices"])
        (ROOT/f"target/codex_w2_core/join{variant}_oracle.json").write_text(json.dumps(ref,indent=2),encoding="utf-8")
        return
    actual=json.loads(subprocess.run([str(EXE)],cwd=ROOT,input=json.dumps(ref["job"]),capture_output=True,encoding="utf-8",check=True).stdout)
    expected=ref["expected"]
    expected["mesh"]=canonical(expected["mesh"]);actual["mesh"]=canonical(actual["mesh"])
    checks=[]
    def walk(k,a,b):
        if isinstance(a,dict):
            if set(a)!=set(b):checks.append(dict(id=k,status="FAILED",expected=list(a),actual=list(b)));return
            for sub in a:walk(k+"."+sub,a[sub],b[sub])
        elif isinstance(a,(list,tuple)):
            if len(a)!=len(b):checks.append(dict(id=k,status="FAILED",expected=a,actual=b));return
            for i,(l,r) in enumerate(zip(a,b)):walk(k+f".{i}",l,r)
        else:
            ok=(abs(a-b)<=3e-6 if type(a) is float and type(b) in (float,int) else a==b)
            checks.append(dict(id=k,status=("EXACT_MATCH" if a==b else "NUMERICAL_MATCH") if ok else "FAILED",expected=a,actual=b))
    walk("join",expected,actual)
    report=dict(material_index_presence={"active":ref["job"]["active_material_index_present"],"other":ref["job"]["other_material_index_present"]},reference="Blender 5.2.2 d13f752e3b9c actual bpy.ops.object.join, raw source and shared active users",atol=3e-6,checks=checks,passed=sum(c["status"]!="FAILED" for c in checks),failed=sum(c["status"]=="FAILED" for c in checks))
    (ROOT/f"mapping/codex_w2_core_join{variant}_report.json").write_text(json.dumps(report,indent=2),encoding="utf-8")
    print(report["passed"],"/",len(checks),"join scalar checks")
    for item in checks:
        if item["status"]=="FAILED":print(item)
    raise SystemExit(bool(report["failed"]))
if __name__=="__main__":
    if "--reference" in sys.argv:reference()
    else:main()
