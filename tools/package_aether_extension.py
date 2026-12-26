"""Build the AETHER 1.0.8 Blender extension directly from tracked adapter sources."""
from pathlib import Path
import argparse, hashlib, zipfile
ROOT = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--output', type=Path, default=ROOT/'target'/'aether_live_perception_1_0_8.zip')
args = parser.parse_args()
output = args.output.resolve()
output.parent.mkdir(parents=True, exist_ok=True)
source = (ROOT/'blender_adapter'/'aether_live.py').read_text(encoding='utf-8-sig')
old = 'sys.path.insert(0,str(Path(__file__).resolve().parent))\nimport aether_perception as api'
assert old in source, 'Expected source import pattern changed; review packaging'
source = source.replace(old, 'from . import aether_perception as api').replace('from aether_perception.', 'from .aether_perception.')
assert '"version":(1,0,0)' in source
source = source.replace('"version":(1,0,0)', '"version":(1,0,8)')
manifest = '''schema_version = "1.0.8"
id = "aether_live_perception"
version = "1.0.8"
name = "AETHER Live Perception"
tagline = "Structured local geometry queries and controlled repairs"
maintainer = "AETHER"
type = "add-on"
blender_version_min = "5.2.0"
license = ["SPDX:GPL-2.0-or-later"]

[permissions]
network = "Private loopback HTTP bridge, explicitly started by the user"
clipboard = "Copy connection information on request"
'''
entries={'__init__.py':source,'blender_manifest.toml':manifest}
for p in (ROOT/'blender_adapter'/'aether_perception').glob('*.py'):
    entries['aether_perception/'+p.name]=p.read_text(encoding='utf-8-sig')
with zipfile.ZipFile(output, 'x', compression=zipfile.ZIP_DEFLATED) as z:
    for name, content in sorted(entries.items()):
        info=zipfile.ZipInfo(name, date_time=(2026,12,26,0,0,0));info.compress_type=zipfile.ZIP_DEFLATED
        z.writestr(info, content.encode('utf-8'))
print(f'{len(entries)} entries; SHA256 {hashlib.sha256(output.read_bytes()).hexdigest()}')
print(output)
