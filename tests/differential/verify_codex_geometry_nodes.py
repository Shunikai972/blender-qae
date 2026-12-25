"""Blender 5.2.2 GN modifier vs aether_nodes::eval_blender_node on the same fixtures.

No sorted or rounded coordinates: surface sample index, ID and attributes must agree
point-for-point. A child process failure or missing result never counts as a pass.
"""
from pathlib import Path
import datetime, hashlib, json, math, os, subprocess, sys, tempfile, time
from codex_common import ROOT, HASH, blender

NODE = "GeometryNodeDistributePointsOnFaces"
BLENDER = "5.2.2 LTS"
def attr(n,d,ty,values):
    return {"name":n,"domain":d,"values":{ty:values}}
def fixture(name,mode,seed=0,dist=.32,factor=1.,mask=True,dens=16.,v=None,faces=None):
    v=v or [[0,0,0],[2,0,.4],[1.75,1,1.125],[-.25,1,.1]]
    faces=faces if faces is not None else [[0,1,2],[0,2,3]]
    a=[attr("weight","POINT","Float",[1,-1,.25,3]),
       attr("facing","FACE","Int",[-7,16777221]),
       attr("paint","CORNER","Vec3",[[1,0,0],[.5,1,0],[.25,1,1],[0,0,1],[1,.25,0],[0,0,.4]]),
       attr("selected","POINT","Bool",[True,False,True,False])]
    def socket(x):
        return {"Text":x} if isinstance(x,str) else {"Float":float(x)}
    sockets={"Seed":{"Int":seed},"Mode":{"Text":mode},"Selection":({"Text":mask} if isinstance(mask,str) else {"Bool":mask})}
    if mode=="POISSON": sockets.update({"Distance Min":socket(dist),"Density Max":socket(dens),"Density Factor":socket(factor)})
    else:sockets["Density"]=socket(dens)
    return dict(name=name,node=NODE,input="Mesh",vertices=v,faces=faces,attributes=a,sockets=sockets)

def sweep_case(label,cyclic=False,profile='closed',caps=False,tilt=False):
    c=curve_case('sweep_'+label,'CurveToMesh','SWEEP',cyclic=cyclic)
    c.update(sockets={'Scale':{'Float':.8},'Fill Caps':{'Bool':caps}})
    if tilt:
        c['tilt']=[0.,.75,-.4,1.3];c['attributes'].append(attr('tilt','POINT','Float',c['tilt']))
    if profile!='absent':
        v=[[.35,-.1,.2],[-.2,.5,0.],[-.1,-.4,-.17]]
        c['other']={'vertices':v,'edges':[[0,1],[1,2]]+([[2,0]] if profile=='closed' else []),'faces':[],'cyclic':profile=='closed'}
    return c

def subdiv_case(level,tri=False):
    if tri:v=[[0,0,0],[1,.25,0],[.5,1.25,1.5]];f=[[0,1,2]]
    else:v=[[0,0,0],[1,0,.25],[2,0,0],[0,1,.5],[1,1,.75],[2,1,-.25]];f=[[0,1,4,3],[1,2,5,4]]
    return dict(name=('subdivide_triangle' if tri else 'subdivide_fold')+str(level),node='GeometryNodeSubdivideMesh',input='Mesh',
        vertices=v,faces=f,attributes=[attr('weight','POINT','Float',[float(i) for i in range(len(v))]),
        attr('per_face','FACE','Int',[37+i for i in range(len(f))]),attr('per_corner','CORNER','Float',[.25*i for i in range(sum(map(len,f)))])],
        sockets={'Level':{'Int':level}})
def boolean_case(op,offset,label,solver='EXACT',concave=False):
    polys=[(0,0),(2,0),(2,1),(.8,1),(.8,2),(0,2)] if concave else [(0,0),(2,0),(2,2),(0,2)]
    def prism(points,shift):
        n=len(points);v=[[x+shift[0],y+shift[1],z+shift[2]] for z in (0.,2.) for x,y in points]
        faces=[list(range(n-1,-1,-1)),list(range(n,2*n))]+[[i,(i+1)%n,(i+1)%n+n,i+n]for i in range(n)]
        return dict(vertices=v,faces=faces)
    a=prism(polys,[0,0,0]);b=prism([(0,0),(2,0),(2,2),(0,2)],offset)
    return dict(name=f'boolean_{op.lower()}_{label}_{solver.lower()}',node='GeometryNodeMeshBoolean',input='Mesh 1',
        **a,attributes=[],sockets={'Operation':{'Text':op}},solver=solver,other=b)
def bezier_case(type_name,cyclic=False):
    c=curve_case('bezier_'+type_name.lower()+('_cyclic' if cyclic else '_open'),'CurveToPoints','EVALUATED',cyclic=cyclic)
    v=c['vertices'];n=len(v);code={'FREE':0,'AUTO':1,'VECTOR':2,'ALIGNED':3}[type_name]
    left=[[x-.25,y+.125,z-.2] for x,y,z in v]; right=[[x+.5,y-.25,z+.4] for x,y,z in v]
    c.update(bezier_type=type_name,handle_left=left,handle_right=right)
    c['attributes']=[attr('curve_type','CURVE','Int',[1]),attr('resolution','CURVE','Int',[5]),attr('handle_type_left','POINT','Int',[code]*n),
        attr('handle_type_right','POINT','Int',[code]*n),attr('handle_left','POINT','Vec3',left),attr('handle_right','POINT','Vec3',right)]
    return c
