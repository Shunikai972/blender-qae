"""Real Blender Speaker RNA defaults & hard-range assignment.
Native sound-reference and ClipSequence assertions are separate; no audio played."""
import argparse,json,pathlib,subprocess,sys
ROOT=pathlib.Path(__file__).resolve().parents[2]
BLENDER=pathlib.Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
EXE=ROOT/"target/codex_w2_core/debug/examples/codex_w2_media.exe"
props=["volume_max","volume_min","distance_max","distance_reference","attenuation","cone_angle_outer","cone_angle_inner","cone_volume_outer","volume","pitch","muted"]
def reference():
    import bpy
    assert bpy.app.version==(5,2,2) and bpy.app.build_hash.decode().startswith("d13f752e3b9c")
    bpy.ops.wm.read_factory_settings(use_empty=True)
    s=bpy.data.speakers.new("Speaker")
    fields=lambda:dict(sound=None if s.sound is None else s.sound.name,**{p:getattr(s,p) for p in props})
    result=dict(defaults=fields())
    for name,value in [("volume",-2.),("pitch",.01),("volume_min",3.),("distance_reference",-4.),("cone_angle_inner",400.),("attenuation",.25),("muted",True)]:
        setattr(s,name,value)
    result["mutation"]=fields()
    print("CODEX_W2_MEDIA_JSON="+json.dumps(result,allow_nan=False))
def main():
    parser=argparse.ArgumentParser();parser.add_argument("--reference-only",action="store_true");args=parser.parse_args()
    p=subprocess.run([str(BLENDER),"--background","--factory-startup","--python-exit-code","1","--python",__file__,"--","--reference"],cwd=ROOT,capture_output=True,text=True,encoding="utf-8",check=True)
    ref=json.loads(next(l.split("=",1)[1] for l in p.stdout.splitlines() if l.startswith("CODEX_W2_MEDIA_JSON=")))
    if args.reference_only:print(sum(map(len,ref.values())),"speaker property values");return
    actual=json.loads(subprocess.run([str(EXE)],cwd=ROOT,capture_output=True,text=True,encoding="utf-8",check=True).stdout)
    invariant=actual.pop("native_invariants")
    checks=[]
    for group,expected in ref.items():
        for key,a in expected.items():
            b=actual[group][key]
            ok=a==b or (type(a) is float and type(b) in [int,float] and abs(a-b)<=1e-7*max(1,abs(a)))
            checks.append(dict(id=f"{group}.{key}",expected=a,actual=b,status=("EXACT_MATCH" if a==b else "NUMERICAL_MATCH") if ok else "FAILED"))
    report=dict(reference="Blender 5.2.2 d13f752e3b9c",checks=checks,native_source_mapping_and_refcount=invariant,passed=sum(c["status"]!="FAILED" for c in checks),failed=sum(c["status"]=="FAILED" for c in checks))
    (ROOT/"mapping/codex_w2_core_media_report.json").write_text(json.dumps(report,indent=2),encoding="utf-8")
    print(report["passed"],"/",len(checks),"speaker properties; media sound/clip native-only",invariant)
    raise SystemExit(bool(report["failed"]))
if __name__=="__main__":
    if "--reference" in sys.argv:reference()
    else:main()
