"""Independent Blender 5.2.2 imports of real native FBX/USDA files; no imported values fed back into expected matrices."""
import argparse, datetime, json, math, os, struct, subprocess, sys, tempfile, time
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
REPORT=ROOT/'mapping/codex_fbx_usd_advanced_parity_report.json'
TARGET=ROOT/'target/codex_fbx_usd'
BLENDER=Path(os.environ.get('AETHER_BLENDER',r'C:\Program Files\Blender Foundation\Blender 5.2\blender.exe'))
HASH='d13f752e3b9c'
def fbx_fixture(src,dst,order,inherit=1):
    """Preserve file writer header/geometry/footer; author node hierarchy and FBX Properties70."""
    def node(raw,i):
        end,count,plen,ls=struct.unpack_from('<IIIB',raw,i)
        if end==0:return None,i+13
        key=raw[i+13:i+13+ls];i+=13+ls; props=raw[i:i+plen];i+=plen; children=[]
        while i<end:
            c,i=node(raw,i)
            if c is None:break
            children.append(c)
        assert i==end
        return [key,count,props,children],i
    def encode(o,start):
        key,count,props,children=o
        out=bytearray(struct.pack('<IIIB',0,count,len(props),len(key))+key+props)
        for child in children:out.extend(encode(child,start+len(out)))
        if children:out.extend(bytes(13))
        struct.pack_into('<I',out,0,start+len(out));return out
    def pack(v):
        if isinstance(v,str):return b'S'+struct.pack('<I',len(v.encode()))+v.encode()
        t={int:'I',float:'D'}[type(v)];return t.encode()+struct.pack('<'+t.lower(),v)
    def prop(name,*vals):
        categorical=len(vals)==1
        return [b'P',4+len(vals),b''.join(map(pack,[name,('enum' if categorical else 'Vector3D'),'','',*vals])),[]]
    def attr(name,typ): return pack(name+'\0\1'+typ)
    def i64(n):return b'L'+struct.pack('<q',n)
    data=src.read_bytes();top=[];i=27
    while True:
        n,i=node(data,i)
        if n is None:break
        top.append(n)
    objects=next(k for k in top if k[0]==b'Objects')[3];model=next(m for m in objects if m[0]==b'Model')
    parent=1777001
    objects.append([b'Model',3,i64(parent)+attr('Carrier','Model')+pack('Null'),[[b'Properties70',0,b'',[prop('Lcl Translation',0.71,-0.83,0.22),prop('Lcl Rotation',13.,-24.,17.),prop('Lcl Scaling',1.125,1.125 if inherit==1 else 0.75,1.125 if inherit==1 else 1.375),prop('GeometricTranslation',7.,-4.,2.)]]]])
    model[3].append([b'Properties70',0,b'',[
        prop('Lcl Translation',1.2,-0.35,0.8),prop('RotationOrder',order),prop('InheritType',inherit),
        prop('PreRotation',17.,-23.,11.),prop('PostRotation',-31.,13.,19.),
        prop('Lcl Rotation',37.,-44.,26.),prop('Lcl Scaling',1.25,0.875,1.5),
        prop('RotationPivot',0.8,-0.23,1.1),prop('ScalingPivot',-0.1,0.6,0.2),
        prop('RotationOffset',0.24,0.27,-0.77),prop('ScalingOffset',0.41,-0.03,0.49),
        prop('GeometricTranslation',0.11,0.57,-0.26),prop('GeometricRotation',float(5*order),-12.,10.),
        prop('GeometricScaling',-0.75,1.25,1.125)]])
    conns=next(k for k in top if k[0]==b'Connections')[3]
    for c in conns:
        if c[2].endswith(i64(1000001)+i64(0)):c[2]=pack('OO')+i64(1000001)+i64(parent)
    conns.append([b'C',3,pack('OO')+i64(parent)+i64(0),[]])
    gp=next(x for x in next(n for n in top if n[0]==b'GlobalSettings')[3] if x[0]==b'Properties70')[3]
    for x in gp:
        for name,val in [('UpAxis',1 if order in (4,5) else 2),('FrontAxis',2 if order in (4,5) else 1),('FrontAxisSign',1 if order in (4,5) else -1),('UnitScaleFactor',100.0 if order%2==0 else 10.0)]:
            if x[2].startswith(pack(name)): x[2]=x[2][:-len(pack(val))]+pack(val)
    out=bytearray(data[:27])
    for n in top:out.extend(encode(n,len(out)))
    out+=bytes(13)+data[i:];dst.write_bytes(out)

