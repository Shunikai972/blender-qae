"""Read Blender RGB10 DPX and independently load native exports."""
import json, tempfile, subprocess, hashlib
from pathlib import Path
from codex_common import ROOT, HASH, blender, compare

src = ROOT / 'crates/aether_io/src/dpx_rgb10.rs'
with tempfile.TemporaryDirectory(dir=ROOT/'tests', prefix='dpx10_') as td:
    d = Path(td)
    driver = d/'driver.rs'
    driver.write_text('''#![forbid(unsafe_code)]
#[path=r"'''+str(src)+'''"] mod dpx;
use dpx::DpxRgb10;
fn main(){
    let input=std::fs::read("in.dpx").unwrap();
    let x=DpxRgb10::decode(&input).unwrap();
    println!("[{},{},{:?}]",x.width,x.height,x.pixels);
    std::fs::write("out.dpx",x.encode().unwrap()).unwrap();
}
''')
    exe=ROOT/'target/codex_w2_rigs/dpx_driver.exe'
    subprocess.run(['rustc','--edition','2021',driver,'-o',exe],check=True)
    rows={}
    for w,h in [(3,2),(1,5),(16,7)]:
        ref=blender(d,f'w,h={w},{h}\n'+"""
s=bpy.context.scene
s.render.image_settings.file_format='DPX'
s.render.image_settings.color_mode='RGB'
s.render.image_settings.color_depth='10'
s.view_settings.view_transform='Raw'
s.render.dither_intensity=0
im=bpy.data.images.new('probe',width=w,height=h,float_buffer=True)
codes=[[(i*71)%1024,(1023-i*43)%1024,(i*193+512)%1024] for i in range(w*h)]
im.pixels[:]=[v/1023 for p in codes for v in p+[1023]]
im.save_render(str(D/'in.dpx'),scene=s)
out=[w,h,codes,list(bpy.data.images.load(str(D/'in.dpx')).pixels)]
""")
        native=json.loads(subprocess.check_output([exe],cwd=d))
        readback=blender(d,"im=bpy.data.images.load(str(D/'out.dpx'))\nout=[*im.size,list(im.pixels)]")
        for label,a,b in [('import',native,ref[:3]),('export',readback,[w,h,ref[3]])]:
            err=compare(a,b)
            rows[f'{label}_{w}x{h}']=dict(actual=a,reference=b,max_abs_error=err,status='EXACT_MATCH' if err==0 else 'FAILED')
            print(label,w,h,err)
    report=dict(blender='5.2.2 LTS',hash=HASH,source_sha256=hashlib.sha256(src.read_bytes()).hexdigest(),cases=rows)
    (ROOT/'mapping/codex_w2_rigs_dpx10_report.json').write_text(json.dumps(report,indent=2,allow_nan=False))
    raise SystemExit(int(any(r['status']=='FAILED' for r in rows.values())))
