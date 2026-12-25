"""Native asset ID/type/all-tags filtering over authentic Blender asset metadata.
Blender's background bpy has no Asset Browser filter API; the reference filter
is the pinned ED_asset_filter.cc predicate on bpy-created actual metadata.
Unicode query and catalog subtree are AETHER-only additions."""
import argparse,json,pathlib,subprocess,sys
ROOT=pathlib.Path(__file__).resolve().parents[2]
BLENDER=pathlib.Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
EXE=ROOT/"target/codex_w2_core/debug/examples/codex_w2_assets.exe"
def reference():
    import bpy
    assert bpy.app.version==(5,2,2) and bpy.app.build_hash.decode().startswith("d13f752e3b9c")
    bpy.ops.wm.read_factory_settings(use_empty=True)
    s=bpy.context.scene
    entries=[]
    known={"11111111-1111-1111-1111-111111111111":"Props/Chairs","22222222-2222-2222-2222-222222222222":"Materials/Stone"}
    def asset(name,typ,tags,catalog):
        a=bpy.data.objects.new(name,None) if typ=="OBJECT" else bpy.data.materials.new(name)
        if typ=="OBJECT":s.collection.objects.link(a)
        a.asset_mark()
        md=a.asset_data
        for tag in tags:md.tags.new(tag)
        md.description=name+" metadata"
        if catalog:md.catalog_id=catalog
        entries.append(dict(id=name,name=a.name,datablock_type=typ,catalog_path=known.get(md.catalog_id,"") if not catalog or catalog in known else "Missing/Path",description=md.description,tags=[t.name for t in md.tags],source_file="fixture.blend"))
    asset("Chaise bleue","OBJECT",["Wood","Chair"],next(iter(known)))
    asset("Chaise rouge","OBJECT",["Chair","wood"],next(iter(known)))
    asset("Pierre café","MATERIAL",["Stone","Earth"],list(known)[1])
    asset("Banc","OBJECT",["Wood"],None)
    asset("Métal brut","MATERIAL",["metal"],"aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")
    queries=[
        dict(datablock_types=[],required_tags=[],query="",catalog_prefix=None),
        dict(datablock_types=["OBJECT"],required_tags=["Wood","Chair"],query="",catalog_prefix=None),
        dict(datablock_types=["MATERIAL"],required_tags=["Wood"],query="",catalog_prefix=None),
        dict(datablock_types=[],required_tags=["wood"],query="",catalog_prefix=None),
        dict(datablock_types=[],required_tags=[],query="PIERRE CAFÉ",catalog_prefix="Materials"),
        dict(datablock_types=["OBJECT"],required_tags=[],query="chaise",catalog_prefix="Props"),
    ]
    outputs=[]
    for f in queries:
        visible=[]
        for a in sorted(entries,key=lambda a:a["id"]):
            if f["datablock_types"] and a["datablock_type"] not in f["datablock_types"]:continue
            if any(tag not in a["tags"] for tag in f["required_tags"]):continue
            prefix=f["catalog_prefix"]
            path=a["catalog_path"]
            if prefix and path!=prefix and not path.startswith(prefix+"/"):continue
            searchable=" ".join([a["name"],a["description"],path,*a["tags"]]).lower()
            if any(word not in searchable for word in f["query"].lower().split()):continue
            visible.append(a)
        paths={};unassigned=[];tree=set()
        for a in visible:
            path=a["catalog_path"]
            if not path or path not in known.values():unassigned.append(a["id"]);continue
            paths.setdefault(path,[]).append(a["id"])
            parts=path.split("/")
            tree.update("/".join(parts[:i]) for i in range(1,len(parts)+1))
        outputs.append(dict(assets=[a["id"] for a in visible],gallery=dict(paths=paths,unassigned=unassigned,tree=sorted(tree))))
    print("CODEX_W2_ASSET_JSON="+json.dumps(dict(request=dict(assets=entries,queries=queries,known_paths=sorted(known.values())),expected=outputs),ensure_ascii=True))
def main():
    parser=argparse.ArgumentParser();parser.add_argument("--reference-only",action="store_true");args=parser.parse_args()
    p=subprocess.run([str(BLENDER),"--background","--factory-startup","--python-exit-code","1","--python",__file__,"--","--reference"],cwd=ROOT,capture_output=True,text=True,encoding="utf-8",check=True)
    ref=json.loads(next(l.split("=",1)[1] for l in p.stdout.splitlines() if l.startswith("CODEX_W2_ASSET_JSON=")))
    if args.reference_only:print("Asset fixtures",len(ref["request"]["assets"]),"queries",len(ref["expected"]));return
    actual=json.loads(subprocess.run([str(EXE)],cwd=ROOT,input=json.dumps(ref["request"]),capture_output=True,encoding="utf-8",check=True).stdout)
    cases=[dict(id=i,expected=a,actual=b,status="EXACT_MATCH" if a==b else "FAILED") for i,(a,b) in enumerate(zip(ref["expected"],actual))]
    assert len(cases)==len(ref["expected"])==len(actual)
    report=dict(reference="Pinned ED_asset_filter.cc type/all-tag predicate over actual bpy metadata; Unicode query/gallery additional AETHER semantics",checks=cases,passed=sum(c["status"]=="EXACT_MATCH" for c in cases),failed=sum(c["status"]=="FAILED" for c in cases))
    (ROOT/"mapping/codex_w2_core_assets_report.json").write_text(json.dumps(report,indent=2,ensure_ascii=False),encoding="utf-8")
    print(report["passed"],"/",len(cases),"asset filter/index checks")
    raise SystemExit(bool(report["failed"]))
if __name__=="__main__":
    if "--reference" in sys.argv:reference()
    else:main()