def nurbs_case(mode,cyclic=False,custom=False):
    v=[[0,0,0],[.5,2,.1],[1.3,-1,.6],[2.5,2.1,1.2],[3.3,-.25,1.7],[4.0,1.1,.5],[5.3,-1,.65]]
    weights=[1.,.75,2.,1.5,.5,1.2,1.3]
    attrs=[attr('curve_type','CURVE','Int',[2]),attr('resolution','CURVE','Int',[5]),attr('nurbs_order','CURVE','Int',[4]),
        attr('nurbs_knots_mode','CURVE','Int',[mode]),attr('nurbs_weight','POINT','Float',weights)]
    if custom:attrs.append(attr('nurbs_knots','KNOT','Float',[0,0,0,0,1,1,1,2,2,2,2]))
    return dict(name='nurbs_'+str(mode)+('_cyclic' if cyclic else '_open')+('_custom_repeated' if custom else ''),
        node='GeometryNodeCurveToPoints',input='Curve',vertices=v,edges=[[i,i+1]for i in range(len(v)-1)]+([[len(v)-1,0]]if cyclic else []),
        faces=[],attributes=attrs,sockets={'Mode':{'Text':'EVALUATED'}},cyclic=cyclic,catmull_rom=False,nurbs_mode=mode,weights=weights)
def instance_case(nested=False):
    stages=[dict(start=[1.,-.3,2.],offset=[2.,0,1.],count=2,rotation=[.3,-.6,.25],scale=[2.,.5,1.25])]
    if nested:stages.append(dict(start=[0.,-2.,1.4],offset=[-2.25,1.75,0],count=2,rotation=[-.25,.2,1.1],scale=[-.75,2.,.8]))
    attrs=[attr('weight','POINT','Float',[.4,.8,-1.,3.]),attr('per_face','FACE','Int',[19])]
    if not nested:attrs.append(attr('id','POINT','Int',[12,-3,44,88]))
    return dict(name=('inst_nested_trs' if nested else 'inst_prototype_ids'),node='GeometryNodeRealizeInstances',input='InstancePrototype',
        vertices=[[0,0,0],[1,.2,0],[0,.8,.25],[0,-1.,1.]],edges=[[0,1],[1,2],[2,0],[2,3]],faces=[[0,1,2]],attributes=attrs,sockets={},stages=stages)
def quad_case(method,tie=False,masked=False):
    v=[[0,0,0],[2.,0,0],[1.4,1.3,0],[-.15,1,0]]
    if tie:v=[[0,0,0],[1,0,0],[1,1,0],[0,1,0]]
    return dict(name='quad_'+method.lower().replace(' ','_')+('_tie' if tie else '')+('_mask' if masked else ''),
        node='GeometryNodeTriangulate',input='Mesh',vertices=v,faces=[[0,1,2,3]],attributes=[
        attr('per_corner','CORNER','Float',[-2.,.25,4.,7.]),attr('per_face','FACE','Int',[37])],
        sockets={'Quad Method':{'Text':method},'Selection':{'Bool':not masked}})
def volume(name,mode,cells,voxel=1.,tiles=None,**params):
    sockets={"Mode":{"Text":mode}}
    for k,v in params.items():sockets[k]={('Vec3' if isinstance(v,list) else 'Int' if isinstance(v,int) else 'Float'):v}
    return dict(name=name,node="GeometryNodeDistributePointsInVolume",input="Volume",vertices=[],faces=[],
                volume_cells=cells,volume_tiles=tiles or [],voxel_size=voxel,sockets=sockets)

def surface_output(output,index,flat=False):
    c=fixture(output.lower()+('_pole' if flat else '_tilt'),"POISSON",11,dist=.15)
    c['sockets'].update(Output={'Text':output},Index={'Int':index})
    if flat:c['vertices']=[[p[0],p[1],0.] for p in c['vertices']]
    return c

def curve_case(name,node,mode,cyclic=False,cat=False,**params):
    v=[[0,0,0],[.15,1,-.25],[2,1.25,1.125],[3.75,-1,.3]]
    e=[[0,1],[1,2],[2,3]]+([[3,0]] if cyclic else [])
    at=[attr("curve_type","CURVE","Int",[3 if cat else 0]),attr("resolution","CURVE","Int",[5])]
    sockets={"Mode":{"Text":mode}}
    sockets.update({k:{"Int" if isinstance(x,int) else "Float":x} for k,x in params.items()})
    return dict(name=name,node="GeometryNode"+node,input="Curve",vertices=v,edges=e,faces=[],attributes=at,sockets=sockets,
                cyclic=cyclic,catmull_rom=cat)

