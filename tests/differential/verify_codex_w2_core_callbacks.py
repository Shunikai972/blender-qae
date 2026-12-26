"""Live RNA, separate upstream CDF fixture checks and Asset Browser poll."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
EXE = ROOT / "target/codex_w2_core/callbacks.exe"


def oracle(path):
    import bpy
    if bpy.app.version != (5, 2, 2) or not bpy.app.build_hash.startswith(b"d13f752e3b9c"):
        raise ValueError(bpy.app.version_string)
    scene = bpy.context.scene
    scene.cycles.use_adaptive_sampling = False
    a, b, child = [bpy.data.objects.new(n, None) for n in ("Alpha", "Beta", "Child")]
    rows = []
    for p in (a, b, None):
        child.parent = p
        rows.append(child.parent.name if child.parent else None)
    for flags in ({"EDGE","VERTEX"},{"FACE"},{"VOLUME","VERTEX"},{"__BAD__"}):
        try:
            scene.tool_settings.snap_elements = flags
            ok = True
        except (ValueError,TypeError):
            ok = False
        rows.append([ok, sorted(scene.tool_settings.snap_elements)])
    objects = scene.collection.objects
    for o in (a,b,a,None,None):
        try:
            if o is None:
                objects.unlink(objects[0])
            else:
                objects.link(o)
            ok = True
        except RuntimeError:
            ok = False
        rows.append([ok, [o.name for o in objects]])
    polls = {name: getattr(bpy.ops.asset,name).poll() for name in
             ("catalog_delete","catalog_new","catalogs_save","library_refresh")}
    path.write_text(json.dumps(dict(rna=rows,polls=polls)),encoding="utf8")


def main():
    with tempfile.TemporaryDirectory(dir=ROOT / "tests") as temp:
        path = Path(temp)/"ref.json"
        subprocess.run([str(BLENDER),"--background","--factory-startup","--python-exit-code",
                        "1","--python",str(Path(__file__).resolve()),"--",str(path)],check=True)
        ref = json.loads(path.read_text("utf8"))
    native = json.loads(subprocess.check_output([str(EXE)],cwd=ROOT))
    if len(ref["rna"]) != len(native["rna"]) or len(ref["rna"]) != 12:
        raise ValueError("unexpected row count")
    entries = native["catalog"]
    # asset_catalog_test.cc refresh_catalogs_with_modification, before write_to_disk.
    cdf = {
        "ellie": "df60e1f6-2259-475b-93d9-69a1b4a8db78" in entries,
        "pruned": "a51e17ae-34fc-47d5-ba0f-64c2c9b771f7" not in entries,
        "added": "c5744ba5-43f5-4f73-8e52-010ad4a61b34" in entries,
        "path": entries["b06132f6-5687-4751-a6dd-392740eb3c46"]["path"]=="whitespace from file",
        "name": entries["d7916a31-6ca9-4909-955f-182ca2b81fa3"]["simple_name"]=="Hah simple name after all",
        "unsaved":entries["3376b94b-a28d-4d05-86c1-bf30b937130d"]["path"]=="character/Ellie/test-value",
        "deleted":"79a4f887-ab60-4bd4-94da-d572e27d6aed" not in entries,
        "hand":"81811c31-1a88-4bd7-bb34-c6fc2607a12e" not in entries,
        "face":"82162c1f-06cc-4d91-a9bf-4f72c104e348" not in entries,
    }
    checks = [dict(expected=a,actual=b,status="EXACT_MATCH" if a==b else "FAILED")
              for a,b in zip(ref["rna"],native["rna"])]
    failed = sum(c["status"]=="FAILED" for c in checks)
    report = dict(reference="Blender 5.2.2 d13f752e3b9c",rna=checks,failed=failed,
                  asset_browser_polls=ref["polls"],cdf_source_fixture_only=cdf,
                  reload=native["reload"],binary_sha256=hashlib.sha256(EXE.read_bytes()).hexdigest())
    (ROOT/"mapping/codex_w2_core_callbacks_report.json").write_text(json.dumps(report,indent=2),encoding="utf8")
    print("RNA failures",failed,"CDF source",sum(cdf.values()),"polls",ref["polls"])
    print([c for c in checks if c["status"]=="FAILED"])
    sys.exit(int(bool(failed or not all(cdf.values()))))


if __name__=="__main__":
    if "--" in sys.argv:
        oracle(Path(sys.argv[-1]))
    else:
        main()
