"""Application contracts with live Blender, JSON persistence and both MCP transports."""
import json
import subprocess
import tempfile
from pathlib import Path
from live_blender import ROOT, live, report
from mcp_transport import exercise
from shader129 import shader_checks

PROBE = r"""
import aud, bmesh, numpy as np
from pathlib import Path
from mathutils.bvhtree import BVHTree
bpy.ops.wm.read_factory_settings(use_empty=True)
def box(name, dims, z):
    bpy.ops.mesh.primitive_cube_add(size=2,location=(0,0,z))
    obj=bpy.context.object
    obj.name=name
    obj.dimensions=dims
    bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
    return obj

a=box('Lower',(2,4,6),0)
b=box('Upper<&>',(2,2,2),6)
for ob, (oid,mid) in zip([a,b], ids):
    ob['aether_id']=oid
    ob.data['aether_id']=mid
m=a.data
v=m.vertices
def endpoints(e):
    return [v[i].co for i in e.vertices]
def length(e):
    x,y=endpoints(e)
    return (y-x).length
p=m.polygons
bm=bmesh.new()
bm.from_mesh(m)
out=dict(volume=bm.calc_volume(signed=True), area=sum(f.area for f in p))
bm.free()
out['matches']=[
    sum(length(e)>3 for e in m.edges),
    sum(sum(c.x for c in endpoints(e))==2 and length(e)==4 for e in m.edges),
    sum(x.co.z>0 and x.co.x<0 for x in v),
    sum(f.area>10 for f in p),
    sum(f.normal.z>.99 for f in p),
    sum(len(f.vertices)==4 and f.material_index==0 and f.normal.y!=0 for f in p),
    sum(f.normal.y>=0 and f.center.y<0 for f in p),
    sum((b.matrix_world@x.co).z>=7 for x in b.data.vertices)]
def relation(a,b):
    def geom(ob):
        points=[ob.matrix_world@v.co for v in ob.data.vertices]
        return BVHTree.FromPolygons(points,[list(f.vertices) for f in ob.data.polygons]),[p.z for p in points]
    ta,za=geom(a)
    tb,zb=geom(b)
    if ta.overlap(tb):return 'intersecting'
    return 'below' if max(za)<min(zb) else 'other'
out['relation']=relation(a,b)
out['rows']=[[ob.name,list(ob.location),list(ob.dimensions),len(ob.data.vertices),len(ob.data.polygons)] for ob in (a,b)]
a.name='Renamed'
bpy.ops.wm.save_as_mainfile(filepath=str(folder/'state.blend'))
bpy.ops.ed.undo_push(message="before")
b.location.z=2.5
bpy.context.view_layer.update()
out['moved']=relation(a,b)
bpy.ops.ed.undo_push(message="moved")
bpy.ops.ed.undo()
out["history"]=[list(bpy.data.objects['Upper<&>'].location)]
bpy.ops.ed.redo()
out["history"].append(list(bpy.data.objects['Upper<&>'].location))
bpy.ops.wm.open_mainfile(filepath=str(folder/'state.blend'),load_ui=False,use_scripts=False)
reopened=[bpy.data.objects[n] for n in ('Renamed','Upper<&>')]
out['ids']=[[o['aether_id'],o.data['aether_id']] for o in reopened]
out['restored']=[list(o.location) for o in reopened]
bpy.ops.mesh.primitive_cube_add(size=2.5,location=(1,-2,3))
c=bpy.context.object
out['cube']=dict(center=list(c.location),dimensions=list(c.dimensions))
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.wm.fbx_import(filepath=str(folder/'poly.fbx'))
m=next(o.data for o in bpy.context.scene.objects if o.type=='MESH')
out['poly']=[len(m.vertices),len(m.edges),[list(f.vertices) for f in m.polygons]]
snd=aud.Sound.file(str(folder/'pcm.wav'))
out['specs']=list(snd.specs)
samples=np.asarray(snd.data()).reshape(-1,2)
out['rms']=[float(np.sqrt(np.mean(block**2))) for block in np.split(samples,4)]+[0.]
bpy.ops.wm.open_mainfile(filepath=str(folder/'bevel.blend'),load_ui=False,use_scripts=False)
cube=bpy.data.objects['DemoCube']
def dump(m):
    return [[list(v.co) for v in m.vertices],[list(e.vertices) for e in m.edges],[list(f.vertices) for f in m.polygons]]
out['bridge']=[dump(cube.data),dump(cube.evaluated_get(bpy.context.evaluated_depsgraph_get()).data)]
print('RESULT:'+json.dumps(out))
"""


