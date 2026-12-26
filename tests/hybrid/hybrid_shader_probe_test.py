import bpy,pathlib,json,uuid,sys,hashlib,math
r=pathlib.Path('.').resolve();sys.path.insert(0,str(r/'blender_adapter'));from perception_render_cli import render_review
base=r/'target/mistral_supervisor'/('shader_aov_'+uuid.uuid4().hex[:8]);base.mkdir(parents=True);bpy.ops.wm.read_factory_settings(use_empty=True);m=bpy.data.meshes.new('TwoPanels');m.from_pydata([(-1,0,-1),(0,0,-1),(1,0,-1),(-1,0,1),(0,0,1),(1,0,1)],[],[(0,1,4,3),(1,2,5,4)]);m.update();o=bpy.data.objects.new('TwoPanels',m);bpy.context.scene.collection.objects.link(o)
for i in range(2):
 mat=bpy.data.materials.new('Left' if i==0 else 'Right');mat.use_nodes=True;m.materials.append(mat);p=mat.node_tree.nodes.get('Principled BSDF');p.inputs['Base Color'].default_value=(.2,.4,.6,1) if i==0 else (.7,.1,.2,1);p.inputs['Metallic'].default_value=.3;p.inputs['Roughness'].default_value=.75
 if i==0:
  noise=mat.node_tree.nodes.new('ShaderNodeTexNoise');noise.inputs['Scale'].default_value=5;mat.node_tree.links.new(noise.outputs['Fac'],p.inputs['Roughness'])
 m.polygons[i].material_index=i
fixture=r/'target/mistral_supervisor/hybrid_shader_probe_fixture.blend'
if not fixture.exists():bpy.ops.wm.save_as_mainfile(filepath=str(fixture),copy=True,check_existing=False)
initial=hashlib.sha256(fixture.read_bytes()).hexdigest()
probes=[{'slot':i,'node_name':'Principled BSDF','input_identifier':n} for i,n in [(0,'Roughness'),(0,'Metallic'),(0,'Base Color'),(1,'Roughness')]]
spec={'object_name':'TwoPanels','width':160,'height':120,'view':'front','samples':4,'target_mask':True,'surface_pixels':[[55,55],[65,70],[105,60],[0,0]],'shader_probes':probes}
rp=render_review(spec,base/'review.png');rows=rp['surface_samples']['samples'];print('AOV_DATA',[(x['rendered_material_probe_id'],x['shader_probe_values']) for x in rows]);a,b,c,d=rows;assert [x['rendered_material_probe_id'] for x in rows]==[1,1,2,None];v0,v1,v2,v3=[x['shader_probe_values'] for x in rows];assert 0<=v0[0]<=1 and 0<=v1[0]<=1 and abs(v0[0]-v1[0])>.01;assert abs(v0[1]-.3)<1e-5 and all(abs(x-y)<1e-5 for x,y in zip(v0[2],[.2,.4,.6]));assert v0[3] is None and v2[:3]==[None,None,None] and abs(v2[3]-.75)<1e-5 and v3==[None]*4;assert not list(base.glob('*.exr'));assert hashlib.sha256(fixture.read_bytes()).hexdigest()==initial
(r/'target/mistral_supervisor/hybrid_shader_probe_report.json').write_text(json.dumps({'report':rp,'directory':str(base.relative_to(r)),'fixture_sha256':initial},indent=2));print('SHADER_AOV_PASS')
