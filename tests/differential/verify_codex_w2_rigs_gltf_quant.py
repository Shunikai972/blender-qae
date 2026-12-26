"""GLB KHR_mesh_quantization source data and real Blender projected geometry, normals, colors."""
from pathlib import Path
import argparse,datetime,json,math,os,struct,subprocess,sys,tempfile,time
ROOT=Path(__file__).resolve().parents[2]
REPORT=ROOT/'mapping/codex_w2_rigs_gltf_quant_report.json'
BLENDER=Path(os.environ.get('AETHER_BLENDER',r'C:\Program Files\Blender Foundation\Blender 5.2\blender.exe'))
def fixture(path,variant='valid'):
 b=bytearray();views=[];acc=[]
 def view(raw,stride=None):
  while len(b)%4:b.append(0)
  row={'buffer':0,'byteOffset':len(b),'byteLength':len(raw)}
  if stride:row['byteStride']=stride
  idx=len(views);views.append(row);b.extend(raw);return idx
 def pack(code,rows):return b''.join(struct.pack('<'+code,*p) for p in rows)
 def a(count,kind,ty,base,normalized=False,minimum=None,maximum=None):
  row={'count':count,'type':kind,'componentType':ty,'bufferView':base}
  if normalized:row['normalized']=True
  if minimum is not None:row['min']=minimum;row['max']=maximum
  idx=len(acc);acc.append(row);return idx
 p=[(-100,0,0),(100,0,0),(-100,100,100),(100,100,100)]
 pos=a(4,'VEC3',5122,view(pack('3hH',[(*v,0) for v in p]),8),False,[-100,0,0],[100,100,100])
 normals=[(0,0,127),(0,64,110),(-64,0,110),(127,0,0)]
 no=a(4,'VEC3',5120,view(pack('3bB',[(*v,0) for v in normals]),4),True)
 tan=a(4,'VEC4',5120,view(pack('4b',[(127,0,0,127),(127,0,0,-127),(0,127,0,127),(0,0,127,-127)]),4),True)
 uv0=a(4,'VEC2',5122,view(pack('2h',[(-2,1),(3,-1),(7,2),(-4,-2)]),4),False)
 uv1=a(4,'VEC2',5120,view(pack('2b2B',[(-128,127,0,0),(64,-64,0,0),(0,127,0,0),(-100,100,0,0)]),4),True)
 co=a(4,'VEC4',5121,view(pack('4B',[(255,0,64,255),(64,128,255,128),(0,32,16,255),(255,255,0,64)]),4),True)
 morph=a(4,'VEC3',5122,view(pack('3hH',[(0,0,0,0),(0,10,-10,0),(10,0,0,0),(-4,-4,2,0)]),8),False)
 ix=a(6,'SCALAR',5121,view(pack('B',[(0,),(1,),(2,),(2,),(1,),(3,)])))
 prim={'attributes':{'POSITION':pos,'NORMAL':no,'TANGENT':tan,'TEXCOORD_0':uv0,'TEXCOORD_1':uv1,'COLOR_0':co},'indices':ix,'mode':4,'targets':[{'POSITION':morph}]}
 doc={'asset':{'version':'2.0'},'scene':0,'scenes':[{'nodes':[0]}],'nodes':[{'mesh':0,'name':'Quantized','translation':[.5,-.4,.7],'scale':[.01,.01,.01]}],
 'meshes':[{'name':'Quantized','primitives':[prim],'weights':[.3],'extras':{'targetNames':['Flex']}}],'accessors':acc,'bufferViews':views,'buffers':[{'byteLength':len(b)}]}
 if variant!='no_extension':doc.update(extensionsUsed=['KHR_mesh_quantization'],extensionsRequired=['KHR_mesh_quantization'])
 if variant=='unknown_required':
  doc['extensionsRequired'].append('VENDOR_unknown');doc['extensionsUsed'].append('VENDOR_unknown')
 if variant=='missing_used':doc.pop('extensionsUsed')
 if variant=='invalid_normal':acc[no].pop('normalized')
 raw=json.dumps(doc,separators=(',',':')).encode();raw+=b' '*(-len(raw)%4);b+=bytes(-len(b)%4)
 path.write_bytes(b'glTF'+struct.pack('<II',2,12+8+len(raw)+8+len(b))+struct.pack('<II',len(raw),0x4e4f534a)+raw+struct.pack('<II',len(b),0x004e4942)+b)

ORACLE=r"""
import bpy,json,sys
from pathlib import Path
assert bpy.app.version[:3]==(5,2,2) and bpy.app.build_hash.startswith(b'd13f752e3b9c')
D=Path(sys.argv[-1]);bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.context.scene.cycles.use_adaptive_sampling=False
assert bpy.ops.import_scene.gltf(filepath=str(D/'quant.glb'))=={'FINISHED'}
ob=bpy.data.objects['Quantized'];m=ob.data
q=m.shape_keys.key_blocks;before=ob.matrix_world.copy()
uvs=[[(list(l.data[j].uv),int(m.loops[j].vertex_index)) for f in m.polygons for j in f.loop_indices] for l in m.uv_layers]
cl=[]
for a in m.color_attributes:
 cl.append({'name':a.name,'domain':a.domain,'colors':[list(x.color) for x in a.data]})
out={'local': [list(v.co) for v in m.vertices],'world':[list(before@v.co) for v in m.vertices],'matrix':[list(r) for r in before],
 'faces':[list(f.vertices) for f in m.polygons],'smooth':[f.use_smooth for f in m.polygons],
 'loop_normals':[list(x.vector) for x in m.corner_normals],'loop_indices':[int(l.vertex_index) for l in m.loops],
 'uvs':uvs,'colors':cl,'morphs':[list(v.co-u.co) for u,v in zip(q[0].data,q['Flex'].data)],'morph_weight':q['Flex'].value}
(D/'quant.json').write_text(json.dumps(out));print(json.dumps(out))

"""

