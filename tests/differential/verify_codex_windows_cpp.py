"""Probe the standard Blender Windows compiler without touching the read-only checkout."""
import os,subprocess,tempfile,json,shutil,winreg
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
report={"scope":"Minimal isolated CMake C++ toolchain configure, not a Blender build","sdk_registry":{},"upstream_windows_devlibs":(ROOT/"upstream/blender/lib/windows_x64").is_dir()}
env=os.environ.copy();env["PATH"]=str(Path("D:/msys64/ucrt64/bin"))+os.pathsep+env["PATH"]
vs=Path(os.environ["ProgramFiles(x86)"],"Microsoft Visual Studio/Installer/vswhere.exe")
report["vswhere"]={"path":str(vs),"exists":vs.is_file()}
for view,flag in [("64",winreg.KEY_WOW64_64KEY),("32",winreg.KEY_WOW64_32KEY)]:
    try:
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE,r"SOFTWARE\Microsoft\Windows Kits\Installed Roots",0,winreg.KEY_READ|flag) as k:
            report["sdk_registry"][view]={"KitsRoot10":winreg.QueryValueEx(k,"KitsRoot10")[0]}
    except FileNotFoundError:report["sdk_registry"][view]="No KitsRoot10 registration"
report["executables"]={name:shutil.which(name,path=env["PATH"]) for name in ("cl","cmake","gcc","clang")}
with tempfile.TemporaryDirectory(dir=ROOT/"tests",prefix="codex_windows_cpp_") as folder:
    d=Path(folder);source=d/"input";source.mkdir()
    (source/"CMakeLists.txt").write_text("cmake_minimum_required(VERSION 3.20)\nproject(codex_probe LANGUAGES CXX)\n",encoding="utf-8")
    cm=report["executables"]["cmake"]
    cmd=[cm,"-S",str(source),"-B",str(d/"build"),"-G","Visual Studio 17 2022","-A","x64"]
    run=subprocess.run(cmd,cwd=ROOT,env=env,capture_output=True,text=True,errors="replace",timeout=120)
    report.update(command=cmd,exit_code=run.returncode,output=run.stdout+run.stderr)
    report["status"]="CONFIGURED" if run.returncode==0 else "BLOCKED"
(ROOT/"mapping/codex_msvc_toolchain_probe.json").write_text(json.dumps(report,indent=2),encoding="utf-8")
print(json.dumps(report))
