import bpy
from pathlib import Path
root=Path(__file__).resolve().parents[2]
fixture=root/'tests/ref_cube_522.blend'
if not fixture.exists():
    bpy.ops.wm.read_factory_settings(use_empty=False)
    bpy.ops.wm.save_as_mainfile(filepath=str(fixture),copy=True,check_existing=False)
