use aether_math::{Mat4, Transform};
use aether_rigging::constraints_w287::{
    child_of_w287, copy_transforms_w287, eul_to_mat4, limit_rotation_w287, ChildOfFlags,
    ConstraintSpace, CopyTransformsMixMode, EulerOrder, PoseBoneSpaceContext,
};

fn fmt_m(name: &str, m: &Mat4) -> String {
    let vals: Vec<String> = m.m.iter().flatten().map(|v| format!("{v:.10}")).collect();
    format!("\"{name}\":[{}]", vals.join(","))
}

fn mat_from_trs(loc: [f64; 3], rot: [f64; 3], scale: [f64; 3], order: EulerOrder) -> Mat4 {
    let mut m = eul_to_mat4(rot, order);
    for c in 0..3 {
        for r in 0..3 {
            m.m[r][c] *= scale[c];
        }
        m.m[c][3] = loc[c];
    }
    m
}

fn mul_mat4(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut m = [[0.0_f64; 4]; 4];
    for r in 0..4 {
        for c in 0..4 {
            m[r][c] = (0..4).map(|k| a.m[r][k] * b.m[k][c]).sum();
        }
    }
    Mat4 { m }
}

fn main() {
    // Parse exact rest/pose/object/target matrices passed from Blender via argv? No, deterministic matching setup!
    // Armature object transform in world space.
    let ob_world = Transform {
        location: [1.0, -0.5, 0.75],
        rotation_euler: [0.15, -0.2, 0.35],
        scale: [1.0, 1.0, 1.0],
    }
    .to_matrix();
    // Root bone rest: head=(0,0,0), tail=(0,1,0) -> arm_mat = Identity
    let parent_rest = Mat4::IDENTITY;
    // Root bone pose local transform
    let parent_local = mat_from_trs([0.3, 0.1, -0.2], [0.25, -0.35, 0.4], [1.0, 1.0, 1.0], EulerOrder::Xyz);
    let parent_pose = mul_mat4(&parent_rest, &parent_local);
    // Child bone rest: head=(0,1,0), tail=(0,2,0) -> arm_mat = translate(0,1,0)
    let child_rest = mat_from_trs([0.0, 1.0, 0.0], [0.0, 0.0, 0.0], [1.0, 1.0, 1.0], EulerOrder::Xyz);
    let child_ctx = PoseBoneSpaceContext {
        object_to_world: ob_world,
        bone_rest_arm_mat: child_rest,
        parent_rest_arm_mat: Some(parent_rest),
        parent_pose_mat: Some(parent_pose),
    };
    let root_ctx = PoseBoneSpaceContext {
        object_to_world: ob_world,
        bone_rest_arm_mat: parent_rest,
        parent_rest_arm_mat: None,
        parent_pose_mat: None,
    };

    // Child bone local pose transform (arbitrary large Euler angles for limit tests)
    let child_local = mat_from_trs([0.2, -0.3, 0.4], [0.95, -0.75, 1.25], [1.2, 0.85, 1.35], EulerOrder::Xyz);
    let child_offset = mul_mat4(&parent_pose, &child_rest);
    let child_pose = mul_mat4(&child_offset, &child_local);
    let child_world = mul_mat4(&ob_world, &child_pose);

    let target_world = mat_from_trs([3.2, -1.4, 2.1], [0.45, 0.3, -0.55], [1.15, 1.4, 0.8], EulerOrder::Xyz);
    let inv = mat_from_trs([-0.4, 0.25, 0.15], [0.1, -0.2, 0.18], [1.0, 1.0, 1.0], EulerOrder::Xyz);

    let mut parts = Vec::new();

    // Note: in Blender, pose_bone.matrix is in ARMATURE/POSE space; world = ob_world @ pose_bone.matrix.
    let ob_inv = ob_world.inverse_affine().unwrap();
    let to_pose = |w: Mat4| mul_mat4(&ob_inv, &w);

    // 1. CHILD_OF cases (evaluated in WORLD space on child bone; plus POSE default owner_space case!)
    for (name, flags, inf) in [
        ("child_of_all_1", ChildOfFlags::ALL, 1.0),
        ("child_of_all_045", ChildOfFlags::ALL, 0.45),
        (
            "child_of_loc_xz",
            ChildOfFlags { use_location: [true, false, true], use_rotation: [false; 3], use_scale: [false; 3] },
            1.0,
        ),
        (
            "child_of_rot_yz",
            ChildOfFlags { use_location: [false; 3], use_rotation: [false, true, true], use_scale: [false; 3] },
            1.0,
        ),
        (
            "child_of_scale_xy",
            ChildOfFlags { use_location: [false; 3], use_rotation: [false; 3], use_scale: [true, true, false] },
            1.0,
        ),
        (
            "child_of_mixed_07",
            ChildOfFlags { use_location: [true, false, true], use_rotation: [false, true, false], use_scale: [true, false, true] },
            0.7,
        ),
    ] {
        let w = child_of_w287(child_world, target_world, inv, flags, EulerOrder::Xyz, EulerOrder::Xyz, inf).unwrap();
        parts.push(fmt_m(name, &to_pose(w)));
    }
    // Pose-bone default owner_space='POSE' with target_space='WORLD' (CONSTRAINT_SPACEONCE):
    let co_pose_raw = child_of_w287(child_pose, target_world, inv, ChildOfFlags::ALL, EulerOrder::Xyz, EulerOrder::Xyz, 1.0).unwrap();
    parts.push(fmt_m("child_of_pose_space_all_1", &to_pose(co_pose_raw)));

    // 2. COPY_TRANSFORMS all mix modes (WORLD space)
    for (name, mix, inf) in [
        ("ct_replace", CopyTransformsMixMode::Replace, 1.0),
        ("ct_before", CopyTransformsMixMode::Before, 1.0),
        ("ct_after", CopyTransformsMixMode::After, 1.0),
        ("ct_aligned", CopyTransformsMixMode::Aligned, 1.0),
        ("ct_before_full", CopyTransformsMixMode::BeforeFull, 1.0),
        ("ct_after_full", CopyTransformsMixMode::AfterFull, 1.0),
        ("ct_before_split", CopyTransformsMixMode::BeforeSplit, 1.0),
        ("ct_after_split", CopyTransformsMixMode::AfterSplit, 1.0),
        ("ct_before_split_06", CopyTransformsMixMode::BeforeSplit, 0.6),
    ] {
        let w = copy_transforms_w287(child_world, target_world, mix, false, inf).unwrap();
        parts.push(fmt_m(name, &to_pose(w)));
    }

    // 3. LIMIT_ROTATION across all 5 non-XYZ orders + XYZ, plus WORLD/POSE/LOCAL, plus legacy/influence
    let min_r = [-0.35, -0.25, -0.45];
    let max_r = [0.40, 0.35, 0.55];
    for (oname, order) in [
        ("XYZ", EulerOrder::Xyz),
        ("XZY", EulerOrder::Xzy),
        ("YXZ", EulerOrder::Yxz),
        ("YZX", EulerOrder::Yzx),
        ("ZXY", EulerOrder::Zxy),
        ("ZYX", EulerOrder::Zyx),
    ] {
        let w = limit_rotation_w287(
            child_world,
            &child_ctx,
            ConstraintSpace::World,
            order,
            [true, true, true],
            min_r,
            max_r,
            false,
            true,
            1.0,
        )
        .unwrap();
        parts.push(fmt_m(&format!("lr_world_{oname}"), &to_pose(w)));
    }
    for (sname, sp) in [
        ("POSE", ConstraintSpace::Pose),
        ("LOCAL", ConstraintSpace::Local),
    ] {
        let w = limit_rotation_w287(
            child_world,
            &child_ctx,
            sp,
            EulerOrder::Yxz,
            [true, true, true],
            min_r,
            max_r,
            false,
            true,
            1.0,
        )
        .unwrap();
        parts.push(fmt_m(&format!("lr_yxz_{sname}"), &to_pose(w)));
    }
    let lr_inf = limit_rotation_w287(
        child_world,
        &child_ctx,
        ConstraintSpace::Local,
        EulerOrder::Zxy,
        [true, false, true],
        min_r,
        max_r,
        false,
        true,
        0.65,
    )
    .unwrap();
    parts.push(fmt_m("lr_zxy_local_065", &to_pose(lr_inf)));

    // Also test root bone with POSE space and large rotation crossing pi (legacy vs cyclic)
    let root_wrap_pose = mat_from_trs([0.0; 3], [2.9, -0.5, 0.2], [1.0, 1.0, 1.0], EulerOrder::Xyz);
    let root_wrap_world = mul_mat4(&ob_world, &root_wrap_pose);
    let lr_cyc = limit_rotation_w287(
        root_wrap_world,
        &root_ctx,
        ConstraintSpace::Pose,
        EulerOrder::Xyz,
        [true, false, false],
        [2.4, 0.0, 0.0],
        [3.6, 0.0, 0.0],
        false,
        false,
        1.0,
    )
    .unwrap();
    parts.push(fmt_m("lr_cyclic_wrap", &to_pose(lr_cyc)));

    let lr_leg = limit_rotation_w287(
        root_wrap_world,
        &root_ctx,
        ConstraintSpace::Pose,
        EulerOrder::Xyz,
        [true, false, false],
        [-0.5, 0.0, 0.0],
        [0.5, 0.0, 0.0],
        true,
        false,
        1.0,
    )
    .unwrap();
    parts.push(fmt_m("lr_legacy_clamp", &to_pose(lr_leg)));

    // Sanity check unused: remove EulerOrder::YXZ typo wait
    println!("{{{}}}", parts.join(","));
}
