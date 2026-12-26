"""Exercise the actual AETHER loopback server and editor API. Only disposable scenes.
Build crates/aether_ui/examples/codex_editor_http.rs in target/codex_core_ui first.
Optional --browser drives a clean headless Edge instance, never an existing profile.
"""
import argparse, contextlib, json, os, re, subprocess, tempfile, time, sys, shutil
from pathlib import Path
from urllib.request import Request, urlopen
from queue import Queue, Empty
from threading import Thread

ROOT=Path(__file__).resolve().parents[2]
parser=argparse.ArgumentParser()
parser.add_argument("--browser",action="store_true")
parser.add_argument("--cli-exe",type=Path,help="exercise a separately built real aether_cli supervise binary on a disposable working directory, instead of the equivalent fixture bootstrap")
parser.add_argument("--isolated-rustc",action="store_true",help="use current sources built by codex_core_ui_isolated_rustc.py")
args=parser.parse_args()
checks=[]
report={"scope":"loopback interactive Rust UI, no Vulkan; no claim of Blender UI parity","checks":checks}
def eq(label,a,b):
    if a!=b: raise AssertionError(f"{label}: expected {b!r}; got {a!r}")
    checks.append(label)

def json_at(url,post=False):
    req=Request(url, method="POST" if post else "GET",
                headers={"X-Aether-Edit":"1"} if post else {})
    with urlopen(req,timeout=30) as f:return json.load(f)
def read_line_timeout(stream):
    q=Queue()
    Thread(target=lambda:q.put(stream.readline()),daemon=True).start()
    try: return q.get(timeout=90)
    except Empty as e:raise RuntimeError("timeout waiting for server") from e

