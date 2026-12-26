"""Explicit float buffer packing for a disposable worker only; never live."""
import math
from aether_perception.image_repair import _image,_buffer,_signature

class PackVerificationError(RuntimeError):pass

def pack_image(obj,slot,node_name,expected_signature,confirm):
    if confirm is not True:raise ValueError('explicit confirm_pack=true required')
    im=_image(obj,slot,node_name)
    if not im.is_float or im.library or im.users!=1 or not (im.source=='GENERATED' or (im.source=='FILE' and im.packed_file is not None)):
        raise ValueError('local single-user generated or packed float image required')
    if not im.is_dirty:raise ValueError('no unsaved image buffer to pack')
    w,h,c,data=_buffer(im);sig=_signature(im,w,h,c,data)
    if sig!=expected_signature:raise ValueError('stale image signature')
    if any(not math.isfinite(v) for v in data):raise ValueError('nonfinite image buffer')
    source=im.source;uid=im.session_uid
    try:
        im.pack()
        ww,hh,cc,after=_buffer(im)
        checked=_signature(im,ww,hh,cc,after)
        if checked!=sig or not im.is_float or im.is_dirty or im.packed_file is None or im.packed_file.size<=0 or uid!=im.session_uid:
            raise RuntimeError('packed image postcondition failed')
    except Exception as exc:
        # Packing can change datablock storage; no honest universal rollback.
        # Caller must quarantine this disposable session on any failed postcondition.
        raise PackVerificationError('pack failed verification; discard disposable session: '+str(exc)) from exc
    return {'image_uid':uid,'before_signature':sig,'after_signature':checked,'source_before':source,'source_after':im.source,
            'packed_bytes':im.packed_file.size,'all_pixels_and_color_metadata_unchanged':True,'dirty':False,'saved':False,
            'coverage':'selected float image buffer embedded in disposable Blender datablock; explicit copy export and reopen still required'}
