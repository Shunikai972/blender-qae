"""Source orientation trial vs production on identical torus and Blender results."""
import json, tempfile,pathlib,subprocess,sys,os,time
from codex_common import ROOT,HASH,blender
from verify_codex_w2_geometry_quad import REFERENCE,METRICS,measure
def main():
 t=time.monotonic();exe=ROOT/'target/codex_w2_geometry/debug/examples'/('codex_quad_advanced'+('.exe' if os.name=='nt'else ''))
 trial=exe.with_name('codex_w2_quad_orientation'+('.exe' if os.name=='nt'else ''))
 with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='w2_torus_orient_')as tmp:
  d=pathlib.Path(tmp);ref=blender(d,'CASES={"torus":240}\n'+REFERENCE);p=d/'cases.json'
  old=measure(d,p,exe,ref)
  if '--hold-link'in sys.argv:input('Reference and old native ready. Enter to build.')
  subprocess.run(['cargo','build','--profile','test','--offline','--target-dir','target/codex_w2_geometry','-p','aether_geometry','--example','codex_quad_advanced','--example','codex_w2_quad_orientation'],cwd=ROOT,check=True)
  sampled=measure(d,p,trial,ref);current=measure(d,p,exe,ref)
 a=old['torus']['rust'];b=sampled['torus']['rust'];c=current['torus']['rust'];reference=current['torus']['reference']
 before=dict(source=current['torus']['source'],previous=a,orientation_trial=b,production=c,blender=reference)
 status='PARTIAL' if c.get('estimated_reversed_faces',1)>0 else 'QUALITY_COMPARISON'
 row=dict(blender='5.2.2 LTS',hash=HASH,status=status,seconds=time.monotonic()-t,acceptance='Fewer opposing nearest-source normals without increased face-budget delta, bidirectional Hausdorff, area/volume error, aspect mean/P95/max; production reverts to previous on conflict.',measurements=before)
 (ROOT/'mapping/codex_w2_geometry_torus_orientation.json').write_text(json.dumps(row,indent=2,allow_nan=False),encoding='utf8')
 for key,x in [('previous',a),('trial',b),('production',c),('Blender',reference)]:print(key,x.get('faces'),x.get('estimated_reversed_faces'),x.get('aspect_p95'),x.get('hausdorff_from_source'),x.get('error'))
 return 0
if __name__=='__main__':sys.exit(main())
