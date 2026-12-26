"""Run typed AETHER perception requests inside official Blender. Read-only scene.
Usage: blender -b model.blend --factory-startup --disable-autoexec --python-exit-code 1
       --python blender_adapter/perception_cli.py -- requests.json report.json
"""
import argparse,json,pathlib,sys
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parent))
from aether_perception import capture
def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("requests",type=pathlib.Path)
    parser.add_argument("output",type=pathlib.Path)
    args=parser.parse_args(sys.argv[sys.argv.index("--")+1:] if "--" in sys.argv else [])
    if args.requests.stat().st_size>1_048_576:
        raise ValueError("request file budget exceeded")
    req=json.loads(args.requests.read_text(encoding="utf-8-sig"))
    result=capture(req)
    # Exclusive create, never overwrite a user-supplied result file.
    with args.output.open("x",encoding="utf-8") as f:
        json.dump(result,f,ensure_ascii=False,allow_nan=False,indent=2)
    print(json.dumps({"ok":True,"snapshot_id":result["snapshot_id"],"results":len(result["results"])}))
if __name__=="__main__":main()
