"""W2 independent GLB sparse normalized UV and morph import."""
from pathlib import Path
import argparse,datetime,json,math,os,struct,subprocess,sys,tempfile,time
ROOT=Path(__file__).resolve().parents[2]
TARGET=ROOT/'target/codex_w2_rigs'
REPORT=ROOT/'mapping/codex_w2_rigs_gltf_report.json'
BLENDER=Path(os.environ.get('AETHER_BLENDER',r'C:\Program Files\Blender Foundation\Blender 5.2\blender.exe'))
def fixture(path,variant='valid'):
 b=bytearray();views=[];acc=[]
 def view(raw,stride=None):
  while len(b)%4:b.append(0)
  row={'buffer':0,'byteOffset':len(b),'byteLength':len(raw)}
  if stride:row['byteStride']=stride
  idx=len(views);views.append(row);b.extend(raw);return idx
 def pack(code,rows):return b''.join(struct.pack('<'+code,*p) for p in rows)
 def a(count,kind,ty,base=None,normalized=False,sparse=None,minimum=None,maximum=None):
  row={'count':count,'type':kind,'componentType':ty}
  if base is not None:row['bufferView']=base
  if normalized:row['normalized']=True
  if sparse is not None:row['sparse']=sparse
  if minimum is not None:row['min']=minimum;row['max']=maximum
  idx=len(acc);acc.append(row);return idx
 def sparse(indices,values,ity,ity_code,value_code):
  return {'count':len(indices),'indices':{'bufferView':view(pack(ity_code,[(i,) for i in indices])),'componentType':ity},
      'values':{'bufferView':view(pack(value_code,values))}}
 ps=[]
 for i,base in enumerate([0.,2.]):
  poss=[(base,0.,0.),(base+1.,0.2,0.),(base,0.25,1.)]
  if i==0:
   view_pos=view(pack('fffI',[(*p,3735928559) for p in [poss[0],poss[1],(99.,99.,99.)]]),16)
   pos=a(3,'VEC3',5126,view_pos,sparse=sparse([2],poss[2:],5121,'B','fff'),minimum=[base,0.,0.],maximum=[base+1.,.25,1.])
  else:
   indices=[0,1,2] if variant=='valid' else [0,0,2] if variant=='duplicate' else [0,1,9]
   pos=a(3,'VEC3',5126,sparse=sparse(indices,poss,5123,'H','fff'),minimum=[base,0.,0.],maximum=[base+1.,.25,1.])
  uv0=a(3,'VEC2',5123,view(pack('HH',[(0,16384),(65535,8192),(32768,65535)])),True)
  uv1=a(3,'VEC2',5121,view(pack('BB',[(255,0),(0,128),(0,255)])),True,
       sparse=sparse([1],[(32,64)],5121,'B','BB'))
  morph=a(3,'VEC3',5126,sparse=sparse([1+i],[(0.,.125,-.25)],5121,'B','fff'))
  idx=a(3,'SCALAR',5121,view(pack('B',[(0,),(1,),(2,)])))
  ps.append({'attributes':{'POSITION':pos,'TEXCOORD_0':uv0,'TEXCOORD_1':uv1},'indices':idx,'material':i,'mode':4,'targets':[{'POSITION':morph}]})
 doc={'asset':{'version':'2.0'},'scene':0,'scenes':[{'nodes':[0]}],'nodes':[{'mesh':0,'name':'Layered'}],
 'meshes':[{'name':'Layered','primitives':ps,'weights':[.25],'extras':{'targetNames':['Flex']}}],'accessors':acc,'bufferViews':views,'materials':[{'name':'Clay'},{'name':'Gold'}],
 'buffers':[{'byteLength':len(b)}]}
 raw=json.dumps(doc,separators=(',',':')).encode();raw+=b' '*(-len(raw)%4);b+=bytes(-len(b)%4)
 path.write_bytes(b'glTF'+struct.pack('<II',2,12+8+len(raw)+8+len(b))+struct.pack('<II',len(raw),0x4e4f534a)+raw+struct.pack('<II',len(b),0x004e4942)+b)