def check_browser(base,folder):
    import websocket
    exe=Path(os.environ["ProgramFiles(x86)"],"Microsoft/Edge/Application/msedge.exe")
    if not exe.exists():raise RuntimeError("Microsoft Edge not present")
    profile=folder/"edge"
    # Isolated temporary user-data-dir is mandatory; no installed profile is opened.
    with subprocess.Popen([str(exe),"--headless=new","--disable-gpu","--disable-extensions","--no-first-run","--no-default-browser-check","--disable-default-apps","--disable-component-update","--no-proxy-server",
            "--disable-background-networking","--disable-sync","--remote-debugging-address=127.0.0.1",
            "--remote-debugging-port=0","--user-data-dir="+str(profile),"about:blank"],
            stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL) as edge:
        ws=None
        try:
            t=time.monotonic()+90
            portfile=profile/"DevToolsActivePort"
            while not portfile.exists() and time.monotonic()<t:time.sleep(.12)
            port=portfile.read_text().splitlines()[0]
            pages=json_at(f"http://127.0.0.1:{port}/json/list")
            page=next(x for x in pages if x.get("type")=="page" and x["url"]=="about:blank")
            ws=websocket.create_connection(page["webSocketDebuggerUrl"],suppress_origin=True,timeout=90)
            seq=0
            def command(m,p=None):
                nonlocal seq
                seq+=1;ws.send(json.dumps(dict(id=seq,method=m,params=p or {})))
                while True:
                    r=json.loads(ws.recv())
                    if r.get("id")==seq:
                        if r.get("error"):raise RuntimeError(r["error"])
                        return r.get("result",{})
            def js(s):
                r=command("Runtime.evaluate",{"expression":s,"returnByValue":True,"awaitPromise":True})
                if "exceptionDetails" in r:raise RuntimeError(str(r["exceptionDetails"]))
                return r.get("result",{}).get("value")
            def until(s):
                t=time.monotonic()+60
                while time.monotonic()<t:
                    if js(s):return
                    time.sleep(.15)
                raise AssertionError("Browser predicate not met: "+s)
            command("Emulation.setDeviceMetricsOverride",{"width":1280,"height":960,"deviceScaleFactor":1,"mobile":False})
            print("Edge CDP connected ; navigating to the real Rust server",flush=True)
            command("Page.navigate",{"url":base+"/"})
            print("Edge navigation returned",flush=True)
            until("document.querySelector('#editor select[multiple] option[value^=\"obj:\"]') && !document.querySelector('#editor').inert")
            eq("browser selects by stable string ID",js("document.querySelector('#editor select[multiple]').value.startsWith('obj:')"),True)
            n=js("document.querySelector('#editor select[multiple]').length")
            js("document.querySelector('#editor [data-op=cube]').click()")
            until("!document.querySelector('#editor').inert && document.querySelector('#editor select[multiple]').length=="+str(n+1))
            eq("browser create changes engine",len(json_at(base+"/api/editor")["objects"]),n+1)
            js("""(()=>{const q=document.querySelector('#editor select[multiple]');[...q.options].forEach((o,i)=>o.selected=i===0||i===1);q.dispatchEvent(new Event('change')); const b=[...document.querySelectorAll('#editor .axes button')].find(x=>x.textContent==='X+');b.click()})()""")
            until("!document.querySelector('#editor').inert && document.querySelector('#editor pre').textContent.startsWith('x/obj:')")
            st=json_at(base+"/api/editor")["objects"]
            eq("browser multi-select changes both transforms",[o["location"][0] for o in st[:2]],[2.5,4.0])
            eq("browser retains selection",js("document.querySelector('#editor select[multiple]').selectedOptions.length"),2)
            js("document.querySelector('#editor [data-op=undo]').click()")
            until("!document.querySelector('#editor').inert && document.querySelector('#editor pre').textContent.startsWith('undo')")
            eq("browser undo restores both transforms",[o["location"][0] for o in json_at(base+"/api/editor")["objects"][:2]],[2.,3.5])
            # External legitimate edit invalidates this tab's view. No stale command is replayed.
            now=json_at(base+"/api/editor")["view_token"]
            json_at(base+"/api/edit/at/"+now+"/frame/42",True)
            js("document.querySelector('#editor [data-op=cube]').click()")
            until("!document.querySelector('#editor').inert && document.querySelector('#editor input[aria-label=Image]').value==='42'")
            eq("browser stale view did not create an object",len(json_at(base+"/api/editor")["objects"]),n+1)
            eq("browser stale view clears selection",js("document.querySelector('#editor select[multiple]').selectedOptions.length"),0)
            # Real browser pointer input on the displayed SVG, independent of the +/- buttons.
            js("""(()=>{const q=document.querySelector('#editor select[multiple]');q.options[0].selected=true;q.dispatchEvent(new Event('change'));document.querySelector('#editor svg').scrollIntoView({block:'center'})})()""")
            js("window.codexPointerAudit=[];for(const ev of ['pointermove','pointerdown','pointerup','lostpointercapture'])document.addEventListener(ev,e=>window.codexPointerAudit.push([e.type,e.target.tagName,e.target.getAttribute('data-axis'),e.clientX,e.clientY]),true)")
            js("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))")
            pos=js("(()=>{const a=document.querySelector('#editor line[data-axis=x]'),r=a.getBoundingClientRect();const x=r.x+r.width*.5,y=r.y+r.height*.5;const t=document.elementFromPoint(x,y);const q=document.querySelector('#editor input[aria-label=Pas]');return {x,y,target:t?.outerHTML.slice(0,250),rect:r.toJSON(),step:q?.value,valid:q?.checkValidity(),page:[scrollX,scrollY,innerWidth,innerHeight]}})()")
            report["drag_hit_test"]=pos;print("Drag hit test:",pos,flush=True)
            x,y=pos["x"],pos["y"]
            for typ,xx,bt,bs in [("mouseMoved",x,"none",0),("mousePressed",x,"left",1),("mouseMoved",x+50,"none",1),("mouseReleased",x+50,"left",0)]:
                command("Input.dispatchMouseEvent",{"type":typ,"x":xx,"y":y,"button":bt,"buttons":bs,"clickCount":1})
            report["drag_events"]=js("window.codexPointerAudit")
            print("Pointer events:",report["drag_events"],flush=True)
            until("!document.querySelector('#editor').inert && document.querySelector('#editor pre').textContent.startsWith('x/obj:')")
            eq("browser drag moves selected mesh by 0.25 m",json_at(base+"/api/editor")["objects"][0]["location"][0],2.25)
            eq("browser drag leaves neighbour unchanged",json_at(base+"/api/editor")["objects"][1]["location"][0],3.5)
            js("document.querySelector('#editor select:not([multiple])').value='MIRROR';document.querySelector('#editor [data-op=add]').click()")
            until("!document.querySelector('#editor').inert && document.querySelector('#editor .stack').children.length===2")
            before=json_at(base+"/api/editor")["objects"][0]["stack"]
            eq("browser adds second modifier",len(before),2)
            js("document.querySelector('#editor .stack').children[1].querySelectorAll('button')[1].click()")
            until("!document.querySelector('#editor').inert && document.querySelector('#editor pre').textContent.startsWith('up/')")
            eq("browser reorder changes engine stack",json_at(base+"/api/editor")["objects"][0]["stack"],before[::-1])
            js("document.querySelector('#editor .stack').children[0].querySelectorAll('button')[0].click()")
            until("!document.querySelector('#editor').inert && document.querySelector('#editor pre').textContent.startsWith('toggle/')")
            eq("browser disables modifier",json_at(base+"/api/editor")["objects"][0]["stack"][0][1],False)
            js("document.querySelector('#editor .stack').children[0].querySelectorAll('button')[1].click()")
            until("!document.querySelector('#editor').inert && document.querySelector('#editor .stack').children.length===1")
            eq("browser removes targeted modifier",json_at(base+"/api/editor")["objects"][0]["stack"],[before[0]])
            js("document.querySelector('#editor [data-op=save]').click()")
            until("!document.querySelector('#editor').inert && document.querySelector('#editor pre').textContent.startsWith('save')")
            js("(()=>{const q=document.querySelector('#editor input[type=range]');q.value=57;q.dispatchEvent(new Event('input'));q.dispatchEvent(new Event('change'))})()")
            until("!document.querySelector('#editor').inert && document.querySelector('#editor pre').textContent.startsWith('frame/57')")
            eq("browser timeline changes actual scene frame",json_at(base+"/api/editor")["frame"],57.0)
            js("document.querySelector('#editor [data-op=load]').click()")
            until("!document.querySelector('#editor').inert && document.querySelector('#editor pre').textContent.startsWith('load')")
            eq("browser reload restores saved frame",json_at(base+"/api/editor")["frame"],42.0)
            js("document.querySelector('#editor [data-op=validate]').click()")
            until("!document.querySelector('#editor').inert && document.querySelector('#editor pre').textContent.startsWith('validate')")
            eq("browser supervision reports a real response",js("document.querySelector('#editor pre').textContent.includes('{')"),True)
            import base64,hashlib,struct
            rect=js("(()=>{const r=document.querySelector('#editor').getBoundingClientRect();return {x:r.x+scrollX,y:r.y+scrollY,width:r.width,height:r.height,scale:1}})()")
            shot=base64.b64decode(command("Page.captureScreenshot",{"format":"png","clip":rect,"captureBeyondViewport":True})["data"])
            eq("captured the rendered editor card",shot[:8],b"\x89PNG\r\n\x1a\n")
            path=ROOT/"mapping/codex_editor_http_browser.png";path.write_bytes(shot)
            report["screenshot"]={"path":str(path.relative_to(ROOT)),"size":list(struct.unpack(">II",shot[16:24])),"sha256":hashlib.sha256(shot).hexdigest()}


        finally:
            import psutil
            owned=[]
            try:
                owner=psutil.Process(edge.pid)
                # Terminate only children rooted in the process with this run's dedicated profile.
                if any(str(profile).casefold() in arg.casefold() for arg in owner.cmdline()):
                    owned=owner.children(recursive=True)
            except psutil.Error:pass
            if ws:
                with contextlib.suppress(Exception):ws.send(json.dumps({"id":999999,"method":"Browser.close"}))
                ws.close()
            try:edge.wait(timeout=15)
            except subprocess.TimeoutExpired:edge.terminate();edge.wait(timeout=10)
            _,active=psutil.wait_procs(owned,timeout=2)
            for child in active:
                with contextlib.suppress(psutil.Error):child.terminate()
            psutil.wait_procs(active,timeout=8)