def diff(a,b):
 if isinstance(a,list) and isinstance(b,list) and len(a)==len(b):return max((diff(x,y) for x,y in zip(a,b)),default=0.)
 if isinstance(a,dict) and isinstance(b,dict) and a.keys()==b.keys():return max((diff(a[k],b[k]) for k in a),default=0.)
 if isinstance(a,bool) or isinstance(b,bool):return 0. if type(a)==type(b) and a==b else math.inf
 if isinstance(a,(int,float)) and isinstance(b,(int,float)) and math.isfinite(a) and math.isfinite(b):return abs(a-b)
 if isinstance(a,str) and a==b:return 0.
 return math.inf
def main():
 ap=argparse.ArgumentParser();ap.add_argument('--no-build',action='store_true');args=ap.parse_args()
 env=dict(os.environ,PYTHONUTF8='1',PYTHONDONTWRITEBYTECODE='1',CARGO_BUILD_JOBS='2',CARGO_PROFILE_TEST_DEBUG='0',TEMP=str(ROOT/'tests'),TMP=str(ROOT/'tests'))
 env['PATH']=os.pathsep.join([str(Path.home()/'.cargo/bin'),env['PATH'],r'D:\msys64\ucrt64\bin'])
 if (ROOT/'target/cargo-home/registry').exists():env['CARGO_HOME']=str(ROOT/'target/cargo-home')
 target=ROOT/'target/codex_w2_rigs';exe=target/'debug/examples'/('codex_w2_gltf_quant.exe' if os.name=='nt' else 'codex_w2_gltf_quant')
 if args.no_build and 'AETHER_QUANT_EXE' in env:exe=Path(env['AETHER_QUANT_EXE'])
 report={'generated_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'blender_version':'5.2.2 LTS','blender_hash':'d13f752e3b9c','cases':[],
 'scope':'Required KHR_mesh_quantization signed integer POSITION/morph/UV, normalized normals/tangents, authored linear COLOR_0; explicit Blender byte-color projection. No material transforms, general KHR, or full glTF skin claim.'}
 def check(id,a,b,tol,scope='Blender differential'):
  e=diff(a,b);report['cases'].append(dict(id=id,type=scope,actual=a,reference=b,max_abs_error=e if math.isfinite(e) else None,tolerance=tol,status=('EXACT_MATCH' if e==0 else 'NUMERICAL_MATCH') if e<=tol else 'FAILED'))
 def run(*cmd):
  p=subprocess.run(list(map(str,cmd)),cwd=ROOT,env=env,capture_output=True,encoding='utf8',errors='replace')
  if p.returncode:raise RuntimeError('RC%d %s'%(p.returncode,(p.stdout+p.stderr)[-2300:]))
  return p.stdout
 start=time.monotonic()
 try:
  if not args.no_build:run('cargo','build','--offline','--locked','-j','2','--target-dir',target,'-p','aether_io','--example','codex_w2_gltf_quant')
  import hashlib
  report['binary_sha256']=hashlib.sha256(exe.read_bytes()).hexdigest()
  report['source_sha256']=hashlib.sha256((ROOT/'crates/aether_io/src/gltf_import.rs').read_bytes()).hexdigest()
  with tempfile.TemporaryDirectory(prefix='codex_w2_gltf_quant_',dir=ROOT/'tests') as td:
   d=Path(td);fixture(d/'quant.glb');p=d/'oracle.py';p.write_text(ORACLE,encoding='utf8')
   run(BLENDER,'--background','--factory-startup','--threads','1','--python-exit-code','1','--python',p,'--',d)
   oracle=json.loads((d/'quant.json').read_text(encoding='utf8'));a=json.loads(run(exe,d/'quant.glb'))
   for k,v in oracle.items():
    # Blender stores custom split normals using quantized packed loop-space angles.
    tol=1e-4 if k=='loop_normals' else 2e-6
    check('quantized.'+k,a.get(k),v,tol)
   expected=[{'name':'Color','colors':[[x/255 for x in t] for t in [(255,0,64,255),(64,128,255,128),(0,32,16,255),(255,255,0,64)]]}]
   check('source_color_no_lossy_projection',a.get('source_colors'),expected,3e-8,'native authoring guard')
   check('source_tangent_handedness',a.get('tangent'),{'gltf_tangent':[[1.,0.,0.],[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]],'gltf_tangent_sign':[1.,-1.,1.,-1.],'gltf_tangent_valid':[True]*4},0,'native authoring guard')
   for variant,message in [('no_extension','quantization extension required'),('invalid_normal','Invalid normal/tangent accessor type'),('unknown_required','Unsupported required GLB extension'),('missing_used','Required extension missing from extensionsUsed')]:
    f=d/(variant+'.glb');fixture(f,variant)
    check('negative.'+variant,message in json.loads(run(exe,f)).get('error',''),True,0,'native strict rejection')
 except Exception as e:report['cases'].append(dict(id='campaign_error',status='FAILED',error=str(e),max_abs_error=None))
 report['duration_s']=time.monotonic()-start;report['passed']=sum(c['status'].endswith('MATCH') for c in report['cases']);report['failed']=len(report['cases'])-report['passed']
 REPORT.write_text(json.dumps(report,indent=2,allow_nan=False),encoding='utf8')
 for c in report['cases']:print(c['id'],c['status'],c['max_abs_error'],c.get('error',''))
 return int(report['failed']!=0)
if __name__=='__main__':sys.exit(main())