def fixtures():
    return [fixture("random_tilted_seed0","RANDOM"),fixture("random_negative_seed","RANDOM",-19),
            fixture("random_named_point_mask","RANDOM",17,mask="selected"),
            fixture("random_named_density","RANDOM",123,dens="weight"),
            fixture("random_zero_density","RANDOM",0,dens=0),
            fixture("poisson_dist0","POISSON",7,dist=0),
            fixture("poisson_neighbor_triangles","POISSON",7),
            fixture("poisson_density_factor","POISSON",-3,dist=.16,factor=.37),
            fixture("poisson_named_factor_mask","POISSON",23,dist=.13,factor="weight",mask="selected"),
            fixture("poisson_zero_factor","POISSON",0,dist=.2,factor=0),
            fixture("poisson_large_distance","POISSON",57,dist=10),
            sweep_case('wire',profile='absent'),sweep_case('ribbon',profile='open'),sweep_case('capped',caps=True),sweep_case('tilted',tilt=True),sweep_case('cyclic_seam',cyclic=True),
            subdiv_case(1),subdiv_case(2),subdiv_case(1,tri=True),
            boolean_case('UNION',[3,0,0],'disjoint'),boolean_case('INTERSECT',[3,0,0],'disjoint'),
            boolean_case('DIFFERENCE',[1,0,0],'coplanar'),boolean_case('INTERSECT',[.25,.25,.5],'offset'),
            boolean_case('UNION',[2,0,0],'touching'),boolean_case('INTERSECT',[.25,.25,.5],'concave',concave=True),
            boolean_case('INTERSECT',[.25,.25,.5],'offset','FLOAT'),boolean_case('INTERSECT',[.25,.25,.5],'offset','MANIFOLD'),
            bezier_case('FREE'),bezier_case('AUTO'),bezier_case('VECTOR'),bezier_case('ALIGNED'),bezier_case('AUTO',True),
            nurbs_case(0),nurbs_case(1),nurbs_case(0,True),nurbs_case(1,True),nurbs_case(3,custom=True),
            instance_case(),instance_case(nested=True),quad_case("Fixed"),quad_case("Fixed Alternate"),quad_case("Shortest Diagonal"),quad_case("Longest Diagonal"),
            quad_case("Beauty"),quad_case("Shortest Diagonal",tie=True),quad_case("Fixed",masked=True),
            volume("vdb_random_one","RANDOM",[[[0,0,0],1.]],Seed=0,Density=3.),
            volume("vdb_random_sparse_neg","RANDOM",[[[-32769,2,-31],1.5],[[-7,1,7],.25],[[130,9,1],2.]],Seed=-5,Density=1.75),
            volume("vdb_random_tile","RANDOM",[],voxel=.5,tiles=[[[0,0,0],8,.5]],Seed=32,Density=.25),
            volume("vdb_grid_sparse","GRID",[[[-9,-1,2],.6],[[23047,122,-80],1.2],[[0,0,0],.2]],voxel=.5,Spacing=[.25,.25,.5],Threshold=.5),
            volume("vdb_grid_active_tile","GRID",[],voxel=.5,tiles=[[[8,0,-8],8,1.]],Spacing=[1.,1.,1.],Threshold=.1),
            surface_output("Normal",3),surface_output("Rotation",4),surface_output("Rotation",2,flat=True),
            curve_case("catmull_open","CurveToPoints","EVALUATED",cat=True),
            curve_case("catmull_cyclic","CurveToPoints","EVALUATED",cyclic=True,cat=True),
            curve_case("points_count_open","CurveToPoints","COUNT",Count=8),
            curve_case("points_length_open","CurveToPoints","LENGTH",Length=.78),
            curve_case("resample_one","ResampleCurve","COUNT",Count=1),
            curve_case("resample_length","ResampleCurve","LENGTH",Length=.75),
            curve_case("resample_count_cyclic","ResampleCurve","COUNT",cyclic=True,Count=9),
            curve_case("trim_between_controls","TrimCurve","FACTOR",Start=.21,End=.83),
            curve_case("trim_exact_length","TrimCurve","LENGTH",Start=.57,End=3.79),
            curve_case("trim_reversed_open","TrimCurve","FACTOR",Start=.61,End=.2),
            curve_case("trim_wrapped_cycle","TrimCurve","FACTOR",cyclic=True,Start=.79,End=.2)]

