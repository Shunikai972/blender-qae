"""Blender-authored half-float lossless EXR import, and Blender readback native raw ordered export."""
from pathlib import Path
import argparse,datetime,json,math,os,struct,subprocess,sys,tempfile,time
ROOT=Path(__file__).resolve().parents[2]
REPORT=ROOT/'mapping/codex_w2_rigs_exr_half_report.json'
BLENDER=Path(os.environ.get('AETHER_BLENDER',r'C:\Program Files\Blender Foundation\Blender 5.2\blender.exe'))

ORACLE=r"""
import bpy,json,sys,struct,math
from pathlib import Path
assert bpy.app.version[:3]==(5,2,2) and bpy.app.build_hash.startswith(b'd13f752e3b9c')
D=Path(sys.argv[-1]);bpy.ops.wm.read_factory_settings(use_empty=True)
W,H=48,19
vals=[0.,-0.,2**-24,2**-25,3*2**-25,2**-14-2**-24,2**-14-2**-25,2**-14,0.1,1+2**-11,1+3*2**-11,1.9998,65504.,-2**-24,-0.31265,-1.003]
# Asymmetric row pattern, long uniform runs, non-colour data with RGB and alpha.
samples=[v for y in range(H) for x in range(W) for v in (vals[(x//8+y)%len(vals)],vals[(x//12+3*y+4)%len(vals)],(y+1)/7,(1. if x%4==0 else .5))]
im=bpy.data.images.new('Reference',width=W,height=H,alpha=True,float_buffer=True);im.alpha_mode='CHANNEL_PACKED'
im.colorspace_settings.name='Non-Color';im.pixels=samples
sc=bpy.context.scene
s=sc.render.image_settings;s.file_format='OPEN_EXR';s.color_mode='RGBA';s.color_depth='16'
all_pixels={};all_sizes={}
for codec in ['NONE','RLE','ZIPS','ZIP','PIZ']:
 s.exr_codec=codec;im.save_render(str(D/(codec+'.exr')),scene=sc)
 f=bpy.data.images.load(str(D/(codec+'.exr')),check_existing=False);f.colorspace_settings.name='Non-Color';f.alpha_mode='CHANNEL_PACKED'
 actual=list(f.pixels[:]);all_pixels[codec]=actual;all_sizes[codec]=list(f.size);reference=[struct.unpack('<e',struct.pack('<e',struct.unpack('<f',struct.pack('<f',x))[0]))[0] for x in samples]
 print(codec, list(f.size),max(abs(x-y) for x,y in zip(actual,reference)),actual[:16])
(D/'reference.json').write_text(json.dumps({'samples':samples,'actual':all_pixels,'sizes':all_sizes,'reference':reference,'version':bpy.app.version_string,'hash':bpy.app.build_hash.decode()}))


w2,h2=128,64
s2=[v for y in range(h2) for x in range(w2) for v in (vals[(x//16+y//8)%len(vals)],vals[(x//32+10)%len(vals)],(y//16)*.5,.75)]
im2=bpy.data.images.new('PizActual',width=w2,height=h2,alpha=True,float_buffer=True);im2.alpha_mode='CHANNEL_PACKED';im2.colorspace_settings.name='Non-Color';im2.pixels=s2
s.exr_codec='PIZ';im2.save_render(str(D/'PIZ_actual.exr'),scene=sc)
f=bpy.data.images.load(str(D/'PIZ_actual.exr'),check_existing=False);f.colorspace_settings.name='Non-Color';f.alpha_mode='CHANNEL_PACKED'
a2=list(f.pixels[:]);r2=[struct.unpack('<e',struct.pack('<e',struct.unpack('<f',struct.pack('<f',x))[0]))[0] for x in s2]
assert a2==r2
p=D/'reference.json';doc=json.loads(p.read_text());doc['piz_actual']={'actual':a2,'reference':r2,'size':list(f.size)};p.write_text(json.dumps(doc))

"""
READ_NATIVE=r"""
import bpy,json,sys
from pathlib import Path
assert bpy.app.version[:3]==(5,2,2) and bpy.app.build_hash.startswith(b'd13f752e3b9c')
d=Path(sys.argv[-1]);bpy.ops.wm.read_factory_settings(use_empty=True)
out={}
for name in ['rs_bottom','rs_top']:
 im=bpy.data.images.load(str(d/(name+'.exr')),check_existing=False);im.colorspace_settings.name='Non-Color';im.alpha_mode='CHANNEL_PACKED'
 out[name]={'size':list(im.size),'pixels':list(im.pixels[:])}
(d/'blender_native.json').write_text(json.dumps(out))

"""
def chunk_profile(data):
 assert data[:4]==b'\x76\x2f\x31\x01';off=8;attrs={}
 while data[off]:
  k=data.index(0,off);name=data[off:k];off=k+1;k=data.index(0,off);off=k+1;n=struct.unpack_from('<I',data,off)[0];off+=4;attrs[name]=data[off:off+n];off+=n
 off+=1;x0,y0,x1,y1=struct.unpack('<4i',attrs[b'dataWindow']);w=x1-x0+1;h=y1-y0+1
 codec=attrs[b'compression'][0];block={0:1,1:1,2:1,3:16,4:32}[codec]
 sizes=[]
 for i in range(math.ceil(h/block)):
  q=struct.unpack_from('<Q',data,off+8*i)[0];y,n=struct.unpack_from('<iI',data,q);sizes.append([n,min(block,y1-y+1)*w*8])
 return {'compression':codec,'block_sizes':sizes,'compressed_chunks':sum(n<raw for n,raw in sizes)}