def verify(folder, r):
    import html
    ref = live(f"from pathlib import Path\nfolder=Path({str(folder)!r})\nids={r['ids']!r}\n"+PROBE)
    state = json.loads((folder/"state.json").read_text(encoding="utf8"))
    before = state["semantics"]
    after = r["moved"]
    panel = (folder/"panel.html").read_text(encoding="utf8")
    rows = []
    for name, pos, dimensions, nv, nf in ref["rows"]:
        row = "<td>{}</td><td>{}</td><td>{}v / {}f</td><td>{}v / {}f</td><td>{} m</td>".format(
            html.escape(name), ", ".join(f"{n:.3f}" for n in pos), nv, nf, nv, nf,
            "×".join(f"{n:.3f}" for n in dimensions))
        rows.append(row in panel)
    # JSON via serde_json::Value widens f32 to f64. Compare the stored f32 bits.
    import struct
    def roles(graph):
        return {key:(role,source,struct.pack("<f",value)) for key,(role,source,value) in graph["roles"].items()}

    def proven(graph, expected):
        rel, = graph["relations"]
        return (rel["relation"] == expected and rel["evidence"] and rel["confidence"] == 1
                and rel["provenance"] == "mathematically_inferred")
    def mesh(m):
        return [m["vertices"], m["edges"], [f["vertices"] for f in m["faces"]]]
    bridge = r["bridge"]
    snap, = bridge["objects"]
    geo = [mesh(snap[k]) for k in ("source_mesh","evaluated_mesh")]
    rms = [x[1] for x in r["pcm"]]
    err = max(abs(a-b) for a,b in zip(rms,ref["rms"],strict=True))
    wav = (folder/"pcm.wav").read_bytes()
    fbx = (folder/"poly.fbx").read_text(encoding="utf8")
    stdio, http = exercise(False), exercise(True)
    ids = r["ids"]
    locations = [o["transform"]["location"] for o in state["objects"].values()]
    poly = ref["poly"]
    return {
        "core.persistent_ids": (ids==ref["ids"] and len({i for pair in ids for i in pair})==4,
            dict(ids=ids, next=r["next"], blender_custom_properties=ref["ids"])),
        "geometry.ir": (r["matches"]==ref["matches"] and r["metric"]["surface_area_m2"]==ref["area"]
            and r["metric"]["signed_volume_m3"]==ref["volume"],
            dict(counts=r["matches"], blender=ref["matches"], area=ref["area"],volume=ref["volume"])),
        "semantics.scene_graph": (proven(before,ref["relation"]) and proven(after,ref["moved"])
            and roles(before)==roles(after) and any(p=="model_estimated" and 0<=c<1 for _,p,c in before["roles"].values()),
            dict(before=ref["relation"],after=ref["moved"],roles=before["roles"])),
        "scene.transactions_undo": (locations==ref["restored"] and r["history"]==ref["history"] and ref["moved"]!=ref["relation"],
            dict(undo_redo=r["history"],restored=locations, canonical_bytes=r["bytes"], blender=ref["restored"])),
        "compat.bpy_safe_parser": (r["cube"]["center"]==ref["cube"]["center"]
            and r["cube"]["dimensions_m"]==ref["cube"]["dimensions"],ref["cube"]),
        "ui.ai_supervision_panel": (all(rows) and "Upper<&>" not in panel and ref["relation"].title() in panel
            and "MathematicallyInferred" in panel, dict(rows=rows, relation=ref["relation"])),
        "io.fbx_ascii_export": ("FBXVersion: 7400" in fbx and poly[:2]==[5,5] and
            poly[2] in ([[0,1,2,3,4]],[[4,3,2,1,0]]),dict(imported=poly)),
        "audio.pcm_wav_lipsync": (wav[:4]==b"RIFF" and wav[8:12]==b"WAVE"
            and int.from_bytes(wav[4:8],"little")==len(wav)-8 and ref["specs"]==[8000,2] and err<4e-5,
            dict(specs=ref["specs"],rms=rms,blender=ref["rms"],max_error=err)),
        "bridge.blender_python_adapter": (geo==ref["bridge"] and geo[0]!=geo[1] and bridge["build_hash"]=="d13f752e3b9c",
            dict(topology=[list(map(len,m)) for m in geo],backend=bridge["backend"])),
        "mcp.server_stdio_http": (stdio==http and all(http[k]==v for k,v in ref["cube"].items()),
            dict(stdio=stdio,http=http,blender=ref["cube"])),
    }


if __name__=="__main__":
    if not __debug__:
        raise RuntimeError("Run without -O so contract checks are active")
    subprocess.run(["cargo","build","--quiet","-p","aether_cli","--bin","aether","--features","vulkan"],cwd=ROOT,check=True)
    with tempfile.TemporaryDirectory(dir=ROOT/"tests") as tmp:
        output = subprocess.check_output(["cargo","run","--quiet","-p","aether_cli","--example","wave129","--",tmp],cwd=ROOT)
        checks=verify(Path(tmp),json.loads(output))
        checks.update(shader_checks(Path(tmp)))
    report(129,checks)
