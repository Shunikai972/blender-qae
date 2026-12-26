import math


def image_samples(obj, slot, node_name, pixel_xy, snapshot_id):
    '''Read zero-based, bottom-left pixel samples from an already-loaded image.'''
    if type(slot) is not int or not 0 <= slot < len(obj.material_slots):
        raise ValueError('invalid material slot')
    material = obj.material_slots[slot].material
    if material is None or material.node_tree is None:
        raise ValueError('material has no node tree')
    if not isinstance(node_name, str):
        raise ValueError('invalid node name')
    node = material.node_tree.nodes.get(node_name)
    if node is None or node.name != node_name or node.bl_idname != 'ShaderNodeTexImage':
        raise ValueError('image texture node not found')
    image = node.image
    if image is None: raise ValueError('image missing')
    if not image.has_data and (image.source=="GENERATED" or (image.source=="FILE" and image.packed_file is not None)):
        # Hydrate embedded/created buffer only, never load an external path.
        _ = len(image.pixels)
    if not image.has_data:raise ValueError('image has no loaded pixel data')
    if image.source not in {'GENERATED', 'FILE'}:
        raise ValueError('unsupported image source')
    if not isinstance(pixel_xy,list) or not 1<=len(pixel_xy)<=128:raise ValueError("1..128 pixel coordinates required")
    width,height=image.size
    if width<=0 or height<=0:raise ValueError("invalid image dimensions")
    for p in pixel_xy:
        if not isinstance(p,list) or len(p)!=2 or any(type(v) is not int for v in p):raise ValueError("pixel coordinates must be integer pairs")
        if not 0<=p[0]<width or not 0<=p[1]<height:raise ValueError("pixel coordinate outside image")
    pixels = image.pixels
    channels = getattr(image, 'channels', 0)
    if type(channels) is not int or channels <= 0:
        if len(pixels) % (width * height):
            raise ValueError('cannot determine pixel channels')
        channels = len(pixels) // (width * height)
    if channels <= 0 or len(pixels) != width * height * channels:
        raise ValueError('invalid image pixel buffer length')
    samples=[]
    for x,y in pixel_xy:
        start=(y*width+x)*channels
        values=[float(v) if math.isfinite(float(v)) else None for v in pixels[start:start+channels]]
        samples.append({"pixel_xy":[x,y],"values":values})
    return {
        'snapshot_id': snapshot_id,
        'slot': slot,'object_uid':obj.session_uid,
        'node_name': node.name,
        'samples':samples,'origin':'bottom-left, zero-based',
        'dimensions': [width, height],
        'channels': channels,
        'color_space': image.colorspace_settings.name,
        'alpha_mode': image.alpha_mode,
        'session_uid': getattr(image, 'session_uid', None),
        'note': 'Blender pixel buffer; not evaluated shader output or display-referred color.',
    }
