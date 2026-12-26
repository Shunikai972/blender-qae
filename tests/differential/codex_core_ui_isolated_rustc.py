"""Fallback for an occupied Cargo target. Compiles current edited Rust, not Python port.
Run one stage at a time; uses only prebuilt dependencies from the named D target.
After rebuilding with Cargo the standard verification scripts need no overrides.
"""
import argparse,hashlib,json,os,shutil,subprocess,tomllib
from pathlib import Path
import psutil
ROOT=Path(__file__).resolve().parents[2];TARGET=ROOT/"target/codex_core_ui"
OUT=TARGET/"codex_secondary_d";OUT.mkdir(exist_ok=True)
parser=argparse.ArgumentParser()
parser.add_argument("stage",choices=["ui","surface"])
parser.add_argument("--ui-externs",type=Path,help="Recorded original Cargo UI rustc JSON with exact externs, within this target only")
parser.add_argument("--server-only",action="store_true",help="omit a duplicate unit executable when the Cargo UI suite just ran")
args=parser.parse_args()
if (args.server_only or args.ui_externs) and args.stage!="ui":parser.error("--ui-externs and --server-only apply only to UI")
pins={}
if args.ui_externs:
    capture=json.loads(args.ui_externs.read_text(encoding="utf-8-sig"))
    av=capture["cmdline"]
    assert av[av.index("--crate-name")+1]=="aether_ui"
    for dep,raw in (a.split("=",1) for a in capture["externs"]):
        f=Path(raw).resolve()
        if not f.is_relative_to((TARGET/"debug/build").resolve()) or not f.is_file():raise RuntimeError("unavailable expected Cargo artifact: "+str(f))
        pins[dep]=f
profile="debug" if args.stage=="ui" else "release"
base=TARGET/profile/"build"
rust=Path.home()/".cargo/bin/rustc.exe"
env=os.environ.copy();env["PATH"]=str(rust.parent)+os.pathsep+str(Path("D:/msys64/ucrt64/bin"))+os.pathsep+env["PATH"]
env.update(CARGO_NET_OFFLINE="true",TMP=str(ROOT/"tests"),TEMP=str(ROOT/"tests"))
OUT=OUT/args.stage;OUT.mkdir(exist_ok=True)
def hash(p):
 h=hashlib.sha256()
 with p.open("rb") as f:
  for b in iter(lambda:f.read(1<<20),b""):h.update(b)
 return h.hexdigest()
records=[]
def build(name,src,kind,out,deps,pkg):
 if psutil.virtual_memory().available<6*2**30:raise RuntimeError("wait until at least 6 GiB free")
 search=sorted(p for p in base.glob("*/*/out") if p.is_dir())
 opts=["--edition=2021","--crate-name",name,"-Dwarnings","-C","debuginfo=0","-C","opt-level="+("2" if profile=="release" else "0"),"-C","codegen-units=1"]
 if kind=="test":opts.append("--test")
 else:opts+=["--crate-type",kind]
 for d in [OUT,*search]:opts+=["-L","dependency="+str(d)]
 source_tree={str(x.relative_to(ROOT)):hash(x) for x in sorted((ROOT/"crates"/pkg/"src").rglob("*")) if x.is_file() and x.suffix in (".rs",".html")}
 refs={}
 for dep,override in deps.items():
    if override is None:
        files=list((base/dep).glob("*/out/lib"+dep+"-*.rlib"))
        if dep in pins:
            if pins[dep] not in [p.resolve() for p in files]:raise RuntimeError(f"Recorded Cargo artifact for {dep} not found")
            f=pins[dep]
        else:
            if len(files)!=1:raise RuntimeError(f"Ambiguous {dep}: {files}")
            f=files[0]
    else:f=override
    refs[dep]={"path":str(f),"size":f.stat().st_size,"mtime_ns":f.stat().st_mtime_ns}
    opts+=["--extern",dep+"="+str(f)]
 opts+=[str(src),"-o",str(out)]
 en=env.copy();en["CARGO_MANIFEST_DIR"]=str(ROOT/"crates"/pkg);en["CARGO_PKG_VERSION"]="0.1.0";en["CARGO_PKG_NAME"]=pkg
 rsp=OUT/(out.name+".rsp");rsp.write_text("\n".join(opts),encoding="utf-8")
 log=OUT/(out.name+".build.log")
 print("compiling",name,kind,flush=True)
 with log.open("w",encoding="utf-8") as f:
    run=subprocess.run([str(rust),"@"+str(rsp)],cwd=ROOT,env=en,stdout=f,stderr=subprocess.STDOUT,timeout=900)
 rec=dict(name=name,kind=kind,status=run.returncode,source=str(src),source_hash=hash(src),command=[str(rust),"@"+str(rsp)],dependencies=refs,source_tree_sha256=source_tree,log=str(log))
 records.append(rec)
 if run.returncode:raise RuntimeError(log.read_text(encoding="utf-8",errors="replace")[-5000:])
 for dep,item in refs.items():
    stat=Path(item["path"]).stat()
    if (item["size"],item["mtime_ns"])!=(stat.st_size,stat.st_mtime_ns):raise RuntimeError(f"Concurrent dependency changed: {dep}. Wait for Cargo before retry.")
 rec["binary_sha256"]=hash(out)
def direct(pkg):return dict.fromkeys(tomllib.loads((ROOT/"crates"/pkg/"Cargo.toml").read_text(encoding="utf-8"))["dependencies"])
try:
 if args.stage=="surface":
    deps=direct("aether_scene");lib=OUT/"libaether_scene.rlib"
    build("aether_scene",ROOT/"crates/aether_scene/src/lib.rs","lib",lib,deps,"aether_scene")
    x=dict.fromkeys(["aether_geometry","aether_math","serde_json"]);x["aether_scene"]=lib
    build("codex_surface_benchmark",ROOT/"crates/aether_scene/examples/codex_surface_benchmark.rs","bin",OUT/"codex_surface_benchmark.exe",x,"aether_scene")
 else:
    deps=direct("aether_ui");deps.pop("aether_render",None)
    lib=OUT/"libaether_ui.rlib"
    build("aether_ui",ROOT/"crates/aether_ui/src/lib.rs","lib",lib,deps,"aether_ui")
    if not args.server_only:build("aether_ui",ROOT/"crates/aether_ui/src/lib.rs","test",OUT/"codex_ui_tests.exe",deps,"aether_ui")
    build("codex_editor_http",ROOT/"crates/aether_ui/examples/codex_editor_http.rs","bin",OUT/"codex_editor_http.exe",{"aether_ui":lib,"aether_core":None,"aether_mcp":None},"aether_ui")
finally:
 (OUT/"codex_build.json").write_text(json.dumps(records,indent=2),encoding="utf-8")
