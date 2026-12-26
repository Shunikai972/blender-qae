"""MCP edit-mode vertex slide with a single explicitly selected destination."""
import argparse, hashlib, json, subprocess, tempfile
from pathlib import Path
from codex_common import ROOT, HASH, blender, compare
from verify_codex_w2_checked_geom_mcp import fixture_modal

BODY = """
import bmesh
for case in json.loads((D/'cases.json').read_text()):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.context.scene.cycles.use_adaptive_sampling=False
    src=case['source']
    m=bpy.data.meshes.new('Mesh')
    m.from_pydata(src['p'],[],src['f'])
    m.update()
    o=bpy.data.objects.new('Grid',m)
    bpy.context.scene.collection.objects.link(o)
    o.select_set(True)
    bpy.context.view_layer.objects.active=o
    bpy.context.tool_settings.mesh_select_mode=(True,False,False)
    bpy.ops.object.mode_set(mode='EDIT')
    bm=bmesh.from_edit_mesh(m)
    bm.verts.ensure_lookup_table()
    for seq in [bm.faces,bm.edges,bm.verts]:
        for item in seq:item.select_set(False)
    bm.verts[4].select_set(True)
    bm.select_history.add(bm.verts[4])
    bmesh.update_edit_mesh(m)
    area=next(a for a in bpy.context.window.screen.areas if a.type=='VIEW_3D')
    region=next(r for r in area.regions if r.type=='WINDOW')
    kwargs={k:v for k,v in case['params'].items() if k not in ('rails','active_vertex')}
    with bpy.context.temp_override(area=area,region=region):
        result=bpy.ops.transform.vert_slide(**kwargs)
    assert result=={'FINISHED'}
    bpy.ops.object.mode_set(mode='OBJECT')
    out[case['id']]=dict(p=[list(v.co) for v in m.vertices],f=[list(x.vertices) for x in m.polygons],
        selected_vertices=[list(v.co) for v in m.vertices if v.select],
        selected_edges=[[list(m.vertices[i].co) for i in e.vertices] for e in m.edges if e.select])
"""

def fixtures():
    src=dict(p=[[x,y,0.] for y in (0.,1.,2.) for x in (0.,1.,3.)],
             f=[[i,i+1,i+4,i+3] for i in (0,1,3,4)])
    for name,value,even,flip,clamp in [
        ('quarter',.25,False,False,True),('negative',-.3,False,False,True),
        ('signed',-.3,False,False,False),('clamped',1.5,False,False,True),
        ('extrapolated',1.5,False,False,False),('even',.4,True,False,True),
        ('flipped',.4,True,True,True),('even_signed',-.2,True,True,False)]:
        row=fixture_modal(dict(id='vert_slide',source=src))
        row['id']=name
        row['params'].update(value=value,rails={'4':[5,None]},active_vertex=4,
                             use_even=even,flipped=flip,use_clamp=clamp)
        yield row

def main():
    parser=argparse.ArgumentParser()
    parser.add_argument('--binary',type=Path,default=ROOT/'target/codex_w2_operators/debug/examples/codex_w2_operators.exe')
    binary=parser.parse_args().binary.resolve()
    rows=list(fixtures())
    with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='mcp_slide_') as td:
        d=Path(td)
        (d/'cases.json').write_text(json.dumps(rows))
        ref=blender(d,BODY)
    run=subprocess.run([binary],cwd=ROOT,input=json.dumps({'checked_geom_fixtures':rows}),
                       capture_output=True,text=True,check=True)
    native=json.loads(run.stdout)
    assert len(native)==len(rows)==len(ref)
    cases={}
    for row,r in zip(rows,native):
        k=row['id']
        assert r['id']==k
        e=compare(r['final'],ref[k])
        ok=(not r['reply']['isError'] and r['reply']['structuredContent']['status']=='FINISHED'
            and r['undo'] and r['redo'] and e<=1e-6 and r['initial']['p']==row['source']['p'])
        status=('EXACT_MATCH' if e==0 else 'NUMERICAL_MATCH') if ok else 'FAILED'
        cases[k]=dict(status=status,fixture=row,blender=ref[k],native=r,tolerance=1e-6,max_abs_error=e if e<=1e100 else None)
        print(k,status,e)
    failed=sum(x['status']=='FAILED' for x in cases.values())
    report=dict(blender='5.2.2 LTS',hash=HASH,native_sha256=hashlib.sha256(binary.read_bytes()).hexdigest(),
                cases=cases,passed=len(rows)-failed,failed=failed,
                scope='One selected grid vertex, explicit positive destination, no snapping, no UV adjustment. Ordered faces/positions, selected geometry and native undo/redo.')
    (ROOT/'mapping/codex_w2_mcp_vertex_slide_report.json').write_text(json.dumps(report,indent=2,allow_nan=False))
    return int(bool(failed))

if __name__=='__main__':raise SystemExit(main())
