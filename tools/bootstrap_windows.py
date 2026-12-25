"""Extract pinned x64 MSVC 14.44 and SDK packages locally. No registry or PATH changes."""
import hashlib
import json
import urllib.parse
import urllib.request
import zipfile
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor

TOOLS = Path(__file__).resolve().parent
DEST = TOOLS.parent / "target/win-build"


def extract(item):
    name, spec = item
    archive = DEST / (name + ".zip")
    if not archive.exists():
        with urllib.request.urlopen(spec["url"], timeout=180) as r:
            data = r.read()
        if hashlib.sha256(data).hexdigest() != spec["sha256"]:
            raise ValueError(f"Unexpected digest for {name}")
        archive.write_bytes(data)
    if hashlib.sha256(archive.read_bytes()).hexdigest() != spec["sha256"]:
        raise ValueError(f"Invalid cached file {archive}")
    with zipfile.ZipFile(archive) as z:
        for path in z.namelist():
            if path.endswith("/"):
                continue
            if name.startswith("microsoft.") and path.startswith("c/"):
                out = DEST / "sdk" / path
            elif path.startswith("Contents/"):
                out = DEST / urllib.parse.unquote(path[9:])
            else:
                continue
            if DEST.resolve() not in out.resolve().parents:
                raise ValueError(path)
            out.parent.mkdir(parents=True, exist_ok=True)
            out.write_bytes(z.read(path))
    print("Verified", name)


if __name__ == "__main__":
    DEST.mkdir(parents=True, exist_ok=True)
    packages = json.loads((TOOLS / "win_toolchain.lock.json").read_text())
    with ThreadPoolExecutor(4) as pool:
        list(pool.map(extract, packages.items()))