BODY = """
for case in json.loads((D/'cases.json').read_text(encoding='utf8')):
    if case['input']=='Volume':
        import openvdb as v
        cells=case['volume_cells']; mode=case['sockets']['Mode']['Text']; voxel=case['voxel_size']
        b=v.FloatGrid(0.0);b.name="density";b.gridClass=v.GridClass.FOG_VOLUME
        b.transform=v.createLinearTransform(voxelSize=voxel)
        ac=b.getAccessor()
        for co,val in cells:ac.setValueOn(tuple(co),val)
        for at,side,val in case.get('volume_tiles',[]):b.fill(tuple(at),tuple(x+side-1 for x in at),val,True)
        if case.get('volume_tiles'):b.prune()
        path=str(D/(case['name']+'.vdb'));v.write(path,grids=[b])
        vol=bpy.data.volumes.new('volume_data');vol.filepath=path
        ov=bpy.data.objects.new('source_volume',vol);bpy.context.scene.collection.objects.link(ov)
        me=bpy.data.meshes.new('out_mesh');o=bpy.data.objects.new('out',me);bpy.context.scene.collection.objects.link(o)
        g=bpy.data.node_groups.new('probe','GeometryNodeTree');g.interface.new_socket(name='Geometry',in_out='OUTPUT',socket_type='NodeSocketGeometry')
        o.modifiers.new('probe','NODES').node_group=g;dst=g.nodes.new('NodeGroupOutput').inputs[0]
        oi=g.nodes.new('GeometryNodeObjectInfo');oi.inputs['Object'].default_value=ov
        n=g.nodes.new('GeometryNodeDistributePointsInVolume');g.links.new(oi.outputs['Geometry'],n.inputs['Volume'])
        n.inputs['Mode'].default_value=mode.title()
        for k,obj in case['sockets'].items():
            if k not in ('Mode','Volume'):n.inputs[k].default_value=next(iter(obj.values()))
        pt=g.nodes.new('GeometryNodePointsToVertices');g.links.new(n.outputs['Points'],pt.inputs['Points']);g.links.new(pt.outputs[0],dst)
        ev=o.evaluated_get(bpy.context.evaluated_depsgraph_get());m=ev.to_mesh();out[case['name']]=dict(verts=[list(q.co) for q in m.vertices],edges=[],faces=[],attributes={})
        ev.to_mesh_clear();bpy.data.objects.remove(o,do_unlink=True);bpy.data.objects.remove(ov,do_unlink=True)
        bpy.data.node_groups.remove(g);bpy.data.meshes.remove(me);bpy.data.volumes.remove(vol)
        continue
    if case['input']=='Curve':
        c=bpy.data.curves.new('control','CURVE');c.dimensions='3D'
        sp=c.splines.new('NURBS' if 'nurbs_mode' in case else 'BEZIER' if 'bezier_type' in case else 'POLY');sp.use_cyclic_u=case['cyclic']
        if 'bezier_type' in case:
            sp.resolution_u=c.resolution_u=5;sp.bezier_points.add(len(case['vertices'])-1)
            for i,(pt,p) in enumerate(zip(sp.bezier_points,case['vertices'])):
                pt.handle_left_type=pt.handle_right_type='FREE';pt.co=p;pt.handle_left=case['handle_left'][i];pt.handle_right=case['handle_right'][i]
            for pt in sp.bezier_points:pt.handle_left_type=pt.handle_right_type=case['bezier_type']
        else:
            sp.points.add(len(case['vertices'])-1)
            for i,(pt,p) in enumerate(zip(sp.points,case['vertices'])):pt.co=(*p,case.get('weights',[1.]*len(sp.points))[i])
        if 'tilt' in case:
            for pt,t in zip(sp.points,case['tilt']):pt.tilt=t
        if 'nurbs_mode' in case:
            sp.order_u=4;sp.resolution_u=c.resolution_u=5
            sp.use_endpoint_u=case['nurbs_mode'] in (1,3);sp.use_bezier_u=case['nurbs_mode'] in (2,3)
        o=bpy.data.objects.new('curve_case',c);bpy.context.scene.collection.objects.link(o)
        g=bpy.data.node_groups.new('curve_probe','GeometryNodeTree')
        for d in ['INPUT','OUTPUT']: g.interface.new_socket(name='Geometry',in_out=d,socket_type='NodeSocketGeometry')
        o.modifiers.new('probe','NODES').node_group=g
        geom=g.nodes.new('NodeGroupInput').outputs[0];dst=g.nodes.new('NodeGroupOutput').inputs[0]
        if case['catmull_rom']:
            ty=g.nodes.new('GeometryNodeCurveSplineType');ty.spline_type='CATMULL_ROM';g.links.new(geom,ty.inputs['Curve'])
            rs=g.nodes.new('GeometryNodeSetSplineResolution');rs.inputs['Resolution'].default_value=5;g.links.new(ty.outputs[0],rs.inputs['Geometry']);geom=rs.outputs[0]
        n=g.nodes.new(case['node']);g.links.new(geom,n.inputs['Curve'])
        if case['node']=='GeometryNodeCurveToMesh':
            if 'other' in case:
                p=case['other'];sec=bpy.data.curves.new('asymmetric_profile','CURVE');sec.dimensions='3D'
                prof=sec.splines.new('POLY');prof.use_cyclic_u=p['cyclic'];prof.points.add(len(p['vertices'])-1)
                for pt,xyz in zip(prof.points,p['vertices']):pt.co=(*xyz,1.)
                ob=bpy.data.objects.new('profile_path',sec);bpy.context.scene.collection.objects.link(ob)
                info=g.nodes.new('GeometryNodeObjectInfo');info.inputs['Object'].default_value=ob;g.links.new(info.outputs['Geometry'],n.inputs['Profile Curve'])
            for k,v in case['sockets'].items():n.inputs[k].default_value=next(iter(v.values()))
            g.links.new(n.outputs[0],dst);ev=o.evaluated_get(bpy.context.evaluated_depsgraph_get());m=ev.to_mesh()
            out[case['name']]=dict(verts=[list(v.co)for v in m.vertices],edges=[list(e.vertices) for e in m.edges],faces=[list(f.vertices)for f in m.polygons],attributes={})
            ev.to_mesh_clear();bpy.data.objects.remove(o,do_unlink=True);bpy.data.node_groups.remove(g);bpy.data.curves.remove(c)
            if 'other' in case:bpy.data.objects.remove(ob,do_unlink=True);bpy.data.curves.remove(sec)
            continue
        mode=case['sockets']['Mode']['Text']
        if case['node']=='GeometryNodeResampleCurve':
            n.inputs['Mode'].default_value=mode.title()
        else:n.mode=mode
        for k,obj in case['sockets'].items():
            if k=='Mode':continue
            socket=next(s for s in n.inputs if s.name==k and s.enabled)
            socket.default_value=next(iter(obj.values()))
        conv=g.nodes.new('GeometryNodePointsToVertices' if case['node'].endswith('CurveToPoints') else 'GeometryNodeCurveToMesh')
        g.links.new(n.outputs[0],conv.inputs[0]);g.links.new(conv.outputs[0],dst)
        ev=o.evaluated_get(bpy.context.evaluated_depsgraph_get());m=ev.to_mesh()
        out[case['name']]=dict(verts=[list(v.co) for v in m.vertices],edges=[list(e.vertices) for e in m.edges],faces=[list(f.vertices) for f in m.polygons],attributes={})
        ev.to_mesh_clear();bpy.data.objects.remove(o,do_unlink=True);bpy.data.node_groups.remove(g);bpy.data.curves.remove(c)
        continue
    c=bpy.data.meshes.new('control');c.from_pydata(case['vertices'],case.get('edges',[]),case['faces'])
    tmap={'Float':'FLOAT','Int':'INT','Bool':'BOOLEAN','Vec3':'FLOAT_VECTOR'}
    for a in case.get('attributes',[]):
        typ,vals=next(iter(a['values'].items())); name=a['name']
        if a['domain']=='CURVE':continue
        dst=c.attributes.new(name,tmap[typ],a['domain'])
        for d,v in zip(dst.data,vals):
            if typ=='Vec3': d.vector=v
            else: d.value=v
    o=bpy.data.objects.new('case',c);bpy.context.scene.collection.objects.link(o)
    g=bpy.data.node_groups.new('probe','GeometryNodeTree')
    for d in ['INPUT','OUTPUT']: g.interface.new_socket(name='Geometry',in_out=d,socket_type='NodeSocketGeometry')
    o.modifiers.new('probe','NODES').node_group=g
    geom=g.nodes.new('NodeGroupInput').outputs[0]; dst=g.nodes.new('NodeGroupOutput').inputs[0]
    n=g.nodes.new(case['node'])
    if case['node']=='GeometryNodeMeshBoolean':
        other=case['other'];sec=bpy.data.meshes.new('solid_b');sec.from_pydata(other['vertices'],[],other['faces'])
        ob=bpy.data.objects.new('second_solid',sec);bpy.context.scene.collection.objects.link(ob)
        oi=g.nodes.new('GeometryNodeObjectInfo');oi.inputs['Object'].default_value=ob
        n.operation=case['sockets']['Operation']['Text'];n.solver=case['solver']
        g.links.new(geom,n.inputs['Mesh 1'] if n.operation=='DIFFERENCE' else n.inputs['Mesh 2'])
        g.links.new(oi.outputs['Geometry'],n.inputs['Mesh 2']);g.links.new(n.outputs['Mesh'],dst)
        ev=o.evaluated_get(bpy.context.evaluated_depsgraph_get());m=ev.to_mesh()
        out[case['name']]=dict(verts=[list(q.co) for q in m.vertices],edges=[list(e.vertices) for e in m.edges],faces=[list(f.vertices) for f in m.polygons],attributes={})
        ev.to_mesh_clear();bpy.data.objects.remove(o,do_unlink=True);bpy.data.objects.remove(ob,do_unlink=True);bpy.data.node_groups.remove(g);bpy.data.meshes.remove(c);bpy.data.meshes.remove(sec);continue
    if case['input']=='InstancePrototype':
        proto=geom
        for stage in case['stages']:
            ln=g.nodes.new('GeometryNodeMeshLine');ln.inputs['Count'].default_value=stage['count'];ln.inputs['Start Location'].default_value=stage['start']
            ln.inputs['Offset'].default_value=stage['offset']
            ip=g.nodes.new('GeometryNodeInstanceOnPoints');g.links.new(ln.outputs[0],ip.inputs['Points']);g.links.new(proto,ip.inputs['Instance'])
            ip.inputs['Rotation'].default_value=stage['rotation'];ip.inputs['Scale'].default_value=stage['scale'];proto=ip.outputs[0]
        g.links.new(proto,n.inputs['Geometry']);g.links.new(n.outputs[0],dst)
        ev=o.evaluated_get(bpy.context.evaluated_depsgraph_get());m=ev.to_mesh()
        attrs={a['name']:{next(iter(a['values'])):[d.value for d in m.attributes[a['name']].data]} for a in case['attributes']}
        out[case['name']]=dict(verts=[list(q.co) for q in m.vertices],edges=[list(e.vertices) for e in m.edges],faces=[list(f.vertices) for f in m.polygons],attributes=attrs)
        ev.to_mesh_clear();bpy.data.objects.remove(o,do_unlink=True);bpy.data.node_groups.remove(g);bpy.data.meshes.remove(c);continue
    if case['node'] in ('GeometryNodeSubdivideMesh','GeometryNodeTriangulate'):
        g.links.new(geom,n.inputs['Mesh'])
        for k,obj in case['sockets'].items():n.inputs[k].default_value=next(iter(obj.values()))
        g.links.new(n.outputs[0],dst)
        ev=o.evaluated_get(bpy.context.evaluated_depsgraph_get());m=ev.to_mesh()
        attrs={a['name']:{next(iter(a['values'])):[d.value for d in m.attributes[a['name']].data]} for a in case['attributes']}
        out[case['name']]=dict(verts=[list(q.co) for q in m.vertices],edges=[list(e.vertices) for e in m.edges],faces=[list(f.vertices) for f in m.polygons],attributes=attrs)
        ev.to_mesh_clear();bpy.data.objects.remove(o,do_unlink=True);bpy.data.node_groups.remove(g);bpy.data.meshes.remove(c);continue
    g.links.new(geom,n.inputs['Mesh']); n.distribute_method=case['sockets']['Mode']['Text']
    for k,obj in case['sockets'].items():
        if k in ('Mode','Output','Index'):continue
        ty,v=next(iter(obj.items()))
        if ty=='Text':
            at=g.nodes.new('GeometryNodeInputNamedAttribute')
            at.data_type='BOOLEAN' if k=='Selection' else 'FLOAT'
            at.inputs['Name'].default_value=v
            g.links.new(at.outputs['Attribute'],n.inputs[k])
        else:n.inputs[k].default_value=v
    flow=n.outputs['Points']
    requested=case['sockets'].get('Output',{}).get('Text')
    if requested:
        st=g.nodes.new('GeometryNodeStoreNamedAttribute');st.data_type='FLOAT_VECTOR' if requested=='Normal' else 'QUATERNION'
        st.domain='POINT';st.inputs['Name'].default_value='check_output'
        g.links.new(flow,st.inputs['Geometry']);g.links.new(n.outputs[requested],st.inputs['Value'])
        flow=st.outputs[0]
    for k,t in [('id','INT'),('radius','FLOAT')]:
        named=g.nodes.new('GeometryNodeInputNamedAttribute'); named.data_type=t; named.inputs['Name'].default_value=k
        st=g.nodes.new('GeometryNodeStoreNamedAttribute'); st.data_type=t; st.domain='POINT'
        st.inputs['Name'].default_value='check_'+k
        g.links.new(flow,st.inputs['Geometry']);g.links.new(named.outputs['Attribute'],st.inputs['Value'])
        flow=st.outputs[0]
    pt=g.nodes.new('GeometryNodePointsToVertices');g.links.new(flow,pt.inputs['Points'])
    g.links.new(pt.outputs[0],dst)
    ev=o.evaluated_get(bpy.context.evaluated_depsgraph_get());m=ev.to_mesh()
    attrs={}
    for k,typ in [('id','Int'),('radius','Float')]+[(a['name'],next(iter(a['values']))) for a in case['attributes']]:
        name=('check_'+k) if k in ('id','radius') else k
        if not len(m.vertices):attrs[k]={typ:[]};continue
        a=m.attributes[name]
        attrs[k]={typ:[list(d.vector) if typ=='Vec3' else d.value for d in a.data]}
    out[case['name']]=dict(verts=[list(v.co) for v in m.vertices],edges=[],faces=[],attributes=attrs)
    if requested:
        data=m.attributes['check_output'].data[case['sockets']['Index']['Int']]
        out[case['name']]={'vector':list(data.vector)} if requested=='Normal' else {'quaternion':list(data.value)}
    ev.to_mesh_clear();bpy.data.objects.remove(o,do_unlink=True);bpy.data.node_groups.remove(g);bpy.data.meshes.remove(c)
"""

