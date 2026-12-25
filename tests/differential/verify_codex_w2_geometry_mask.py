"""Blender actual sculpt mask_filter operators, no inferred frame or fake reference."""
import pathlib,tempfile,json,time,subprocess,sys,os
from codex_common import ROOT,HASH,blender
REFERENCE=r"""
modes=['SMOOTH','SHARPEN','GROW','SHRINK','CONTRAST_INCREASE','CONTRAST_DECREASE']
for mode in modes:
 for hidden in [False,True]:
    bpy.ops.wm.read_factory_settings(use_empty=True)
    p=[(x/3,y/2,0) for y in range(3)for x in range(4)]
    f=[(i,i+1,i+5,i+4)for y in range(2)for x in range(3)for i in [4*y+x]]
    m=bpy.data.meshes.new("grid");m.from_pydata(p,[],f);m.update()
    o=bpy.data.objects.new("grid",m);bpy.context.scene.collection.objects.link(o);o.select_set(True);bpy.context.view_layer.objects.active=o
    attr=m.attributes.new(".sculpt_mask","FLOAT","POINT")
    src=[((i*7+3)%11)/10 for i in range(len(p))]
    for i,x in enumerate(src):attr.data[i].value=x
    if hidden:
        hv=m.attributes.new(".hide_vert","BOOLEAN","POINT");hf=m.attributes.new(".hide_poly","BOOLEAN","FACE")
        hf.data[0].value=True;hv.data[0].value=True
    bpy.ops.ed.undo_push()
    bpy.ops.object.mode_set(mode='SCULPT')
    a=bpy.ops.sculpt.mask_filter(filter_type=mode,iterations=2,auto_iteration_count=False)
    bpy.ops.object.mode_set(mode='OBJECT')
    new=m.attributes.get(".sculpt_mask")
    vals=[v.value for v in new.data] if new else [0]*len(p)
    out[mode+('_hidden' if hidden else '')]=dict(result=list(a),source=src,values=vals,hidden=hidden,
      hidden_vert_actual=[v.value for v in m.attributes['.hide_vert'].data] if m.attributes.get('.hide_vert') else [],
      hidden_face_actual=[v.value for v in m.attributes['.hide_poly'].data] if m.attributes.get('.hide_poly') else [])
"""
def main():
 t=time.monotonic()
 with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='w2_mask_')as tmp:
    try:ref=blender(pathlib.Path(tmp),REFERENCE)
    except subprocess.CalledProcessError as e:
       (ROOT/'mapping/codex_w2_geometry_mask.json').write_text(json.dumps(dict(status='CONTEXT_REQUIRED',hash=HASH,blender_exit=e.returncode,limitations='Actual Blender sculpt mask_filter headless failed; no synthetic reference.'),indent=2))
       return 1
    if '--reference-only' in sys.argv:
        print({k:v['result'] for k,v in ref.items()})
        print(ref['SMOOTH_hidden'])
        return 0
    if '--hold-link' in sys.argv:input('Mask reference ready. Enter to build.')
    subprocess.run(['cargo','build','--profile','test','--offline','--target-dir','target/codex_w2_geometry','-p','aether_sculpt','--example','codex_w2_mask'],cwd=ROOT,check=True)
    a=json.loads(subprocess.check_output([ROOT/'target/codex_w2_geometry/debug/examples'/('codex_w2_mask'+('.exe' if os.name=='nt' else ''))],cwd=ROOT,text=True,encoding='utf8'))
 rows={}
 for k,b in ref.items():
    x=a[k];y=b['values'];e=max(abs(u-v) for u,v in zip(x,y))if len(x)==len(y)else None
    status='NUMERICAL_MATCH' if 'FINISHED'in b['result'] and e is not None and e<=1e-6 else 'FAILED'
    rows[k]=dict(status=status,max_abs_error=e,tolerance=1e-6,rust=x,blender=b)
 (ROOT/'mapping/codex_w2_geometry_mask.json').write_text(json.dumps(dict(blender='5.2.2 LTS',hash=HASH,seconds=time.monotonic()-t,prior_context_failure='Blender exit 3221225477 without undo_push; W108 undo initialization now exercised; genuine mask_filter operator results.',cases=rows),indent=2,allow_nan=False),encoding='utf8')
 print({k:(r['status'],r['max_abs_error']) for k,r in rows.items()});return int(any(r['status']=='FAILED' for r in rows.values()))
if __name__=='__main__':sys.exit(main())