@contextlib.contextmanager
def scene_scratch():
    parent=(ROOT/"tests").resolve()
    directory=Path(tempfile.mkdtemp(dir=parent,prefix="codex_ui_http_")).resolve()
    assert directory.parent==parent and directory.name.startswith("codex_ui_http_")
    try:yield directory
    finally:
        prior=sys.exc_info()[0]
        for _ in range(24):
            try:shutil.rmtree(directory);break
            except FileNotFoundError:break
            except OSError:time.sleep(.5)
        if directory.exists():
            report["cleanup_pending"]=directory.name
            if prior is None:raise RuntimeError("Owned browser scratch still locked after shutdown")

def main():
    with scene_scratch() as d:
        folder=Path(d);scene=folder/"scene";scene.mkdir()
        bin=ROOT/"target/codex_core_ui"/("codex_secondary_d/ui" if args.isolated_rustc else "debug/examples")/"codex_editor_http.exe"
        if args.cli_exe and args.isolated_rustc:raise ValueError("choose a CLI binary or the isolated fixture, not both")
        invocation=[str(args.cli_exe.resolve()),"supervise","127.0.0.1:0"] if args.cli_exe else [str(bin),str(scene)]
        report["entry_point"]="CLI supervise" if args.cli_exe else "serve_supervision_interactive (same server as CLI supervise)"
        with subprocess.Popen(invocation,cwd=scene if args.cli_exe else ROOT,stderr=subprocess.PIPE,stdout=subprocess.DEVNULL,text=True) as server:
            try:
                line=read_line_timeout(server.stderr)
                m=re.search(r"(http://127\.0\.0\.1:\d+)/",line)
                if not m:raise RuntimeError("Server startup failed: "+line)
                base=m[1]
                state=lambda:json_at(base+"/api/editor")
                cmd=lambda token,op:json_at(base+"/api/edit/at/"+str(token)+"/"+op,True)
                act=lambda op:cmd(state()["view_token"],op)
                with urlopen(base+"/",timeout=8) as f:
                    eq("real editor is served",b'id="editor"' in f.read(),True)
                # Populate a valid empty fixture just above JavaScript's integer precision.
                # All later browser interactions therefore exercise the string-ID contract.
                big=2**53+1
                eq("save initial disposable fixture",act("save")["ok"],True)
                path=scene/"codex_supervision.aether.json"
                doc=json.loads(path.read_text(encoding="utf-8"));doc["allocator"]["next"]=big
                path.write_text(json.dumps(doc),encoding="utf-8")
                eq("load legitimate 64-bit allocator",act("load")["ok"],True)
                a=state();eq("empty scene",a["objects"],[])
                eq("create",cmd(a["view_token"],"cube")["ok"],True)
                b=state();eq("stale edit rejected",cmd(a["view_token"],"cube")["stale"],True)
                eq("stale edit has no effect",state(),b)
                eq("second create",act("cube")["ok"],True)
                b=state();ids=[o["id"] for o in b["objects"]];eq("distinct string IDs",len(set(ids)),2)
                eq("IDs above JS integer precision stay exact",[ids[0],ids[1]],["obj:"+str(big),"obj:"+str(big+2)])
                eq("group translate",act("x/"+",".join(ids)+"/2")["ok"],True)
                eq("translated X for both",[o["location"][0] for o in state()["objects"]],[2.,3.5])
                b=state();eq("unknown object ID rejected",act("x/"+ids[0]+",obj:99999999/3")["ok"],False)
                eq("invalid group is atomic",state(),b)
                eq("modifier add",act("add/"+ids[0]+"/BEVEL")["ok"],True)
                eq("save",act("save")["ok"],True)
                eq("real save written",(scene/"codex_supervision.aether.json").is_file(),True)
                eq("modifier toggle",act("toggle/"+ids[0]+"/0")["ok"],True)
                eq("modifier disabled",state()["objects"][0]["stack"][0][1],False)
                eq("undo",act("undo")["ok"],True)
                eq("undo restored enabled",state()["objects"][0]["stack"][0][1],True)
                eq("redo",act("redo")["ok"],True)
                eq("redo disabled again",state()["objects"][0]["stack"][0][1],False)
                eq("timeline change",act("frame/15")["ok"],True)
                eq("timeline frame",state()["frame"],15.)
                pre=state()["view_token"];eq("load",act("load")["ok"],True)
                eq("load restored saved frame",state()["frame"],1.0)
                eq("load restored saved modifier",state()["objects"][0]["stack"][0][1],True)
                eq("load invalidates old token",cmd(pre,"frame/99")["stale"],True)
                eq("read-only validation",act("validate")["ok"],True)
                report["http_transport_status"]="PASS";report["http_checks_completed"]=len(checks)
                if args.browser:check_browser(base,folder)
            finally:server.terminate()
if __name__=="__main__":
    try:main();report["status"]="PASS"
    except Exception as exc:report.update(status="FAIL",error=str(exc));raise
    finally:
        report["browser_requested"]=args.browser
        report["isolated_rustc"]=args.isolated_rustc
        (ROOT/"mapping/codex_core_ui_http_parity_report.json").write_text(json.dumps(report,indent=2),encoding="utf-8")
        print(json.dumps(report))