def solid_metrics(m):
    from collections import Counter
    verts=m['verts'];fs=m['faces'];edges=Counter();vol=0.;area=0.;adj={i:set() for i in range(len(verts))}
    def cross(a,b):return [a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]]
    def dot(a,b):return sum(x*y for x,y in zip(a,b))
    for f in fs:
        uv=[verts[i] for i in f]
        n=[0.,0.,0.]
        for j,k in zip(f,f[1:]+f[:1]):
            e=tuple(sorted((j,k)));edges[e]+=1;adj[j].add(k);adj[k].add(j)
            norm=cross(verts[j],verts[k]);n=[a+b for a,b in zip(n,norm)]
        area+=math.sqrt(dot(n,n))*.5
        for j in range(1,len(f)-1):vol+=dot(uv[0],cross(uv[j],uv[j+1]))/6
    seen=set();cc=0
    for i in adj:
        if i not in seen:
            cc+=1;todo=[i];seen.add(i)
            while todo:
                for j in adj[todo.pop()]:
                    if j not in seen:seen.add(j);todo.append(j)
    return dict(volume=vol,area=area,components=cc,open_or_nonmanifold_edges=sum(v!=2 for v in edges.values()),euler=len(verts)-len(edges)+len(fs),
                bounds=[[min(q[k] for q in verts),max(q[k] for q in verts)]for k in range(3)] if verts else [])
