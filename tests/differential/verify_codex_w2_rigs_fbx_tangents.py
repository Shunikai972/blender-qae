"""FBX rich source curves vs pinned ufbx C oracle; separate real Blender TRS projection."""
from pathlib import Path
import argparse, datetime, hashlib, json, math, os, struct, subprocess, sys, tempfile, time
ROOT=Path(__file__).resolve().parents[2]
REPORT=ROOT/'mapping/codex_w2_rigs_fbx_tangents_report.json'
TARGET=ROOT/'target/codex_w2_rigs'
UFBX=ROOT/'upstream/blender/extern/ufbx'
BLENDER=Path(os.environ.get('AETHER_BLENDER',r'C:\Program Files\Blender Foundation\Blender 5.2\blender.exe'))
HASH='d13f752e3b9c4f8c261cda552b1021f8bcc0382c'
def fixture(src,dst,negative=False):
 """Author the actual 7.4 binary key arrays while retaining the native writer's model."""
 def read_node(raw,i):
  end,count,plen,ls=struct.unpack_from('<IIIB',raw,i)
  if end==0:return None,i+13
  name=raw[i+13:i+13+ls];i+=13+ls
  props=raw[i:i+plen];i+=plen;children=[]
  while i<end:
   child,i=read_node(raw,i)
   if child is None:break
   children.append(child)
  assert i==end
  return [name,count,props,children],i
 def encode(n,start):
  name,count,p,children=n
  buf=bytearray(struct.pack('<IIIB',0,count,len(p),len(name))+name+p)
  for c in children:buf.extend(encode(c,start+len(buf)))
  if children:buf.extend(bytes(13))
  struct.pack_into('<I',buf,0,start+len(buf));return buf
 def s(v):return b'S'+struct.pack('<I',len(v))+v
 def iarray(v):return b'i'+struct.pack('<III',len(v),0,4*len(v))+struct.pack('<%di'%len(v),*v)
 def farray_bytes(v):assert len(v)%4==0;return b'f'+struct.pack('<III',len(v)//4,0,len(v))+v
 def weighted(slope_right,next_slope_left,w_r,w_l):return struct.pack('<ffIf',slope_right,next_slope_left,w_r|(w_l<<16),0.)
 raw=src.read_bytes();assert raw[:23]==b'Kaydara FBX Binary  \x00\x1a\x00' and struct.unpack_from('<I',raw,23)[0]==7400
 top=[];i=27
 while True:
  n,i=read_node(raw,i)
  if n is None:break
  top.append(n)
 objs=next(n for n in top if n[0]==b'Objects')[3]
 cs=next(n for n in top if n[0]==b'Connections')[3]
 names={}
 for c in cs:
  if c[2].startswith(s(b'OP')+b'L') and any(c[2].endswith(s(q)) for q in (b'd|X',b'd|Y',b'd|Z')):
   ix=len(s(b'OP'))+1
   names[struct.unpack_from('<q',c[2],ix)[0]]=c[2][-1:]
 assert set(names.values())=={b'X',b'Y',b'Z'}
 # user broken weighted, autoclamp/time independence, and TCB, with real RLE.
 wf=0x8|0x400|0x800|0x1000000|0x2000000
 x_data=[weighted(7.5,-4.25,2137,4521),weighted(-1.3,5.25,4000,2850),weighted(4.7,-9.6,3600,2400),weighted(0.,0.,3333,3333)]
 y_flag=[0x8|0x100|0x1000|0x2000,0x8|0x100|0x2000,0x8|0x100|0x4000,0x8|0x100|0x2000]
 y_data=[struct.pack('<4f',0.,0.,0.,0.) for _ in range(4)]
 zf=0x8|0x200
 z_data=[struct.pack('<4f',.12,-.2,.35,0.),struct.pack('<4f',-.1,.25,-.2,0.),struct.pack('<4f',-.1,.25,-.2,0.),struct.pack('<4f',.33,-.15,.42,0.)]
 expected={b'X':([wf]*4,x_data,[1,1,1,1]),b'Y':(y_flag,y_data,[1,1,1,1]),b'Z':([zf]*3,[z_data[0],z_data[1],z_data[3]],[1,2,1])}
 for c in objs:
  if c[0]!=b'AnimationCurve':continue
  assert c[2][0]==ord('L');axis=names[struct.unpack_from('<q',c[2],1)[0]]
  fl,rows,counts=expected[axis]
  if negative and axis==b'X':rows=rows[:-1]
  patches={b'KeyAttrFlags':iarray(fl),b'KeyAttrDataFloat':farray_bytes(b''.join(rows)),b'KeyAttrRefCount':iarray(counts)}
  for n in c[3]:
   if n[0] in patches:assert n[1]==1;n[2]=patches.pop(n[0])
  assert not patches
 gp=next(n for n in next(n for n in top if n[0]==b'GlobalSettings')[3] if n[0]==b'Properties70')[3]
 matches=[n for n in gp if n[2].startswith(s(b'FrontAxisSign'))]
 assert len(matches)==1 and matches[0][2][-5:]==b'I'+struct.pack('<i',1)
 matches[0][2]=matches[0][2][:-4]+struct.pack('<i',-1) # isolated fixture, not legacy writer change
 out=bytearray(raw[:27])
 for n in top:out.extend(encode(n,len(out)))
 out.extend(bytes(13));out.extend(raw[i:])
 dst.write_bytes(out)

ORACLE=r"""
import bpy,json,sys
from pathlib import Path
assert bpy.app.version[:3]==(5,2,2) and bpy.app.build_hash.startswith(b'd13f752e3b9c')
d=Path(sys.argv[-1]);bpy.ops.wm.read_factory_settings(use_empty=True)
sc=bpy.context.scene
assert bpy.ops.wm.fbx_import(filepath=str(d/'curves.fbx'),anim_offset=1.)=={'FINISHED'}
ob=bpy.data.objects['CurveMesh'];act=ob.animation_data.action;slot=ob.animation_data.action_slot
cb=act.layers[0].strips[0].channelbag(slot)
loc=[next(c for c in cb.fcurves if c.data_path=='location' and c.array_index==i) for i in range(3)]
keys=[[list(k.co)+[k.interpolation] for k in c.keyframe_points] for c in loc]
assert len(keys)==3 and all([x[0] for x in k]==[1.,5.,11.,19.] and all(x[2]=='LINEAR' for x in k) for k in keys),keys
frames=[1.,1.25,2.5,4.,5.,6.25,8.,10.5,11.,12.5,15.,18.5,19.]
samples=[]
for f in frames:
 sc.frame_set(int(f),subframe=f-int(f));dg=bpy.context.evaluated_depsgraph_get();samples.append(list(ob.evaluated_get(dg).matrix_world.translation))
(d/'blender.json').write_text(json.dumps({'version':bpy.app.version_string,'hash':bpy.app.build_hash.decode(),'keys':keys,'linear':list(map(list,zip(*samples)))}))

"""

def diff(a,b):
 if isinstance(a,list) and isinstance(b,list) and len(a)==len(b):return max((diff(x,y) for x,y in zip(a,b)),default=0.)
 if isinstance(a,bool) or isinstance(b,bool):return 0. if type(a)==type(b) and a==b else math.inf
 if isinstance(a,(int,float)) and isinstance(b,(int,float)) and math.isfinite(a) and math.isfinite(b):return abs(a-b)
 return 0. if a==b and a is not None else math.inf
def main():
 parser=argparse.ArgumentParser();parser.add_argument('--no-build',action='store_true');args=parser.parse_args()
 env=dict(os.environ,PYTHONUTF8='1',PYTHONDONTWRITEBYTECODE='1',CARGO_BUILD_JOBS='2',CARGO_PROFILE_TEST_DEBUG='0',TEMP=str(ROOT/'tests'),TMP=str(ROOT/'tests'))
 env['PATH']=os.pathsep.join([str(Path.home()/'.cargo/bin'),env['PATH'],r'D:\msys64\ucrt64\bin'])
 if (ROOT/'target/cargo-home/registry').exists():env['CARGO_HOME']=str(ROOT/'target/cargo-home')
 suffix='.exe' if os.name=='nt' else ''
 exe=TARGET/'debug/examples'/('codex_w2_fbx_tangents'+suffix);oracle=TARGET/'oracles'/('ufbx_curve'+suffix);manifest=oracle.with_name('ufbx_curve_manifest.json')
 report={'generated_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'cases':[],'scope':'source single FBX layer curves; Blender imports TRS cubic as LINEAR. No full evaluator or extrapolation claim.'}
 def record(name,r,b,tol,scope='ufbx differential',err=None):
  e=diff(r,b)
  report['cases'].append(dict(id=name,type=scope,inputs=dict(frames=[1.,1.25,2.5,4.,5.,6.25,8.,10.5,11.,12.5,15.,18.5,19.]),rust_values=r,reference_values=b,tolerance=tol,max_abs_error=e if math.isfinite(e) else None,status=('EXACT_MATCH' if e==0 else 'NUMERICAL_MATCH') if e<=tol else 'FAILED',limitations=err))
 def run(*cmd):
  p=subprocess.run(list(map(str,cmd)),cwd=ROOT,env=env,capture_output=True,encoding='utf8',errors='replace')
  if p.returncode:raise RuntimeError('RC%d: %s'%(p.returncode,(p.stderr+p.stdout)[-3000:]))
  return p.stdout
 start=time.monotonic()
 try:
  if not args.no_build:
   assert run('git','-C',ROOT/'upstream/blender','rev-parse','HEAD').strip()==HASH,'ufbx oracle pinned checkout mismatch'
   # The C dependency is only an independent validation oracle, never linked by Rust production.
   oracle.parent.mkdir(parents=True,exist_ok=True)
   run('gcc','-std=c99','-O0','-I',UFBX,ROOT/'tests/differential/codex_w2_ufbx_curve.c',UFBX/'ufbx.c','-o',oracle,'-lm')
   source_paths={'ufbx_c':UFBX/'ufbx.c','ufbx_h':UFBX/'ufbx.h','oracle_c':ROOT/'tests/differential/codex_w2_ufbx_curve.c','oracle_binary':oracle}
   md={'blender_commit':HASH,'sha256':{k:hashlib.sha256(v.read_bytes()).hexdigest() for k,v in source_paths.items()}}
   manifest.write_text(json.dumps(md,indent=2),encoding='utf8')
   run('cargo','build','--locked','-j','2','--target-dir',TARGET,'-p','aether_io','--example','codex_w2_fbx_tangents')
  md=json.loads(manifest.read_text(encoding='utf8'))
  assert md['blender_commit']==HASH and md['sha256']['oracle_binary']==hashlib.sha256(oracle.read_bytes()).hexdigest(),'stale/unverified ufbx oracle binary'
  for k,p in [('ufbx_c',UFBX/'ufbx.c'),('ufbx_h',UFBX/'ufbx.h'),('oracle_c',ROOT/'tests/differential/codex_w2_ufbx_curve.c')]:
   if p.is_file():assert md['sha256'][k]==hashlib.sha256(p.read_bytes()).hexdigest(),f'stale oracle source {k}'
  report['source_oracle_manifest']=md
  with tempfile.TemporaryDirectory(prefix='codex_w2_fbx_curve_',dir=ROOT/'tests') as td:
   d=Path(td);p=d/'blender.py';p.write_text(ORACLE,encoding='utf-8')
   run(exe,'make',d/'base.fbx');fixture(d/'base.fbx',d/'curves.fbx')
   a=json.loads(run(exe,'read',d/'curves.fbx'));c=json.loads(run(oracle,d/'curves.fbx'))
   for i,x in enumerate(('user_weighted','auto','tcb')):
    record(x+'.source_values',a['source'][i],c['source'][i],1e-5)
    record(x+'.source_handles',a['handles'][i],c['handles'][i],2e-6)
   run(BLENDER,'--background','--factory-startup','--threads','1','--python-exit-code','7','--python',p,'--',d)
   b=json.loads((d/'blender.json').read_text(encoding='utf-8'))
   report.update(blender_version=b['version'],blender_hash=b['hash'],source_oracle_pinned_blender_hash=HASH,blender_actual_keys=b['keys'])
   for i,x in enumerate(('user_weighted','auto','tcb')):
    record(x+'.blender_linear_projection',a['linear'][i],b['linear'][i],3e-6,'Blender differential')
   record('source_is_not_silently_linear',diff(a['source'],a['linear'])>0.01,True,0,'native semantic guard')
   fixture(d/'base.fbx',d/'malformed.fbx',True)
   record('malformed_tangent_row_rejected','Tangent row count mismatch' in (json.loads(run(exe,'check',d/'malformed.fbx'))['error'] or ''),True,0,'native strict rejection')
 except Exception as e:record('campaign_error',None,None,0,err=str(e))
 report['duration_s']=time.monotonic()-start
 report['passed']=sum(c['status'].endswith('MATCH') for c in report['cases']);report['failed']=len(report['cases'])-report['passed']
 REPORT.write_text(json.dumps(report,indent=2,allow_nan=False),encoding='utf-8')
 for c in report['cases']:print(c['id'],c['status'],c['max_abs_error'],c['limitations'] or '')
 return int(report['failed']!=0)
if __name__=='__main__':sys.exit(main())
