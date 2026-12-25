"""R7 actual Geometry Nodes mesh transforms, selective face flip and merge-by-distance.
Oracle preparation, native comparator connected only after R6 snapshot/GO.
"""
from pathlib import Path
import copy,hashlib,json,math,subprocess,sys,tempfile
from codex_common import ROOT,HASH,blender
from verify_codex_w2_nodes import mesh as base_mesh,BODY as shared_body,normalize,error
def attr(name,domain,ty,values):return dict(name=name,domain=domain,values={ty:values})
def extra(raw):
    raw=copy.deepcopy(raw);n=len(raw['vertices'])
    raw['attributes'] += [
        attr('p_vec','POINT','Vec3',[[i*.25,-i*.125,i*.375]for i in range(n)]),
        attr('p_offset','POINT','Vec3',[[.5-i*.1,.25+i*.05,-.2*i]for i in range(n)])]
    total=sum(map(len,raw['faces']))
    raw['uvs']=[[[i+.125,j*.25+i*.1]for j in range(len(f))]for i,f in enumerate(raw['faces'])]
    raw['materials']=['A','B'];raw['face_material']=[i%2 for i in range(len(raw['faces']))];raw['smooth']=[i%2==1 for i in range(len(raw['faces']))]
    return raw
def weld_mesh(vertices,edges=(),faces=(),sel=None):
    n=len(vertices);raw=dict(vertices=vertices,edges=list(edges),faces=list(faces),attributes=[
        attr('point_mask','POINT','Bool',list(sel)if sel is not None else [True]*n),
        attr('point_int','POINT','Int',[3*i+1 for i in range(n)]),
        attr('point_float','POINT','Float',[.25+2*i for i in range(n)]),
        attr('point_bool','POINT','Bool',[i%2==0 for i in range(n)])])
    if edges:raw['attributes'] += [attr('edge_val','EDGE','Float',[1.+3*i for i in range(len(edges))]),attr('edge_int','EDGE','Int',[2*i+1 for i in range(len(edges))])]
    if faces:
        corners=sum(map(len,faces));raw['attributes'] += [attr('face_val','FACE','Float',[3.+i for i in range(len(faces))]),attr('corner_val','CORNER','Float',[2.+2*j for j in range(corners)]),attr('corner_int','CORNER','Int',[1+3*j for j in range(corners)])]
    return extra(raw)
