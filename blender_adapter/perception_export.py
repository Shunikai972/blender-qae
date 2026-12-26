"""Explicit, copy-only checkpoint from a repair-enabled disposable worker."""
import bpy,hashlib
from pathlib import Path

MAX_BLEND=1<<30

def _hash(path):
    with path.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()

def export_copy(output_path):
    if not isinstance(output_path,str) or not output_path:raise ValueError('trusted export path required')
    root=Path(__file__).resolve().parent.parent
    base=(root/'target'/'aether_perception_exports').resolve(strict=True)
    target=(root/'target').resolve(strict=True)
    if not target.is_relative_to(root) or base.parent!=target:raise ValueError('invalid export root')
    dest=Path(output_path)
    parent=dest.parent.resolve(strict=True)
    if parent.parent!=base or not parent.name.startswith('export-') or dest.name!='scene.blend':raise ValueError('invalid export destination')
    dest=parent/'scene.blend'
    if dest.exists() or dest.is_symlink():raise ValueError('export file already exists')
    original=bpy.data.filepath;source=Path(original).resolve(strict=True)
    if not source.is_relative_to(root) or source==dest or source.stat().st_size>MAX_BLEND:raise ValueError('invalid source scene')
    # Image datablock edits are not reliably persisted by Save As. Fail explicitly
    # instead of claiming edited image buffers are preserved or packing user data.
    dirty=[i.name for i in bpy.data.images if i.is_dirty]
    if dirty:raise ValueError('export refused: unsaved image buffers require explicit persistence: '+', '.join(dirty[:8]))
    before=_hash(source)
    result=bpy.ops.wm.save_as_mainfile(filepath=str(dest),copy=True,relative_remap=True,check_existing=False,compress=True)
    if 'FINISHED' not in result or not dest.is_file() or dest.is_symlink():raise RuntimeError('copy save failed')
    if bpy.data.filepath!=original or _hash(source)!=before:raise RuntimeError('source scene changed unexpectedly')
    size=dest.stat().st_size
    if not 0<size<=MAX_BLEND:raise RuntimeError('export exceeds 1 GiB')
    return {'source_sha256':before,'source_unchanged':True,'copy_sha256':_hash(dest),'bytes':size,'source_saved':False,
            'copy_saved':True,'relative_remap':True,'external_assets_packed':False,
            'coverage':'explicit compressed .blend checkpoint; external resources and simulation caches remain dependencies, not embedded; dirty image buffers refused'}