ORACLE=r"""
import bpy,json,sys,time,traceback
from pathlib import Path
from mathutils import Matrix
D=Path(sys.argv[-1]);version=bpy.app.version_string;h=bpy.app.build_hash.decode()
assert bpy.app.version[:3]==(5,2,2) and h.startswith('d13f752e3b9c'),(version,h)
out={'version':version,'hash':h,'cases':{},'exceptions':{},'seconds':{}}
def mat(m):return [list(row) for row in m]
def probe(name):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    if name.startswith('order') or name.startswith('fbx'):
        assert bpy.ops.wm.fbx_import(filepath=str(D/(name+'.fbx')))=={'FINISHED'}
    else:assert bpy.ops.wm.usd_import(filepath=str(D/(name+'.usda')))=={'FINISHED'}
    mesh=next(o for o in bpy.context.scene.objects if o.type=='MESH')
    if name.startswith('order'):
        vs=[mesh.matrix_world@v.co for v in mesh.data.vertices]
        return mat(Matrix(((vs[1]-vs[0]).to_4d(),(vs[2]-vs[0]).to_4d(),(vs[3]-vs[0]).to_4d(),vs[0].to_4d())).transposed())[:3]+[[0,0,0,1]]
    arm=next(o for o in bpy.context.scene.objects if o.type=='ARMATURE')
    names=sorted(arm.data.bones.keys());n=len(names)
    weights=[]
    for v in mesh.data.vertices:
        row=[0.0]*n
        for g in v.groups:row[names.index(mesh.vertex_groups[g.group].name)]=g.weight
        weights.append(row)
    ks=mesh.data.shape_keys.key_blocks
    deltas=[[list(p.co-q.co) for p,q in zip(ks[k].data,ks[0].data)] for k in ['Flex0','Flex1']]
    bind=[mat(arm.data.bones[n].matrix_local) for n in names]
    poses=[];vertices=[];morph=[];clip_mats=[];clip_verts=[]
    for f in [1,4,9]:
        bpy.context.scene.frame_set(f);dg=bpy.context.evaluated_depsgraph_get();a=arm.evaluated_get(dg);o=mesh.evaluated_get(dg)
        poses.append([mat(a.pose.bones[n].matrix) for n in names])
        vertices.append([list((a.matrix_world.inverted()@o.matrix_world)@v.co) for v in o.data.vertices])
        morph.append([mesh.data.shape_keys.key_blocks[k].value for k in ['Flex0','Flex1']])
    attrs={}
    def corners(value):return [[value(i,mesh.data.loops[i].vertex_index) for i in sorted(f.loop_indices,key=lambda i:mesh.data.loops[i].vertex_index)] for f in mesh.data.polygons]
    for k in ['UV0','UV1']:attrs[k]=corners(lambda i,j:list(mesh.data.uv_layers[k].data[i].uv))
    color=mesh.data.color_attributes['Tint'];attrs['colors']=corners(lambda i,j:list(color.data[j if color.domain=='POINT' else i].color))
    attrs['normals']=corners(lambda i,j:list(mesh.data.corner_normals[i].vector))
    if name=='fbx2':
        for f in [2,6]:
            bpy.context.scene.frame_set(f);dg=bpy.context.evaluated_depsgraph_get();a=arm.evaluated_get(dg);o=mesh.evaluated_get(dg)
            clip_mats.append([mat(a.pose.bones[n].matrix) for n in names])
            clip_verts.append([list((a.matrix_world.inverted()@o.matrix_world)@v.co) for v in o.data.vertices])
    if name=='usd5':
        from pxr import Sdf,Usd,UsdGeom,UsdSkel,Vt
        assert Sdf.Layer.FindOrOpen(str(D/'usd5.usda')).Export(str(D/'usd5.usdc'))
        binary=Usd.Stage.Open(str(D/'usd5.usdc'))
        anim=UsdSkel.Animation.Get(binary,'/World/Rig/Action');times=[1.,2.5,4.,7.,9.]
        out['skel_animation']={'joints':list(anim.GetJointsAttr().Get()),'blend_names':list(anim.GetBlendShapesAttr().Get()),
            'translations':[[list(x) for x in anim.GetTranslationsAttr().Get(t)] for t in times],
            'rotations':[[[x.GetReal(),*x.GetImaginary()] for x in anim.GetRotationsAttr().Get(t)] for t in times],
            'scales':[[list(x) for x in anim.GetScalesAttr().Get(t)] for t in times],
            'blend_weights':[list(anim.GetBlendShapeWeightsAttr().Get(t)) for t in times]}
        stage=Usd.Stage.CreateNew(str(D/'linked.usdc'));prim=stage.DefinePrim('/Instance')
        assert prim.GetReferences().AddReference('usd5.usdc','/World/Rig')
        default_copy=stage.DefinePrim('/DefaultCopy');assert default_copy.GetReferences().AddReference('usd5.usdc')
        assert stage.GetRootLayer().Save()
        out['composed']={str(p.GetPath()):p.GetTypeName() for p in stage.Traverse() if p.GetTypeName()}
        stage=Usd.Stage.CreateNew(str(D/'two_bindings.usdc')); bindings=[]
        for i,k in enumerate(['A','B']):
            r=UsdSkel.Root.Define(stage,'/'+k);sk=UsdSkel.Skeleton.Define(stage,'/'+k+'/Skel')
            sk.CreateJointsAttr(['J0','J1'])
            geo=UsdGeom.Mesh.Define(stage,'/'+k+'/Body')
            binding=UsdSkel.BindingAPI.Apply(geo.GetPrim())
            owner=(UsdSkel.BindingAPI.Apply(r.GetPrim()) if i==0 else binding)
            owner.CreateSkeletonRel().SetTargets([sk.GetPath()])
            ids=[0,1]*64
            ws=([0.75,0.25]*64 if i==0 else [0.0,1.0]*64)
            binding.CreateJointIndicesPrimvar(False,2).Set(ids)
            binding.CreateJointWeightsPrimvar(False,2).Set(ws)
            bindings.append([str(geo.GetPath()),str(binding.GetInheritedSkeleton().GetPath()),list(binding.GetJointIndicesPrimvar().Get()),list(binding.GetJointWeightsPrimvar().Get())])
        assert stage.GetRootLayer().Save();out['two_bindings']=bindings
    return dict(**attrs,import_clip_vertices=clip_verts,import_clip_matrices=clip_mats,clip_matrices=clip_mats,clip_vertices=clip_verts,bind=bind,weights=weights,materials=[mesh.data.materials[f.material_index].name for f in mesh.data.polygons],shapes=deltas,matrices=poses,vertices=vertices,morphs=morph)
for n in ['usd2','usd5','usd7','usd10','fbx2']+['order'+str(i) for i in range(6)]+['order0_RrSs','order2_Rrs']:
    start=time.monotonic()
    try:out['cases'][n]=probe(n)
    except Exception:out['exceptions'][n]=traceback.format_exc()
    finally:out['seconds'][n]=time.monotonic()-start
try:
    start=time.monotonic();bpy.ops.wm.read_factory_settings(use_empty=True)
    m=bpy.data.meshes.new("ClipMesh");m.from_pydata([(0,0,0),(1,0,0),(0,1,0)],[],[(0,1,2)])
    ob=bpy.data.objects.new('Carrier',m);bpy.context.collection.objects.link(ob);ad=ob.animation_data_create()
    for name,vals in [('Blue',(-0.25,0.5,1.25)),('Gold',(0.75,-1.25,2.0))]:
        a=bpy.data.actions.new(name);a.use_fake_user=True;ad.action=a
        for frame,x in zip([1,4,9],vals):
            ob.location=(x,0.31*frame,0);ob.keyframe_insert(data_path='location',frame=frame)
    bpy.context.scene.frame_start=1;bpy.context.scene.frame_end=9
    assert bpy.ops.export_scene.fbx(filepath=str(D/'stacks.fbx'),object_types={'MESH'},bake_anim=True,bake_anim_use_all_actions=True,bake_anim_use_nla_strips=False,bake_anim_simplify_factor=0.,axis_forward='-Y',axis_up='Z',apply_unit_scale=True)=={'FINISHED'}
    bpy.ops.wm.read_factory_settings(use_empty=True);assert bpy.ops.wm.fbx_import(filepath=str(D/'stacks.fbx'))=={'FINISHED'}
    ob=next(o for o in bpy.context.scene.objects if o.type=='MESH');out['stacks']={}
    for a in bpy.data.actions:
        ob.animation_data.action=a;tr=[]
        for f in [1,2,4,6,9]:
            bpy.context.scene.frame_set(f);tr.append(list(ob.evaluated_get(bpy.context.evaluated_depsgraph_get()).matrix_world.translation))
        out['stacks'][a.name]=tr
    assert len(out['stacks'])==2
except Exception:out['exceptions']['stacks']=traceback.format_exc()
finally:out['seconds']['stacks']=time.monotonic()-start
(D/'oracle.json').write_text(json.dumps(out),encoding='utf-8')
"""
def dist(a,b):
    if isinstance(a,list) and isinstance(b,list) and len(a)==len(b):return max((dist(x,y) for x,y in zip(a,b)),default=0.)
    if isinstance(a,str) and a==b:return 0.
    if isinstance(a,(int,float)) and isinstance(b,(int,float)) and math.isfinite(a) and math.isfinite(b):return abs(a-b)
    return math.inf