def cases():
    cases=[]
    def add(name,node,raw=None,**s):
        cases.append(dict(name=name,node='GeometryNode'+node,mesh=extra(base_mesh())if raw is None else copy.deepcopy(raw),sockets=s))
    for label,params in [
        ('default',{}),('offset',{'Offset':{'Vec3':[.25,-1.25,2.]}}),
        ('point_mask',{'Selection':{'Text':'point_mask'},'Offset':{'Vec3':[.25,-1.25,2.]}}),
        ('face_mask',{'Selection':{'Text':'face_mask'},'Offset':{'Vec3':[.25,-1.25,2.]}}),
        ('none',{'Selection':{'Bool':False},'Offset':{'Vec3':[1.,2.,3.]}}),
        ('position_constant',{'Selection':{'Text':'point_mask'},'Position':{'Vec3':[2.,-3.,1.]},'Offset':{'Vec3':[.25,.5,.75]}}),
        ('position_and_offset_fields',{'Selection':{'Text':'point_mask'},'Position':{'Text':'p_vec'},'Offset':{'Text':'p_offset'}}),
        ('face_position',{'Position':{'Text':'face_val'},'Offset':{'Vec3':[.1,.2,.3]}}),
        ('position_self',{'Position':{'Text':'Position'},'Offset':{'Text':'Position'}}),
        ('adapt_offset',{'Offset':{'Text':'face_val'},'Selection':{'Text':'point_mask'}})
    ]:add('position.'+label,'SetPosition',**params)
    affine=[1.5,.25,-.5,2.,-.75,2.,.25,-3.,.5,.75,1.25,4.,0.,0.,0.,1.]
    perspective=affine[:12]+[.125,-.25,.375,2.]
    for label,s in [
        ('identity',{}),('translation',{'Translation':{'Vec3':[.25,-2.,3.]}}),
        ('trs',{'Translation':{'Vec3':[1.,-2.,.5]},'Rotation':{'Vec3':[.2,-.6,.8]},'Scale':{'Vec3':[.5,2.,1.5]}}),
        ('negative_scale',{'Translation':{'Vec3':[.25,1.,2.]},'Rotation':{'Vec3':[.5,.3,.2]},'Scale':{'Vec3':[-2.,.75,1.5]}}),
        ('zero_scale',{'Scale':{'Vec3':[1.,0.,2.]}}),
        ('quat',{'Rotation':{'Quat':[.75,.25,-.25,.25]},'Scale':{'Vec3':[1.25,2.,.5]}}),
        ('matrix_shear',{'Mode':{'Text':'Matrix'},'Transform':{'Matrix4':affine}}),
        ('matrix_perspective',{'Mode':{'Text':'Matrix'},'Transform':{'Matrix4':perspective}}),
        ('matrix_reflect',{'Mode':{'Text':'Matrix'},'Transform':{'Matrix4':[-2.,0.,0.,1.,0.,1.,0.,2.,0.,0.,1.5,-1.,0.,0.,0.,1.]}})
    ]:add('transform.'+label,'Transform',**s)
    quad=weld_mesh([[0,0,0],[1,0,0],[2,1,.25],[0,2,0],[3,0,.1]],[[0,1],[1,2],[2,3],[3,0],[1,4],[4,2]],[[0,1,2,3],[1,4,2]])
    quad['attributes'].append(attr('face_mask','FACE','Bool',[True,False]))
    for rawname,raw in [('tri',extra(base_mesh())),('quad',quad)]:
        for label,s in [('all',{'Bool':True}),('none',{'Bool':False}),('face',{'Text':'face_mask'}),('point',{'Text':'point_mask'})]:
            add(f'flip.{rawname}.{label}','FlipFaces',raw,Selection=s)
    pairs=weld_mesh([[0,0,0],[.03,0,0],[1,0,0],[1.04,0,0],[2,1,0]],[[0,1],[1,2]],sel=[True,True,True,True,True])
    chain=weld_mesh([[0,0,0],[.05,0,0],[.1,0,0],[1,0,0]],[[0,1],[1,2],[2,3]])
    mask=weld_mesh([[0,0,0],[.02,0,0],[.04,0,0],[1,0,0]],[[0,1],[1,2],[2,3]],sel=[True,False,True,True])
    collapse=weld_mesh([[0,0,0],[.03125,0,0],[1,1,0],[0,1,0],[2,1,0]],[[0,1],[1,2],[2,3],[3,0],[2,4]],[[0,1,2,3]])
    duplicate=weld_mesh([[0,0,0],[1,0,0],[0,1,0],[.015625,0,0],[1.015625,0,0],[.015625,1,0]],[[0,1],[1,2],[2,0],[3,4],[4,5],[5,3]],[[0,1,2],[3,4,5]])
    boundary=weld_mesh([[0,0,0],[.125,0,0],[1,1,1],[1,1,1]],[[0,1],[2,3]])
    for label,raw,dist in [('pairs',pairs,.1),('chain',chain,.08),('mask',mask,.1),('collapse',collapse,.125),('duplicate',duplicate,.08),('equal_threshold',boundary,.125),('zero_distance',boundary,0.)]:
        for mode in ('All','Connected'):
            add(f'merge.{label}.{mode}','MergeByDistance',raw,Mode={'Text':mode},Distance={'Float':dist},Selection={'Text':'point_mask'})
    add('merge.no_selection','MergeByDistance',pairs,Mode={'Text':'All'},Distance={'Float':.3},Selection={'Bool':False})
    return cases
