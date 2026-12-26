"""Compare the ordered Rust RNA metadata against live bpy, independently of timing."""
from pathlib import Path
import hashlib
import json
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
SOURCE = ROOT / "crates/aether_rna/src/generated_props.rs"


def compare(output):
    import bpy
    if bpy.app.version != (5, 2, 2) or not bpy.app.build_hash.startswith(b"d13f752e3b9c"):
        raise ValueError(bpy.app.version_string)
    bpy.context.scene.cycles.use_adaptive_sampling = False
    data = SOURCE.read_bytes()
    pattern = r'RnaPropInfo \{ struct_id: "(\w+)", id: "(\w+)", prop_type: "(\w+)", readonly: (true|false),'
    entries = {}
    for owner, key, kind, readonly in re.findall(pattern, data.decode("utf8")):
        entries.setdefault(owner, []).append((key, kind, readonly == "true"))
    if sum(map(len, entries.values())) != data.count(b"RnaPropInfo { struct_id:"):
        raise ValueError("Incomplete metadata parse")
    errors = {}
    checked = 0
    for owner, generated in entries.items():
        cls = getattr(bpy.types, owner, None)
        if cls is None:
            errors[owner] = "unavailable"
            continue
        props = cls.bl_rna.properties
        observed = [(p.identifier, p.type, p.is_readonly) for p in props]
        if observed != generated:
            errors[owner] = dict(actual=observed, generated=generated)
            continue
        first = {}
        for i, prop in enumerate(props):
            first.setdefault(prop.identifier, i)
        for key, i in first.items():
            if props[key].as_pointer() != props[i].as_pointer():
                errors[owner] = dict(lookup_mismatch=key)
                break
        checked += len(observed)
    result = dict(reference=bpy.app.version_string, build=bpy.app.build_hash.decode(),
                  source_sha256=hashlib.sha256(data).hexdigest(),
                  scope="Ordered generated Rust metadata and bpy first lookup only. No callbacks or native speed inference.",
                  groups=len(entries), failed=len(errors), ordered_properties=checked, errors=errors)
    output.write_text(json.dumps(result, indent=2), encoding="utf8")


if __name__ == "__main__":
    if "--" in sys.argv:
        compare(Path(sys.argv[-1]))
    else:
        with tempfile.TemporaryDirectory(dir=ROOT / "tests") as temp:
            path = Path(temp) / "report.json"
            subprocess.run([str(BLENDER), "--background", "--factory-startup", "--python-exit-code",
                            "1", "--python", str(Path(__file__).resolve()), "--", str(path)], check=True)
            data = json.loads(path.read_text("utf8"))
            (ROOT / "mapping/codex_w2_core_rna_order_report.json").write_bytes(path.read_bytes())
            print(data["groups"], data["ordered_properties"], data["failed"], list(data["errors"])[:10])
            sys.exit(int(bool(data["failed"])))
