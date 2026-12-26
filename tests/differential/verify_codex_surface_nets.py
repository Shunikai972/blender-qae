"""Blender 5.2.2 GN PointsToSDFGrid -> GridToMesh against Rust Surface Nets.
Run from project via Python 3, with Cargo already configured offline.
"""
import json
import math
import os
from collections import Counter
from pathlib import Path
import subprocess
import tempfile

ROOT=Path(__file__).resolve().parents[2]
BLENDER=Path(r'C:\Program Files\Blender Foundation\Blender 5.2\blender.exe')
OUT=ROOT/'mapping/codex_surface_nets_parity_report.json'
VOXEL=0.125
# Deliberately compare an independent polygonizer. Identical sample positions,
# closed topology is exact; placement anywhere within one voxel is not bitwise parity.
POSITION_TOLERANCE=VOXEL
SCRIPT=r"""
import bpy,json
for frame,(second,radius) in enumerate([((1,1,1),.25),((1,1,0),.25),((3,1,1),2.125)],1):
    bpy.context.scene.frame_set(frame)
    mesh=bpy.data.meshes.new("particles")
    mesh.from_pydata([(0,0,0),tuple(x*.125 for x in second)],[],[])
    ob=bpy.data.objects.new("particles",mesh)
    bpy.context.scene.collection.objects.link(ob)
    tree=bpy.data.node_groups.new('surface','GeometryNodeTree')
    for io in ['INPUT','OUTPUT']:
        tree.interface.new_socket(name="Geometry",in_out=io,socket_type='NodeSocketGeometry')
    ob.modifiers.new('surface','NODES').node_group=tree
    src=tree.nodes.new('NodeGroupInput');dst=tree.nodes.new('NodeGroupOutput')
    sphere=tree.nodes.new('GeometryNodePointsToSDFGrid'); surface=tree.nodes.new('GeometryNodeGridToMesh')
    sphere.inputs['Radius'].default_value=radius*.125
    sphere.inputs['Voxel Size'].default_value=.125
    surface.inputs['Threshold'].default_value=0.;surface.inputs['Adaptivity'].default_value=0.
    tree.links.new(src.outputs['Geometry'],sphere.inputs[0]);tree.links.new(sphere.outputs[0],surface.inputs[0])
    tree.links.new(surface.outputs[0],dst.inputs[0]);ev=ob.evaluated_get(bpy.context.evaluated_depsgraph_get())
    result=ev.to_mesh()
    try:
        print('CODEX_SURFACE '+json.dumps({'build':bpy.app.build_hash.decode(),'version':bpy.app.version_string,'frame':frame,'verts':[list(v.co) for v in result.vertices],'faces':[list(p.vertices) for p in result.polygons]}))
    finally:ev.to_mesh_clear()
"""

def metrics(mesh):
    points=mesh['verts']; faces=mesh['faces']
    edges=Counter();adj=[set() for _ in points]
    for f in faces:
        for i,a in enumerate(f):
            b=f[(i+1)%len(f)];edges[tuple(sorted((a,b)))]+=1;adj[a].add(b);adj[b].add(a)
    islands=0;seen=set()
    for i in range(len(points)):
        if i in seen:continue
        islands+=1;todo=[i]
        while todo:
            p=todo.pop()
            if p not in seen:seen.add(p);todo.extend(adj[p]-seen)
    return dict(components=islands,euler=len(points)-len(edges)+len(faces),non_two_incident=sum(n!=2 for n in edges.values()),loose=sum(not a for a in adj))

def directed(aa,bb):
    return max(min(math.dist(p,q) for q in bb) for p in aa)

def main():
    tmp=None
    try:
        with tempfile.NamedTemporaryFile('w',dir=ROOT/'tests',prefix='codex_surface_',suffix='.py',encoding='utf-8',delete=False) as f:
            tmp=Path(f.name);f.write(SCRIPT)
        line=subprocess.check_output([str(BLENDER),'--background','--factory-startup','--python-exit-code','1','--python',str(tmp)],cwd=ROOT,text=True,errors='replace')
    finally:
        if tmp:tmp.unlink(missing_ok=True)
    ref=[json.loads(s[len('CODEX_SURFACE '):]) for s in line.splitlines() if s.startswith('CODEX_SURFACE ')]
    assert len(ref)==3 and all(r['build']=='d13f752e3b9c' and r['version']=='5.2.2 LTS' for r in ref)
    cmd=['cargo','run','--locked','--offline','-j','1','--target-dir','target/codex_geom_phys','-p','aether_volumes','--example','codex_surface_nets']
    p=subprocess.run(cmd,cwd=ROOT,capture_output=True,text=True,errors='replace',check=True)
    rust=[json.loads(s) for s in p.stdout.splitlines() if s.strip()]
    cases=[]
    for i,(r,b) in enumerate(zip(rust,ref,strict=True)):
        rm,bm=metrics(r),metrics(b)
        topo=rm==bm and rm['non_two_incident']==0 and rm['loose']==0
        err=max(directed(r['verts'],b['verts']),directed(b['verts'],r['verts'])) if b['verts'] and r['verts'] else None
        cases.append(dict(frame=i+1,rust_counts=[len(r['verts']),len(r['faces'])],blender_counts=[len(b['verts']),len(b['faces'])],
                    rust_topology=rm,blender_topology=bm,exact_topology=topo,vertex_hausdorff_m=err,tolerance_m=POSITION_TOLERANCE,
                    status='PASS' if topo and err is not None and err<=POSITION_TOLERANCE else 'FAIL'))
    passed=sum(c['status']=='PASS' for c in cases);warnings=[x for x in p.stderr.splitlines() if x.lstrip().startswith('warning:')]
    report=dict(build=ref[0]['build'],version=ref[0]['version'],cases=cases,passed=passed,failed=len(cases)-passed,voxel_size_m=VOXEL,cargo_warnings=warnings,
                scope='Closed topology invariants and vertex sets, not identical polygon ordering or all OpenVDB cases.')
    OUT.write_text(json.dumps(report,indent=2),encoding='utf-8')
    print(json.dumps(report));return int(passed!=len(cases) or bool(warnings))
if __name__=='__main__':raise SystemExit(main())