BODY=shared_body.split("for c in json.loads((D/'cases.json').read_text(encoding='utf8')):")[0]+"""
for c in json.loads((D/'cases.json').read_text(encoding='utf8')):
    obj,m=create(c['mesh'],'source')
    raw=c['mesh']
    if raw.get('faces'):
        uv=m.uv_layers.new(name='ProbeUV')
        for p,row in zip(m.polygons,raw['uvs']):
            for i,v in zip(p.loop_indices,row):uv.data[i].uv=v
        for name in raw['materials']:
            material=bpy.data.materials.new(name);m.materials.append(material)
        for p,i,smooth in zip(m.polygons,raw['face_material'],raw['smooth']):
            p.material_index=i;p.use_smooth=smooth
    g=bpy.data.node_groups.new('w2_r7_case','GeometryNodeTree')
    for d in ('INPUT','OUTPUT'):g.interface.new_socket(name='Geometry',in_out=d,socket_type='NodeSocketGeometry')
    obj.modifiers.new('probe','NODES').node_group=g
    src=g.nodes.new('NodeGroupInput').outputs[0];dst=g.nodes.new('NodeGroupOutput').inputs[0]
    n=g.nodes.new(c['node'])
    g.links.new(src,n.inputs['Mesh' if c['node']=='GeometryNodeFlipFaces' else 'Geometry'])
    for k,data in c['sockets'].items():
        ty,v=next(iter(data.items()))
        s=n.inputs[k]
        if k=='Mode':s.default_value=v
        elif k in ('Position','Offset','Selection')and ty=='Text':
            if v=='Position':field=g.nodes.new('GeometryNodeInputPosition');g.links.new(field.outputs[0],s)
            else:
                field=g.nodes.new('GeometryNodeInputNamedAttribute');field.data_type='BOOLEAN'if k=='Selection'else'FLOAT_VECTOR'
                field.inputs['Name'].default_value=v;g.links.new(field.outputs['Attribute'],s)
        elif k=='Position'and ty=='Vec3':
            # Position has an implicit Position field even if the socket UI
            # default is edited. Link an actual constant vector explicitly.
            const=g.nodes.new('FunctionNodeInputVector');const.vector_dimensions=3;const.vector=v
            g.links.new(const.outputs[0],s)
        elif ty=='Matrix4':
            mn=g.nodes.new('FunctionNodeCombineMatrix')
            for col in range(4):
                for row in range(4):mn.inputs[f'Column {col+1} Row {row+1}'].default_value=v[row*4+col]
            g.links.new(mn.outputs[0],s)
        elif ty=='Quat':
            qn=g.nodes.new('FunctionNodeQuaternionToRotation')
            for key,x in zip('WXYZ',v):qn.inputs[key].default_value=x
            g.links.new(qn.outputs[0],s)
        else:s.default_value=v
    g.links.new(n.outputs[0],dst)
    ev=obj.evaluated_get(bpy.context.evaluated_depsgraph_get());a=ev.to_mesh()
    observed=result(a,{x['name']for x in raw['attributes']})
    uv=a.uv_layers.get('ProbeUV')
    observed['uvs']=[[list(uv.data[j].uv)for j in p.loop_indices]for p in a.polygons]if uv is not None else []
    observed['materials']=[p.material_index for p in a.polygons];observed['smooth']=[p.use_smooth for p in a.polygons]
    observed['face_normals']=[list(p.normal)for p in a.polygons]
    out[c['name']]={'source_edges':[list(x.vertices)for x in m.edges],'output':observed}
    ev.to_mesh_clear();bpy.data.objects.remove(obj,do_unlink=True);bpy.data.node_groups.remove(g);bpy.data.meshes.remove(m)
"""
def main():
    if '--oracle-only'not in sys.argv:raise SystemExit('R7 source not yet connected. Run --oracle-only.')
    source=cases()
    with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='codex_w2_r7_')as d:
        d=Path(d);(d/'cases.json').write_text(json.dumps(source),encoding='utf8');o=blender(d,BODY)
    assert o.keys()=={c['name']for c in source}
    print('Real Blender cases',len(o))
    for k,v in o.items():
        a=v['output']
        if k.startswith('merge.'):
            print(k,'verts',a['verts'],'edges',a['edges'],'faces',a['faces'],'attrs',a['attributes'],'uvs',a['uvs'])
        elif k.startswith('flip.'):
            print(k,'faces',a['faces'],'uvs',a['uvs'])
        elif k.startswith('transform.'):
            print(k,'verts',a['verts'][:2],'normals',a['face_normals'])
if __name__=='__main__':main()

