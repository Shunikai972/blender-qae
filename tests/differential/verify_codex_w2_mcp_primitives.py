"""MCP mesh creation against Blender 5.2.2 object-mode bpy operators."""
import json, tempfile, subprocess, hashlib, argparse, math
from pathlib import Path
from codex_common import ROOT, HASH, blender, compare

def fixtures():
    variants = dict(
        cube=[dict(size=3.5)],plane=[dict(size=1.25)],
        grid=[dict(size=3.,x_subdivisions=3,y_subdivisions=2),dict(size=0.75,x_subdivisions=1,y_subdivisions=4)],
        circle=[dict(vertices=5,radius=1.25,fill_type=f) for f in ('NOTHING','NGON','TRIFAN')],
        cone=[dict(vertices=5,radius1=1.25,radius2=t,depth=1.75,end_fill_type=f)
              for f in ('NOTHING','NGON','TRIFAN') for t in (0.,0.5)],
        cylinder=[dict(vertices=5,radius=1.25,depth=1.75,end_fill_type=f) for f in ('NOTHING','NGON','TRIFAN')],
        uv_sphere=[dict(segments=5,ring_count=4,radius=1.25),dict(segments=8,ring_count=6,radius=0.5)],
        ico_sphere=[dict(subdivisions=i,radius=1.25) for i in (1,2,3,4)],
        torus=[dict(major_segments=5,minor_segments=4,major_radius=1.25,minor_radius=0.375)]
    )
    cases=[]
    for kind,params in variants.items():
        for j,p in enumerate([{},*params,dict(params[0],calc_uvs=False,location=[0.25,-1.,2.],rotation=[0.2,0.5,-0.75])]):
            if kind=="torus" and "calc_uvs" in p:p["generate_uvs"]=p.pop("calc_uvs")
            cases.append(dict(id=f'{kind}.{j}',op=f'mesh.primitive_{kind}_add',params=p))
    return cases

BODY="""
for case in json.loads((D/'cases.json').read_text()):
    op=getattr(bpy.ops.mesh,case['op'].split('.')[1])
    assert op(**case['params'])=={'FINISHED'}
    obj=bpy.context.object
    m=obj.data
    out[case['id']]=dict(name=obj.name,location=list(obj.location),rotation=list(obj.rotation_euler),
        scale=list(obj.scale),verts=[list(v.co) for v in m.vertices],edges=[list(e.vertices) for e in m.edges],
        faces=[list(f.vertices) for f in m.polygons],smooth=[f.use_smooth for f in m.polygons],
        uv={uv.name:[[list(uv.data[j].uv) for j in f.loop_indices] for f in m.polygons] for uv in m.uv_layers})
    bpy.data.objects.remove(obj,do_unlink=True)
    bpy.data.meshes.remove(m)
"""

def oracle(cases):
    with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='mcp_primitive_') as td:
        d=Path(td)
        (d/'cases.json').write_text(json.dumps(cases))
        return blender(d,"bpy.ops.wm.read_factory_settings(use_empty=True)\nbpy.context.scene.cycles.use_adaptive_sampling=False\n"+BODY)