def normalize_subdiv(v):
    order=sorted(range(len(v['verts'])),key=lambda i:v['verts'][i])
    assert len(set(map(tuple,v['verts'])))==len(order),'test fixture requires unique vertex positions'
    ids={orig:i for i,orig in enumerate(order)}
    vs=dict(v,verts=[v['verts'][i] for i in order],edges=[[ids[a],ids[b]] for a,b in v['edges']],faces=[[ids[x]for x in f]for f in v['faces']])
    canon=normalize_quad(vs);canon['weight']=[v['attributes']['weight']['Float'][i]for i in order];return canon
def normalize_quad(v):
    # Rotate face corners and their matching attributes TOGETHER; never reverse
    # orientation. Rows/edges may be permuted but vertex numbering is fixed.
    cursor=0;rows=[]
    for i,f in enumerate(v['faces']):
        vals=v['attributes']['per_corner']['Float'][cursor:cursor+len(f)];cursor+=len(f)
        row=min([list(zip(f[j:]+f[:j],vals[j:]+vals[:j])) for j in range(len(f))])
        rows.append([row,v['attributes']['per_face']['Int'][i]])
    assert cursor==len(v['attributes']['per_corner']['Float'])
    return dict(verts=v['verts'],edges=sorted(sorted(e) for e in v['edges']),faces=sorted(rows))
def maximum(a,b):
    if type(a)==dict and type(b)==dict and a.keys()==b.keys():return max((maximum(a[k],b[k]) for k in a),default=0.)
    if type(a) in (tuple,list) and type(b) in (tuple,list) and len(a)==len(b):return max((maximum(x,y) for x,y in zip(a,b)),default=0.)
    if type(a)==float and type(b) in (float,int) or type(b)==float and type(a) in (float,int):return abs(a-b)
    return 0. if type(a)==type(b) and a==b else math.inf

