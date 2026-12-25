"""Check the actual locked source build, independently of the installed Blender."""
import json
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / "upstream/blender"
LIB = SRC / "lib/windows_x64"
BUILD = ROOT / "target/blender522"
COMMIT = "d13f752e3b9c4f8c261cda552b1021f8bcc0382c"
LIB_COMMIT = "60d6e96b917568278d400a4024c98da0fb777338"


def run(*cmd):
    return subprocess.check_output(cmd, cwd=ROOT, text=True, encoding="utf8",
                                   errors="replace", stderr=subprocess.STDOUT).strip()


def inspect():
    state = {"tested": False, "executable_verified": False}
    try:
        for folder, expected in ((SRC, COMMIT), (LIB, LIB_COMMIT)):
            if run("git","-C",folder,"rev-parse","HEAD") != expected:
                raise ValueError(f"Unexpected revision for {folder.name}")
        files = run("git","-C",LIB,"lfs","ls-files").splitlines()
        if not files or any(" * " not in row for row in files):
            raise ValueError("Missing Git LFS binaries")
        state.update(source=COMMIT, windows_x64=LIB_COMMIT, lfs_files=len(files))
        cache = (BUILD/"CMakeCache.txt").read_text(encoding="utf8")
        if "WITH_BLENDER:BOOL=ON" not in cache or f"CMAKE_HOME_DIRECTORY:INTERNAL={SRC.as_posix()}" not in cache:
            raise ValueError("Expected WITH_BLENDER=ON for locked source")
        # Reconfiguring with -DCMAKE_CXX_COMPILER=cl can leave only the short
        # executable name in the cache. Use CMake's resolved compiler record.
        records=list((BUILD/"CMakeFiles").glob("*/CMakeCXXCompiler.cmake"))
        if not records:
            raise ValueError("Missing CMake compiler record")
        record=max(records,key=lambda p:p.stat().st_mtime).read_text(encoding="utf8")
        compiler = re.search(r'set\(CMAKE_CXX_COMPILER "([^"]+)"',record)
        if 'set(CMAKE_CXX_COMPILER_ID "MSVC")' not in record or not compiler or not Path(compiler[1]).is_file():
            raise ValueError("MSVC compiler not available")
        commands = json.loads((BUILD/"compile_commands.json").read_text(encoding="utf8"))
        if not commands or not any("blenkernel" in c["file"] for c in commands):
            raise ValueError("Missing Blender compilation database")
        state["translation_units"] = len(commands)
        # Generated files are a build result, not a CMake configuration flag.
        artifacts = ["bin/makesdna.exe","bin/makesrna.exe","bin/shader_tool.exe",
                     "source/blender/makesdna/intern/dna.cc",
                     "source/blender/makesrna/intern/rna_scene_gen.cc"]
        for file in artifacts:
            if (BUILD/file).stat().st_size == 0:
                raise ValueError(f"Empty result {file}")
        state.update(tested=True, built_artifacts=artifacts, compiler=Path(compiler[1]).name)
        exe = BUILD/"install/blender.exe"
        if exe.exists():
            version = run(exe,"--background","--factory-startup","--version")
            state["executable_verified"] = "Blender 5.2.2" in version and COMMIT[:12] in version
            state["version"] = version.splitlines()[:9]
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        state["error"] = str(error)
    return state


if __name__ == "__main__":
    result = inspect()
    print(json.dumps(result, indent=2))
    raise SystemExit(0 if result["executable_verified"] else 1)
