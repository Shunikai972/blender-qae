#![forbid(unsafe_code)]
use aether_dna::writer::{BlendWorldSpec, export_full_blend_scene_with_world, BlendModItem, BlendMaterialSpec};
use aether_dna::{
    BlendActionSpec, BlendArmatureSpec, BlendBoneItem, BlendFCurveSpec,
    BlendFile, BlendFullScene, BlendKeyframeItem, BlendMeshSpec,
};
use aether_geometry::{Mesh, ShapeKey};
use aether_math::Transform;
use std::fs;
use std::path::PathBuf;

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).expect("output dir"));
    fs::create_dir_all(&dir).unwrap();

    let mut hero = Mesh::create_box("Hero", [2.0, 2.0, 2.0]);
    let mut offsets = vec![[0.0; 3]; hero.vertices.len()];
    for (i, v) in hero.vertices.iter().enumerate() {
        if v[2] > 0.0 {
            offsets[i] = [0.0, 0.0, 1.5];
        }
    }
    hero.shape_keys.push(ShapeKey { name: "Spike".into(), value: 0.5, offsets });

    let bones = [
        BlendBoneItem { name: "Pelvis", parent_index: None, head: [0.0, 0.0, 0.0], tail: [0.0, 0.0, 1.0] },
        BlendBoneItem { name: "Spine", parent_index: Some(0), head: [0.0, 0.0, 1.0], tail: [0.0, 0.0, 2.2] },
        BlendBoneItem { name: "Head", parent_index: Some(1), head: [0.0, 0.0, 2.2], tail: [0.0, 0.0, 2.9] },
    ];
    let arms = [BlendArmatureSpec {
        name: "HeroRig",
        transform: Transform::default(),
        parent: None,
        collection: Some("Rig"),
        bones: &bones,
        pose: &[],
    }];

    let kfs_x = [
        BlendKeyframeItem { frame: 1.0, value: 0.0, left_handle: [-1.0, 0.0], right_handle: [3.0, 0.0], ipo: 1 },
        BlendKeyframeItem { frame: 11.0, value: 10.0, left_handle: [9.0, 10.0], right_handle: [13.0, 10.0], ipo: 1 },
        BlendKeyframeItem { frame: 21.0, value: 2.0, left_handle: [19.0, 2.0], right_handle: [23.0, 2.0], ipo: 0 },
    ];
    let kfs_z = [
        BlendKeyframeItem { frame: 1.0, value: 1.0, left_handle: [-1.0, 1.0], right_handle: [3.0, 1.0], ipo: 1 },
        BlendKeyframeItem { frame: 11.0, value: 5.0, left_handle: [9.0, 5.0], right_handle: [13.0, 5.0], ipo: 1 },
    ];
    let fcs = [
        BlendFCurveSpec { rna_path: "location", array_index: 0, keyframes: &kfs_x },
        BlendFCurveSpec { rna_path: "location", array_index: 2, keyframes: &kfs_z },
    ];
    let actions = [BlendActionSpec {
        name: "HeroMove",
        target_object: "Hero",
        fcurves: &fcs,
    }];

    let tile=Mesh::create_box("Tile",[1.;3]);
    hero.uv_layers.clear();
    hero.uv_layers.push(aether_geometry::UvLayer{name:"Detail".into(),face_corner_uvs:hero.faces.iter().map(|_|vec![[0.,0.],[1.,0.],[1.,1.],[0.,1.]]).collect()});
    hero.faces[1].material_index=1;
    hero.vertex_groups.push(aether_geometry::VertexGroup{name:"Pelvis".into(),weights:vec![(0,0.25),(1,1.)]});
    hero.vertex_groups.push(aether_geometry::VertexGroup{name:"Head".into(),weights:vec![(0,0.75)]});
    let long="M".repeat(255);
    let long_item=aether_dna::BlendMeshItem{name:&long,mesh:&tile,transform:Transform::default()};
    let raw=aether_dna::export_blend_scene(&[long_item],24,false).unwrap();
    assert_eq!(BlendFile::from_bytes(&raw).unwrap().extract_objects()[0].name,long);
    let meshes=[
    BlendMeshSpec{name:"Hero",mesh:&hero,transform:Transform::default(),parent:Some("HeroRig"),collection:Some("Chars"),material_indices:&[0,1],modifiers:&[BlendModItem::Subsurf{name:"Smooth",levels:1,render_levels:2}]},
    BlendMeshSpec{name:"Tile",mesh:&tile,transform:Transform::default(),parent:Some("Hero"),collection:None,material_indices:&[],modifiers:&[]}];
    let materials=["Orange","Indigo"].map(|name|BlendMaterialSpec{name,base_color:[0.5,0.25,0.125,1.],roughness:0.5,metallic:0.});
    let world=BlendWorldSpec{name:"Studio",horizon_rgb:[0.5,0.25,0.125]};
    if std::env::args().nth(2).is_none(){
    let bytes=export_full_blend_scene_with_world(&BlendFullScene{fps:24,compress_zstd:true,materials:&materials,meshes:&meshes,cameras:&[],lights:&[],armatures:&arms,actions:&actions,constraints:&[],nla_strips:&[],drivers:&[],geo_node_trees:&[],grease_pencils:&[]},Some(&world)).unwrap();
    fs::write(dir.join("aether.blend"),bytes).unwrap();
    }
    let file=BlendFile::open(&dir.join(std::env::args().nth(2).as_deref().unwrap_or("aether.blend"))).unwrap();
    let meshes=file.extract_meshes();
    assert_eq!(meshes.len(),2);
    let mesh=meshes.iter().find(|m|m.name=="Hero").unwrap().mesh.as_ref().unwrap();
    assert_eq!(mesh.vertices,hero.vertices);
    assert_eq!(mesh.uv_layers[0].face_corner_uvs,hero.uv_layers[0].face_corner_uvs);
    assert_eq!(mesh.faces[1].material_index,1);
    assert_eq!(mesh.vertex_groups.len(),2);
    for (a,b) in mesh.vertex_groups.iter().zip(&hero.vertex_groups){assert_eq!(a.name,b.name);assert_eq!(a.weights,b.weights);}
    assert_eq!(file.extract_material_details().len(),2);
    assert!(file.summary().armatures.iter().any(|a|a.name=="HeroRig"));
    assert!(file.summary().actions.iter().any(|a|a.name=="HeroMove"));
    assert!(file.extract_named_blocks("WO").iter().any(|w|w.name=="Studio"));
}