# Ownership is by Blender class, not by whether a string appears in Rust dispatch.
# Includes companion topology queries, capture sockets, primitives and instance
# transforms used by the five requested families. Generic field/zone nodes are separate.
SCOPE = """
DistributePointsOnFaces DistributePointsInVolume DistributePointsInGrid
CurveSplineType SetNURBSOrder SetNURBSWeight SetSplineResolution InputSplineResolution
CurveSetHandles CurveHandleTypeSelection SetCurveHandlePositions InputCurveHandlePositions
SetCurveNormal SetCurveRadius SetCurveTilt InputCurveTilt InputTangent InputRadius
SetSplineCyclic InputSplineCyclic CurveLength SplineLength SplineParameter CurveOfPoint
ResampleCurve TrimCurve CurveToPoints CurveToMesh MeshToCurve SampleCurve PointsToCurves
PointsOfCurve OffsetPointInCurve ReverseCurve SubdivideCurve InterpolateCurves
CurveEndpointSelection CurveArc CurvePrimitiveBezierSegment CurvePrimitiveCircle CurvePrimitiveLine
CurvePrimitiveQuadrilateral CurveQuadraticBezier CurveSpiral CurveStar FillCurve FilletCurve
DeformCurvesOnSurface EdgePathsToCurves CornersOfEdge CornersOfFace CornersOfVertex EdgesOfCorner
EdgesOfVertex FaceOfCorner OffsetCornerInFace VertexOfCorner InputMeshEdgeAngle InputMeshEdgeNeighbors
InputMeshEdgeVertices InputMeshFaceArea InputMeshFaceIsPlanar InputMeshFaceNeighbors
InputMeshVertexNeighbors InputMeshIsland
Triangulate SubdivideMesh SubdivisionSurface DualMesh ExtrudeMesh SplitEdges MergeByDistance
DeleteGeometry DuplicateElements JoinGeometry MeshBoolean InstanceOnPoints RealizeInstances
GeometryToInstance InstanceTransform InstancesToPoints InputInstanceBounds InputInstanceReference
InputInstanceRotation InputInstanceScale RotateInstances ScaleInstances SetInstanceTransform
SplitToInstances TranslateInstances
""".split()
def inventory(rows):
    path=ROOT/'mapping/nodes.json'; all_nodes=json.loads(path.read_text(encoding='utf-8-sig'))['runtime_nodes']
    prior=json.loads((ROOT/'mapping/codex_nodes_parity_report.json').read_text(encoding='utf-8-sig'))
    scope={'GeometryNode'+n for n in SCOPE}
    entries=[]
    for n in all_nodes:
        key=n['bl_idname']
        if key not in scope:continue
        cases=[k for k,r in rows.items() if r['bl_idname']==key];prior_key=key.removeprefix('GeometryNode')
        baseline=prior.get('cases',{}).get(prior_key)
        status='DIFF_FAIL' if any(not rows[k]['passed'] for k in cases) or (baseline and not baseline['pass']) else 'PARTIAL' if cases or baseline else 'UNTESTED'
        entries.append(dict(bl_idname=key,name=n['name'],status=status,
           evidence=[{'report':'codex_geometry_nodes_parity_report.json','case':k,'status':rows[k]['status']} for k in cases]+
           ([{'report':'codex_nodes_parity_report.json','case':prior_key,'previous_pass':baseline['pass']}] if baseline else []),
           coverage_note={'DIFF_FAIL':'At least one exercised configuration disagrees.','PARTIAL':'Only the cases cited have measurements; not blanket class parity.','UNTESTED':'No differential case for this class in these two reports; dispatch or unit tests do not suffice.'}[status]))
    assert {e['bl_idname'] for e in entries}==scope
    obj=dict(scope='Agent 3: 5 requested families and adjacent curve/topology/instance nodes, as named in SCOPE.',source='mapping/nodes.json',
        source_sha256=hashlib.sha256(path.read_bytes()).hexdigest(),entries=entries,counts={s:sum(x['status']==s for x in entries) for s in ('DIFF_PASS','DIFF_FAIL','PARTIAL','CONTEXT_REQUIRED','UNTESTED','UNSUPPORTED')})
    (ROOT/'mapping/codex_geometry_nodes_inventory.json').write_text(json.dumps(obj,indent=2,ensure_ascii=False)+'\n',encoding='utf8')