def main():
    parser=argparse.ArgumentParser();parser.add_argument('--no-build',action='store_true');parser.add_argument('--output',type=Path,default=REPORT);opts=parser.parse_args()
    env=dict(os.environ,PYTHONUTF8='1',PYTHONDONTWRITEBYTECODE='1',CARGO_BUILD_JOBS='2',CARGO_PROFILE_TEST_DEBUG='0',TEMP=str(ROOT/'tests'),TMP=str(ROOT/'tests'))
    env['PATH']=os.pathsep.join([str(Path.home()/'.cargo/bin'),env['PATH'],r'D:\msys64\ucrt64\bin'])
    if (ROOT/'target/cargo-home/registry').exists():env['CARGO_HOME']=str(ROOT/'target/cargo-home')
    if not opts.no_build:subprocess.run(['cargo','build','-j','2','--target-dir',str(TARGET),'-p','aether_io','--example','codex_rigs'],cwd=ROOT,env=env,check=True)
    exe=TARGET/'debug/examples'/('codex_rigs.exe' if os.name=='nt' else 'codex_rigs')
    report={'generated_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'cases':[],'limitations':['Object transforms in source/Blender units, as measured in the cases below. Interpolation/cross-layer evaluation is not blanket-certified.','No claim of arbitrary clip interpolation, multiple stacks/layers, USDC Full Skel or texture shading parity.']}
    def save():opts.output.write_text(json.dumps(report,indent=2,allow_nan=False)+'\n',encoding='utf-8')
    with tempfile.TemporaryDirectory(prefix='codex_rigs_',dir=ROOT/'tests') as td:
        d=Path(td);start=time.monotonic()
        def native(*args):
            cmd=subprocess.run([str(exe),*map(str,args)],cwd=ROOT,env=env,stdout=subprocess.PIPE,stderr=subprocess.PIPE,encoding='utf-8',errors='replace')
            if cmd.returncode:raise RuntimeError(cmd.stderr[-2000:])
            return json.loads(cmd.stdout)
        expected=native('make',d)
        report['performance']=native('bench',d)
        for k in range(6):
            name='order'+str(k);f=d/(name+'.fbx');fbx_fixture(d/'base.fbx',f,k);expected[name]=native('models',f)
        for name,order,inherit in [('order0_RrSs',0,0),('order2_Rrs',2,2)]:
            f=d/(name+'.fbx');fbx_fixture(d/'base.fbx',f,order,inherit);expected[name]=native('models',f)
        (d/'probe.py').write_text(ORACLE,encoding='utf-8')
        proc=subprocess.run([str(BLENDER),'--background','--factory-startup','--threads','2','--python-exit-code','7','--python',str(d/'probe.py'),'--',str(d)],cwd=ROOT,env=env,capture_output=True,encoding='utf-8',errors='replace')
        if proc.returncode:raise RuntimeError((proc.stdout+proc.stderr)[-3000:])
        oracle=json.loads((d/'oracle.json').read_text(encoding='utf-8')); report.update(blender_version=oracle['version'],blender_hash=oracle['hash'])
        def record(name,r,b,tol,lim=''):
            e=dist(r,b);ok=e<=tol
            def numbers(x):
                if isinstance(x,list):
                    for y in x:yield from numbers(y)
                elif isinstance(x,(int,float)):yield float(x)
            frames=[] if name.startswith('order') or any(x in name for x in ('.bind','.weights','.materials','.shapes','.normals','.colors','.UV','.reference_types','.two_skeleton')) else [1,4,9]
            if 'clip_' in name:frames=[2,6]
            if name.startswith('stacks'):frames=[1,2,4,6,9]
            if 'usdc5.animation_' in name:frames=[] if name.endswith(('names','joints')) else [1,2.5,4,7,9]
            ref_max=max((abs(x) for x in numbers(b)),default=0.)
            rel=e/ref_max if ref_max>0 and math.isfinite(e) else None
            report['cases'].append(dict(id=name,feature=name,inputs={'rig_or_order':name.split('.')[0],'frames':frames,'basis':'source or skeleton space as specified in validation note'},seed=None,type='differential',rust_values=r,blender_values=b,max_abs_error=e if math.isfinite(e) else None,relative_error=rel,relative_error_definition='max abs difference / max reference magnitude',numeric_values=sum(1 for _ in numbers(b)),tolerance=tol,status=('EXACT_MATCH' if e==0 else 'NUMERICAL_MATCH') if ok else 'FAILED',limitations=lim,duration_s=oracle['seconds'].get('usd5' if name.startswith('usdc') else name.split('.')[0],0.),duration_scope='whole oracle import + sampling, shared by metrics for this fixture'))
        required=['usd2','usd5','usd7','usd10','fbx2']+['order'+str(i) for i in range(6)]+['order0_RrSs','order2_Rrs']
        for name in required:
            vals=expected.get(name);b=oracle['cases'].get(name)
            if vals is None:record(name,None,b,0,'Native fixture not produced');continue
            if b is None:record(name,vals,None,0,oracle['exceptions'].get(name,'Missing oracle'));continue
            if name.startswith('order'):record(name+'.mesh_world_matrix',vals,b,3e-5);continue
            metrics=['UV0','UV1','bind','colors','materials','matrices','morphs','normals','shapes','vertices','weights']
            if name=='fbx2':metrics+=['clip_matrices','clip_vertices','import_clip_matrices','import_clip_vertices']
            for key in metrics:record(name+'.'+key,vals.get(key),b.get(key),3e-5 if key not in ('weights','materials') else 1e-7)
        try:
            usdc=native('usdc',d/'usd5.usdc')
            if len(usdc)!=1:raise ValueError(f'Native reader found {len(usdc)} skeletons')
            bind=[[[m[i+4*j] for j in range(4)] for i in range(4)] for m in usdc[0]['bind']]
            record('usdc5.bind',bind,oracle['cases']['usd5']['bind'],3e-5)
        except Exception as exc:record('usdc5.bind',None,None,0,str(exc))
        try:
            composed=native('compose',d/'linked.usdc')
            a=sorted(composed.items());b=sorted(oracle['composed'].items())
            record('usdc5.reference_types',[list(x) for x in a],[list(x) for x in b],0,'Typed prim composition only; no inherited primvar claim.')
        except Exception as exc:record('usdc5.reference_types',None,None,0,str(exc))
        try:record('usdc5.two_skeleton_bindings',native('bindings',d/'two_bindings.usdc'),oracle['two_bindings'],0,'Two independent meshes; direct + inherited skeleton; 128 weights per mesh.')
        except Exception as exc:record('usdc5.two_skeleton_bindings',None,None,0,str(exc))
        try:
            actual=native('stacks',d/'stacks.fbx');oracle_stacks=oracle['stacks']
            got=[[k,v] for k,v in sorted(actual.items())];want=[[k,v] for k,v in sorted(oracle_stacks.items())]
            record('stacks.two_actions',got,want,3e-5,'Two separately authored Blender actions, each a separate stack with one layer; no cross-layer blending claim.')
        except Exception as exc:record('stacks.two_actions',None,None,0,str(exc)+oracle['exceptions'].get('stacks',''))
        try:
            u=native('usdc-animation',d/'usd5.usdc')
            for k,v in oracle['skel_animation'].items():record('usdc5.animation_'+k,u.get(k),v,3e-5,'Authored and interpolated USDC time samples at 1, 2.5, 4, 7, 9; reference: bundled Pixar USD in Blender.')
        except Exception as exc:record('usdc5.animation',None,None,0,str(exc))
        report['duration_s']=time.monotonic()-start
        report['passed']=sum(c['status'] in {'EXACT_MATCH','NUMERICAL_MATCH'} for c in report['cases']);report['failed']=len(report['cases'])-report['passed'];save()
        for c in report['cases']:print(c['id'],c['status'],c['max_abs_error'],c['limitations'][:130])
        return int(report['failed']>0)
if __name__=='__main__':sys.exit(main())
