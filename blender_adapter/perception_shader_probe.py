"""Read explicit scalar/color shader inputs via actual Cycles AOVs in a disposable scene."""
import bpy,math,uuid,hashlib
from pathlib import Path
from array import array

MAX_PROBES=8

def files(path,count):
    parent=Path(path).parent
    return [parent/'surfaceMaterial.exr']+[parent/f'surfaceProbe{i}.exr' for i in range(count)]

def prepare(layer,obj,probes,png_path):
    if not isinstance(probes,list) or not 1<=len(probes)<=MAX_PROBES:raise ValueError('1..8 shader probes required')
    if any(p.exists() or p.is_symlink() for p in files(png_path,len(probes))):raise ValueError('shader pass output already exists')
    plans=[];seen=set();ids={}
    for spec in probes:
        if not isinstance(spec,dict) or set(spec)!={'slot','node_name','input_identifier'}:raise ValueError('exact shader probe slot/node_name/input_identifier required')
        slot=spec['slot'];name=spec['node_name'];identifier=spec['input_identifier']
        if type(slot) is not int or not 0<=slot<len(obj.material_slots) or not isinstance(name,str) or not isinstance(identifier,str) or not name or not identifier:raise ValueError('invalid shader probe selector')
        mat=obj.material_slots[slot].material
        if mat is None or mat.library or mat.node_tree is None or mat.node_tree.library:raise ValueError('local material node tree required')
        node=mat.node_tree.nodes.get(name)
        if node is None or node.mute:raise ValueError('shader probe node unavailable or muted')
        matches=[s for s in node.inputs if s.identifier==identifier]
        if len(matches)!=1:raise ValueError('exact unique input identifier required')
        sock=matches[0];kind=sock.type
        if kind not in ('VALUE','RGBA') or not sock.enabled:raise ValueError('enabled scalar/color input required')
        key=(mat.as_pointer(),node.name,sock.identifier)
        if key in seen:raise ValueError('duplicate shader probe')
        seen.add(key)
        links=list(sock.links)
        if len(links)>1 or (links and (not links[0].is_valid or getattr(links[0],'is_muted',False) or links[0].from_socket.type not in ('VALUE','RGBA'))):raise ValueError('one supported scalar/color input link required')
        upstream=links[0].from_socket if links else None
        value=None if upstream else (float(sock.default_value) if kind=='VALUE' else list(sock.default_value))
        if value is not None and not all(math.isfinite(x) for x in ([value] if kind=='VALUE' else value)):raise ValueError('nonfinite socket default')
        index=ids.setdefault(mat.as_pointer(),len(ids)+1)
        plans.append((spec,mat,node,sock,kind,upstream,value,index))
    # All selectors checked before disposable material/index changes.
    layer.use_pass_material_index=True
    for mat in bpy.data.materials:
        index=ids.get(mat.as_pointer(),0)
        if mat.pass_index!=index:mat.pass_index=index
        if mat.pass_index!=index:raise RuntimeError('material index assignment failed')
    result=[]
    for i,(spec,mat,node,sock,kind,upstream,value,index) in enumerate(plans):
        aov=layer.aovs.add();aov.name='AETHER_'+uuid.uuid4().hex[:20];aov.type='VALUE' if kind=='VALUE' else 'COLOR'
        out=mat.node_tree.nodes.new('ShaderNodeOutputAOV');out.aov_name=aov.name
        dest=out.inputs['Value' if kind=='VALUE' else 'Color']
        if upstream:mat.node_tree.links.new(upstream,dest)
        else:dest.default_value=value
        result.append({'probe_index':i,'slot':spec['slot'],'material_name':mat.name,'material_pass_id':index,'node_name':node.name,'input_identifier':sock.identifier,
            'type':'scalar' if kind=='VALUE' else 'color_rgb_linear','linked':upstream is not None,'aov_name':aov.name})
    return result

def wire(group,rl,surface,plans):
    surface.file_output_items.new('FLOAT','Material');group.links.new(rl.outputs['Material Index'],surface.inputs['Material'])
    for p in plans:
        if p['aov_name'] not in rl.outputs or not rl.outputs[p['aov_name']].enabled:raise RuntimeError('AOV output unavailable')
        name=f"Probe{p['probe_index']}";surface.file_output_items.new('FLOAT' if p['type']=='scalar' else 'RGBA',name);group.links.new(rl.outputs[p['aov_name']],surface.inputs[name])

def _read(path,width,height,rows,channels):
    if not path.is_file() or path.stat().st_size>32*1024*1024:raise RuntimeError('shader pass missing or oversized')
    with path.open('rb') as f:sha=hashlib.file_digest(f,'sha256').hexdigest()
    im=bpy.data.images.load(str(path),check_existing=False)
    try:
        if list(im.size)!=[width,height] or not im.is_float or im.channels!=4:raise RuntimeError('shader pass layout mismatch')
        data=array('f',[0.0])*(width*height*4);im.pixels.foreach_get(data);values=[]
        for row in rows:
            x,y=row['pixel_top_left'];i=4*((height-1-y)*width+x);v=list(data[i:i+channels]);values.append((v[0] if channels==1 else v) if all(math.isfinite(a) for a in v) else None)
        return values,{'sha256':sha,'color_space':im.colorspace_settings.name}
    finally:bpy.data.images.remove(im)

def read(png_path,width,height,surface_report,plans):
    paths=files(png_path,len(plans));rows=surface_report['samples'];material_values,material_evidence=_read(paths[0],width,height,rows,1)
    for row,v in zip(rows,material_values):
        row['rendered_material_probe_id']=int(round(v)) if row['selected_object_at_pixel'] and v is not None and 0<=v<=MAX_PROBES and abs(v-round(v))<=1e-4 else None
        row['shader_probe_values']=[None]*len(plans)
    evidence=[]
    for path,p in zip(paths[1:],plans):
        values,ev=_read(path,width,height,rows,1 if p['type']=='scalar' else 3);evidence.append({'probe_index':p['probe_index'],**ev})
        for row,value in zip(rows,values):
            if row['rendered_material_probe_id']==p['material_pass_id']:row['shader_probe_values'][p['probe_index']]=value
    return {'probes':plans,'material_index_evidence':material_evidence,'aov_evidence':evidence,
            'coverage':'Actual Cycles AOV evaluation of exact selected top-level scalar/RGB input graph at shading pixels, gated by target object and material index passes. Null when material not matched. AOV can evaluate graph even when shader branch is unused; not proof of final BSDF contribution. Render passes may differ in antialiasing and edge sampling. RGB values omit alpha. Material index 0 means unrequested material; IDs are review-local.'}