def dist(a,b):
 if isinstance(a,list) and isinstance(b,list) and len(a)==len(b):return max((dist(x,y) for x,y in zip(a,b)),default=0.)
 if isinstance(a,bool) or isinstance(b,bool):return 0. if type(a)==type(b) and a==b else math.inf
 if isinstance(a,(int,float)) and isinstance(b,(int,float)) and math.isfinite(a) and math.isfinite(b):return abs(a-b)
 return math.inf
def main():
 ap=argparse.ArgumentParser();ap.add_argument('--no-build',action='store_true');args=ap.parse_args()
 env=dict(os.environ,PYTHONUTF8='1',PYTHONDONTWRITEBYTECODE='1',CARGO_BUILD_JOBS='2',CARGO_PROFILE_TEST_DEBUG='0',TEMP=str(ROOT/'tests'),TMP=str(ROOT/'tests'))
 env['PATH']=os.pathsep.join([str(Path.home()/'.cargo/bin'),env['PATH'],r'D:\msys64\ucrt64\bin'])
 if (ROOT/'target/cargo-home/registry').exists():env['CARGO_HOME']=str(ROOT/'target/cargo-home')
 target=ROOT/'target/codex_w2_rigs';exe=target/'debug/examples'/('codex_w2_exr_half.exe' if os.name=='nt' else 'codex_w2_exr_half')
 report={'generated_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'cases':[],'scope':'uncompressed export plus lossless single-part half RGBA scanline imports; existing PIZ decoder verified; no DWA/layer/tile/deep full parity'}
 def check(id,a,b,type='Blender differential'):
  e=dist(a,b);report['cases'].append(dict(id=id,type=type,actual=a,reference=b,max_abs_error=e if math.isfinite(e) else None,tolerance=0,status='EXACT_MATCH' if e==0 else 'FAILED'))
 def run(*cmd):
  p=subprocess.run(list(map(str,cmd)),cwd=ROOT,env=env,capture_output=True,encoding='utf8',errors='replace')
  if p.returncode:raise RuntimeError('RC%d %s'%(p.returncode,(p.stdout+p.stderr)[-2300:]))
  return p.stdout
 start=time.monotonic()
 try:
  if not args.no_build:run('cargo','build','--locked','-j','2','--target-dir',target,'-p','aether_io','--example','codex_w2_exr_half')
  with tempfile.TemporaryDirectory(prefix='codex_w2_exr_half_',dir=ROOT/'tests') as td:
   d=Path(td);p=d/'oracle.py';p.write_text(ORACLE,encoding='utf8')
   run(BLENDER,'--background','--factory-startup','--threads','1','--python-exit-code','1','--python',p,'--',d)
   oracle=json.loads((d/'reference.json').read_text(encoding='utf8'));report.update(blender_version=oracle['version'],blender_hash=oracle['hash'],actual_codec_profiles={})
   a=json.loads(run(exe,d))
   W,H=48,19
   for name in ['NONE','RLE','ZIPS','ZIP','PIZ']:
    report['actual_codec_profiles'][name]=chunk_profile((d/(name+'.exr')).read_bytes())
    # No lossy or silent black rows: all pixels including subnormals, tie cases, signed HDR.
    expected=oracle['actual'][name]
    check('actual_blender_save_readback.'+name,expected,oracle['reference'],'Blender self-check')
    check('native_import_size.'+name,[a[name].get('width'),a[name].get('height')],[W,H])
    flat=[z for q in a[name].get('pixels',[]) for z in q];check('native_import_values.'+name,flat,expected)
   for name in ['RLE','ZIPS','ZIP']:
    check('actual_compressed_payload.'+name,report['actual_codec_profiles'][name]['compressed_chunks']>0,True,'Blender fixture check')
   name='PIZ_actual';pic=oracle['piz_actual']
   report['actual_codec_profiles'][name]=chunk_profile((d/(name+'.exr')).read_bytes())
   check('actual_blender_save_readback.'+name,pic['actual'],pic['reference'],'Blender self-check')
   check('native_import_size.'+name,[a[name].get('width'),a[name].get('height')],pic['size'])
   check('native_import_values.'+name,[z for q in a[name].get('pixels',[]) for z in q],pic['actual'])
   check('actual_compressed_payload.'+name,report['actual_codec_profiles'][name]['compressed_chunks']>0,True,'Blender fixture check')
   p.write_text(READ_NATIVE,encoding='utf8')
   run(BLENDER,'--background','--factory-startup','--threads','1','--python-exit-code','1','--python',p,'--',d)
   native=json.loads((d/'blender_native.json').read_text(encoding='utf8'))
   for name in ['rs_bottom','rs_top']:
    check('native_raw_export.'+name,native[name]['pixels'],oracle['reference'])
    check('native_raw_export_size.'+name,native[name]['size'],[W,H])
   check('same_ordered_and_legacy_bytes',a['same_authored_files'],True,'native guard')
   expected=oracle['reference'];rev=[val for i in reversed(range(H)) for val in expected[i*W*4:(i+1)*W*4]]
   check('native_explicit_top_read',[z for q in a['native_top'] for z in q],rev,'native guard')
 except Exception as e:report['cases'].append(dict(id='campaign_error',status='FAILED',error=str(e),max_abs_error=None))
 report['duration_s']=time.monotonic()-start;report['passed']=sum(c['status']=='EXACT_MATCH' for c in report['cases']);report['failed']=len(report['cases'])-report['passed']
 REPORT.write_text(json.dumps(report,indent=2,allow_nan=False),encoding='utf8')
 for c in report['cases']:print(c['id'],c['status'],c['max_abs_error'],c.get('error',''))
 return int(report['failed']!=0)
if __name__=='__main__':sys.exit(main())