def main():
    cases=fixtures();started=time.monotonic()
    env=dict(os.environ,CARGO_BUILD_JOBS='2')
    exe=ROOT/'target'/'codex_nodes_geometry'/'debug'/'examples'/'codex_geometry.exe'
    if '--built' not in sys.argv:
        subprocess.run(['cargo','build','--quiet','--jobs','2','--target-dir','target/codex_nodes_geometry','-p','aether_nodes','--example','codex_geometry'],cwd=ROOT,env=env,check=True)
    else:
        tracked=[ROOT/'Cargo.toml',ROOT/'Cargo.lock']
        for cr in ('aether_nodes','aether_geometry','aether_math','aether_modifiers','aether_io','aether_core'):
            tracked.extend((ROOT/'crates'/cr/'src').rglob('*.rs'))
        tracked.extend([ROOT/'crates/aether_nodes/examples/codex_geometry.rs'])
        if not exe.is_file() or any(p.is_file() and p.stat().st_mtime_ns>exe.stat().st_mtime_ns for p in tracked):
            raise SystemExit('Refusing --built: binary missing or older than a tracked input; rebuild with the default command')
    with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='codex_geometry_') as td:
        d=Path(td);(d/'cases.json').write_text(json.dumps(cases),encoding='utf8')
        ref=blender(d,BODY)
        inputs=json.loads(json.dumps(cases))
        for c,src in zip(cases,inputs):
            if c['input']=='Volume':
                raw=(d/(c['name']+'.vdb')).read_bytes();src['sockets']['Volume']={'Bytes':list(raw)}
                c['source_vdb_sha256']=hashlib.sha256(raw).hexdigest();c['source_vdb_bytes']=len(raw)
        rust=json.loads(subprocess.check_output([exe],input=json.dumps(inputs),text=True,encoding='utf8',cwd=ROOT,env=env))
    assert rust.keys()==ref.keys()=={c['name'] for c in cases}
    rows={};ts=datetime.datetime.now(datetime.timezone.utc).isoformat();tol=1e-6
    for c in cases:
        k=c['name'];a,b=rust[k],ref[k]
        if c['node']=='GeometryNodeSubdivideMesh' and 'faces' in a:a,b=normalize_subdiv(a),normalize_subdiv(b)
        if c['node']=='GeometryNodeTriangulate' and 'faces' in a: a,b=normalize_quad(a),normalize_quad(b)
        if (c['input']=='InstancePrototype' or c['node']=='GeometryNodeCurveToMesh') and 'edges' in a:
            for v in (a,b):v['edges']=sorted(sorted(e) for e in v['edges'])
        if c['node']=='GeometryNodeMeshBoolean' and 'faces' in a:a,b=solid_metrics(a),solid_metrics(b)
        err=maximum(a,b);ok=err<=tol
        rows[k]=dict(blender_version=BLENDER,blender_build_hash=HASH,bl_idname=c['node'],function='eval_blender_node',
            params=c,seed=c['sockets'].get('Seed',{}).get('Int'),comparison_type=('oriented volume, surface area, bounds, Euler, component count and non-manifold edge count' if c['node']=='GeometryNodeMeshBoolean' else 'ordered world-space points from authenticated VDB input' if c['input']=='Volume' else 'oriented polygon corners and attributes, normalized mesh indexing' if c['node'] in ('GeometryNodeSubdivideMesh','GeometryNodeTriangulate') else 'ordered positions and wire topology' if c['input']=='Curve' else 'ordered positions, exact integer IDs, vertex/face/corner attributes'),
            rust=a,blender=b,max_abs_error=err if math.isfinite(err) else None,tolerance=tol,
            status=('QUALITY_COMPARISON' if c['node']=='GeometryNodeMeshBoolean' else 'EXACT_MATCH' if err==0 else 'NUMERICAL_MATCH') if ok else 'FAILED',
            limits=('Native BSP versus the specified Blender solver; metrics only, not identical polygonization.' if c['node']=='GeometryNodeMeshBoolean' else 'Sparse scalar fog GRID/RANDOM active regions; verified only for this transform and named grid.' if c['input']=='Volume' else 'Full realization only, prototype attributes and basic/nested TRS; excludes selected depth and nested IDs.' if c['input']=='InstancePrototype' else 'Simple (linear) subdivision only. Coordinates, point float, face int and corner float are compared.' if c['node']=='GeometryNodeSubdivideMesh' else 'One flat quad and face/corner data; no n-gon claim.' if c['node']=='GeometryNodeTriangulate' else 'Polyline path with asymmetric profile, explicit scale, ordered vertices, polygon corners, undirected edges; no general attribute propagation or nonlinear field interpolation.' if c['node']=='GeometryNodeCurveToMesh' else 'Single spline, ordered positions/edges only; no attribute or tangent claim.' if c['input']=='Curve' else 'Two triangular faces, flat shading. No triangulation, sparse volume, or custom split-normal claim.'),
            utc=ts,passed=ok)
        if not ok and c['node']=='GeometryNodeMeshBoolean':
            rows[k]['diagnostic_meshes']={'rust':rust[k],'blender':ref[k]}
    n=sum(v['passed'] for v in rows.values())
    result=dict(blender=BLENDER,hash=HASH,native_sha256=hashlib.sha256(exe.read_bytes()).hexdigest(),passed=n,failed=len(rows)-n,cases=rows,duration_seconds=time.monotonic()-started)
    report=ROOT/'mapping/codex_geometry_nodes_parity_report.json'
    if report.is_file():
        blob=report.read_bytes();previous=json.loads(blob);prior_id=hashlib.sha256(blob).hexdigest()
        if prior_id=='06de64802e8ec66fbb49f3b89fd428b4edf8e1b25cb642e4bbe0329201a069b3':
            result['baseline_r2']=dict(report_sha256=prior_id,native_sha256=previous['native_sha256'],
                passed=previous['passed'],failed=previous['failed'],
                failures={k:c for k,c in previous['cases'].items() if not c['passed']})
        elif 'baseline_r2' in previous:
            result['baseline_r2']=previous['baseline_r2']
    report.write_text(json.dumps(result,indent=2,allow_nan=False)+'\n',encoding='utf8')
    inventory(rows)
    print(f'{n}/{len(rows)} geometry cases passed;',[(k,r['max_abs_error']) for k,r in rows.items() if not r['passed']])
    return int(n!=len(rows))
if __name__=='__main__':raise SystemExit(main())

