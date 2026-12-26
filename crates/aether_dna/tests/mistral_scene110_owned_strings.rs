use aether_dna::{
    export_full_blend_scene, BlendFile, BlendFullScene, BlendGeoNodeTreeSpec, BlendMeshSpec,
};
use aether_geometry::Mesh;
use aether_math::Transform;
use std::collections::BTreeSet;

#[test]
fn scene110_interface_strings_have_distinct_owned_allocations() {
    let mesh = Mesh::create_box("GeoObj", [1.0, 1.0, 1.0]);
    let meshes = [BlendMeshSpec {
        name: "GeoObj",
        mesh: &mesh,
        transform: Transform::default(),
        parent: None,
        collection: None,
        material_indices: &[],
        modifiers: &[],
    }];
    let geo_trees = [BlendGeoNodeTreeSpec {
        name: "GeoShift",
        target_object: "GeoObj",
        modifier_name: "GeoNodes",
        translation: [0.0, 0.0, 1.5],
        scale: [1.0, 1.0, 1.0],
    }];

    for compress_zstd in [false, true] {
        let bytes = export_full_blend_scene(&BlendFullScene {
            fps: 24,
            compress_zstd,
            materials: &[],
            meshes: &meshes,
            cameras: &[],
            lights: &[],
            armatures: &[],
            actions: &[],
            constraints: &[],
            nla_strips: &[],
            drivers: &[],
            geo_node_trees: &geo_trees,
            grease_pencils: &[],
        })
        .unwrap();
        let parsed = BlendFile::from_bytes(&bytes).unwrap();
        let raw = &parsed.raw;

        let nt_sdna = parsed
            .sdna
            .struct_by_name
            .get("bNodeTree")
            .copied()
            .expect("missing bNodeTree SDNA") as i32;
        let socket_sdna = parsed
            .sdna
            .struct_by_name
            .get("bNodeTreeInterfaceSocket")
            .copied()
            .expect("missing bNodeTreeInterfaceSocket SDNA") as i32;
        let nt_positions: Vec<usize> = parsed
            .blocks
            .iter()
            .enumerate()
            .filter(|(_, block)| block.code == "NT" && block.sdna_nr == nt_sdna)
            .map(|(index, _)| index)
            .collect();
        assert_eq!(
            nt_positions.len(),
            1,
            "expected one geometry node tree, zstd={compress_zstd}"
        );
        let nt_pos = nt_positions[0];

        // DATA blocks following an ID belong to that ID until the next non-DATA block.
        let mut owned_end = nt_pos + 1;
        while owned_end < parsed.blocks.len() && parsed.blocks[owned_end].code == "DATA" {
            owned_end += 1;
        }
        let owned = &parsed.blocks[nt_pos + 1..owned_end];
        let sockets: Vec<_> = owned
            .iter()
            .filter(|block| block.sdna_nr == socket_sdna)
            .collect();
        assert_eq!(
            sockets.len(),
            2,
            "expected two interface sockets in the NT owner, zstd={compress_zstd}"
        );

        let mut pointers = Vec::new();
        let mut empty_pointers = Vec::new();
        for (socket_index, socket) in sockets.iter().copied().enumerate() {
            let socket_data = &raw[socket.data_offset..socket.data_offset + socket.len];
            let flag_offset = parsed
                .sdna
                .field_path_offset("bNodeTreeInterfaceSocket", "flag")
                .unwrap();
            let flag = i32::from_le_bytes(
                socket_data[flag_offset..flag_offset + 4]
                    .try_into()
                    .unwrap(),
            );
            assert_eq!(flag, if socket_index == 0 { 1 } else { 2 });

            let identifier = if socket_index == 0 {
                "Socket_0\0"
            } else {
                "Socket_1\0"
            };
            let expected_fields = [
                ("name", "Geometry\0"),
                ("description", "\0"),
                ("default_attribute_name", "\0"),
                ("socket_type", "NodeSocketGeometry\0"),
                ("identifier", identifier),
            ];
            for (field, expected) in expected_fields {
                let field_offset = parsed
                    .sdna
                    .field_path_offset("bNodeTreeInterfaceSocket", field)
                    .unwrap();
                let ptr = u64::from_le_bytes(
                    socket_data[field_offset..field_offset + 8]
                        .try_into()
                        .unwrap(),
                );
                assert_ne!(ptr, 0, "null {field} pointer, zstd={compress_zstd}");
                pointers.push(ptr);
                if field == "description" || field == "default_attribute_name" {
                    empty_pointers.push(ptr);
                }

                // Looking in `owned` also verifies that the string block has this NT owner.
                let target = owned
                    .iter()
                    .find(|block| block.old_ptr == ptr)
                    .unwrap_or_else(|| {
                        panic!(
                            "{field} pointer {ptr:#x} is outside the NT DATA owner, zstd={compress_zstd}"
                        )
                    });
                assert_eq!(target.sdna_nr, 0);
                let target_data =
                    &raw[target.data_offset..target.data_offset + target.len];
                assert_eq!(
                    target_data,
                    expected.as_bytes(),
                    "unexpected {field} contents, zstd={compress_zstd}"
                );
            }
        }

        assert_eq!(pointers.len(), 10);
        assert_eq!(
            pointers.iter().copied().collect::<BTreeSet<_>>().len(),
            10,
            "interface string pointers must be nonzero and unique, zstd={compress_zstd}"
        );
        assert_eq!(empty_pointers.len(), 4);
        assert_eq!(
            empty_pointers
                .iter()
                .copied()
                .collect::<BTreeSet<_>>()
                .len(),
            4,
            "description/default_attribute_name allocations must be distinct"
        );
    }
}