ORACLE=r"""
import bpy,json,sys
from pathlib import Path
assert bpy.app.version[:3]==(5,2,2) and bpy.app.build_hash.startswith(b'd13f752e3b9c')
D=Path(sys.argv[-1]);bpy.ops.wm.read_factory_settings(use_empty=True)
assert bpy.ops.import_scene.gltf(filepath=str(D/'sparse.glb'))=={'FINISHED'}
ob=next(o for o in bpy.context.scene.objects if o.type=='MESH')
m=ob.data
coords=[list(v.co) for v in m.vertices]
q=m.shape_keys.key_blocks
deltas=[list(v.co-u.co) for u,v in zip(q[0].data,q['Flex'].data)]
rows=[] 
for f in m.polygons:
 u=[[(list(l.data[j].uv),list(m.vertices[m.loops[j].vertex_index].co)) for j in f.loop_indices] for l in m.uv_layers]
 rows.append({'material':m.materials[f.material_index].name,'layers':u})
(D/'sparse_blender.json').write_text(json.dumps({'positions':coords,'shapes':deltas,'faces':rows,'weight':q['Flex'].value,'layers':[u.name for u in m.uv_layers]}))
print((D/'sparse_blender.json').read_text())

"""
def diff(a,b):
 if isinstance(a,list) and isinstance(b,list) and len(a)==len(b):return max((diff(x,y) for x,y in zip(a,b)),default=0.)
 if isinstance(a,dict) and isinstance(b,dict) and a.keys()==b.keys():return max((diff(a[k],b[k]) for k in a),default=0.)
 if isinstance(a,(int,float)) and isinstance(b,(int,float)) and math.isfinite(a) and math.isfinite(b):return abs(a-b)
 if isinstance(a,str) and a==b:return 0.
 return math.inf
def main():
 p=argparse.ArgumentParser();p.add_argument('--no-build',action='store_true');args=p.parse_args()
 env=dict(os.environ,PYTHONUTF8='1',PYTHONDONTWRITEBYTECODE='1',CARGO_BUILD_JOBS='2',CARGO_PROFILE_TEST_DEBUG='0',TEMP=str(ROOT/'tests'),TMP=str(ROOT/'tests'))
 env['PATH']=os.pathsep.join([str(Path.home()/'.cargo/bin'),env['PATH'],r'D:\msys64\ucrt64\bin'])
 if (ROOT/'target/cargo-home/registry').exists():env['CARGO_HOME']=str(ROOT/'target/cargo-home')
 if not args.no_build:subprocess.run(['cargo','build','-j','2','--target-dir',str(TARGET),'-p','aether_io','--example','codex_w2_gltf'],cwd=ROOT,env=env,check=True)
 exe=TARGET/'debug/examples'/('codex_w2_gltf.exe' if os.name=='nt' else 'codex_w2_gltf')
 report={'generated_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'cases':[]}
 def record(id,a,b,tol,cmp='Blender differential'):
  e=diff(a,b);report['cases'].append(dict(id=id,type=cmp,inputs=dict(seed=None),rust_values=a,reference_values=b,max_abs_error=e if math.isfinite(e) else None,tolerance=tol,status=('EXACT_MATCH' if e==0 else 'NUMERICAL_MATCH') if e<=tol else 'FAILED'))
 start=time.monotonic()
 with tempfile.TemporaryDirectory(prefix='codex_w2_gltf_',dir=ROOT/'tests') as td:
  d=Path(td);fixture(d/'sparse.glb');p=d/'oracle.py';p.write_text(ORACLE,encoding='utf-8')
  b=subprocess.run([BLENDER,'--background','--factory-startup','--threads','1','--python-exit-code','7','--python',p,'--',d],cwd=ROOT,env=env,capture_output=True,encoding='utf8',errors='replace')
  if b.returncode:raise RuntimeError((b.stdout+b.stderr)[-2500:])
  oracle=json.loads((d/'sparse_blender.json').read_text(encoding='utf-8')); report.update(blender_version='5.2.2 LTS',blender_hash='d13f752e3b9c')
  def native(path):return json.loads(subprocess.check_output([exe,path],cwd=ROOT,env=env,encoding='utf-8'))
  actual=native(d/'sparse.glb')
  for key,ref in oracle.items():record('sparse.'+key,actual.get(key),ref,3e-5)
  for variant in ['duplicate','out_of_range']:
   f=d/(variant+'.glb');fixture(f,variant);a=native(f);record('negative.'+variant,int('Sparse indices must increase and stay in bounds' in a.get('error','')),1,0,'native expected error (not Blender)')
 report['duration_s']=time.monotonic()-start;report['passed']=sum(c['status'].endswith('MATCH') for c in report['cases']);report['failed']=len(report['cases'])-report['passed']
 REPORT.write_text(json.dumps(report,indent=2,allow_nan=False),encoding='utf8')
 for c in report['cases']:print(c['id'],c['status'],c['max_abs_error'])
 return int(report['failed']!=0)
if __name__=='__main__':sys.exit(main())
