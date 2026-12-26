//! Standalone template-free Blender 5.2.2 LTS full-scene `.blend` writer (`BLENDER17-01v0502`, raw or Zstd).
//! Supports named Collections, parent/child hierarchies, Materials, Cameras, Lights (`Lamp`),
//! and live editable `ModifierData` linked lists (`Bevel`, `Subsurf`, `Mirror`, `Solidify`, `Array`).

use super::*;
use crate::SdnaSchema;
use std::collections::BTreeMap;

#[path = "scene_rig_anim.rs"]
pub mod rig_anim;
pub use rig_anim::{BlendActionSpec, BlendArmatureSpec, BlendFCurveSpec};
#[path = "scene_ext101.rs"]
pub mod ext101;
pub use ext101::{BlendLimitLocSpec, BlendNlaStripSpec, BlendPoseChannelSpec};
#[path = "scene_ext110.rs"]
pub mod ext110;
pub use ext110::{BlendDriverSpec, BlendGeoNodeTreeSpec, BlendGreasePencilSpec};
#[path = "scene_ext141.rs"]
pub mod ext141;

const DNA: &[u8] = include_bytes!("../blender522.sdna");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlendLightKind {
    Point = 0,
    Sun = 1,
    Spot = 2,
    Area = 4,
}

#[derive(Debug, Clone)]
pub struct BlendMaterialSpec<'a> {
    pub name: &'a str,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
}

#[derive(Debug, Clone)]
pub struct BlendMeshSpec<'a> {
    pub name: &'a str,
    pub mesh: &'a Mesh,
    pub transform: Transform,
    pub parent: Option<&'a str>,
    pub collection: Option<&'a str>,
    pub material_indices: &'a [usize],
    pub modifiers: &'a [BlendModItem<'a>],
}

#[derive(Debug, Clone)]
pub struct BlendCameraSpec<'a> {
    pub name: &'a str,
    pub transform: Transform,
    pub lens_mm: f32,
    pub sensor_width_mm: f32,
    pub orthographic: bool,
    pub ortho_scale: f32,
    pub clip_start: f32,
    pub clip_end: f32,
    pub parent: Option<&'a str>,
    pub collection: Option<&'a str>,
}

#[derive(Debug, Clone)]
pub struct BlendLightSpec<'a> {
    pub name: &'a str,
    pub transform: Transform,
    pub kind: BlendLightKind,
    pub color: [f32; 3],
    pub energy: f32,
    pub radius: f32,
    pub parent: Option<&'a str>,
    pub collection: Option<&'a str>,
}

#[derive(Debug, Clone)]
pub struct BlendFullScene<'a> {
    pub fps: i16,
    pub compress_zstd: bool,
    pub materials: &'a [BlendMaterialSpec<'a>],
    pub meshes: &'a [BlendMeshSpec<'a>],
    pub cameras: &'a [BlendCameraSpec<'a>],
    pub lights: &'a [BlendLightSpec<'a>],
    pub armatures: &'a [BlendArmatureSpec<'a>],
    pub actions: &'a [BlendActionSpec<'a>],
    pub constraints: &'a [BlendLimitLocSpec<'a>],
    pub nla_strips: &'a [BlendNlaStripSpec<'a>],
    pub drivers: &'a [BlendDriverSpec<'a>],
    pub geo_node_trees: &'a [BlendGeoNodeTreeSpec<'a>],
    pub grease_pencils: &'a [BlendGreasePencilSpec<'a>],
}

/// Layout of ID.name in the pinned SDNA: two code bytes, UTF-8, trailing NUL.
#[derive(Clone, Copy)]
struct IdNameField { offset: usize, width: usize }

impl IdNameField {
    fn from_schema(schema: &SdnaSchema) -> Self {
        let field = schema.get_struct("ID").and_then(|s| s.field("name")).expect("pinned SDNA ID.name");
        Self { offset: field.offset, width: field.size }
    }

    fn validate(self, name: &str) -> Result<(), AetherError> {
        if name.is_empty() || name.contains('\0') || name.len() > self.width.saturating_sub(3) {
            return Err(AetherError::InvalidInput(format!("Invalid Blender ID name: '{name}'")));
        }
        Ok(())
    }

    fn write(self, buf: &mut [u8], code: &[u8; 2], name: &str) -> Result<(), AetherError> {
        self.validate(name)?;
        let slot = &mut buf[self.offset..self.offset + self.width];
        slot.fill(0);
        slot[..2].copy_from_slice(code);
        slot[2..2 + name.len()].copy_from_slice(name.as_bytes());
        Ok(())
    }
}

fn init_object_buf(
    blank_ob: &[u8],
    off_ob: &dyn Fn(&str) -> usize,
    id_name: IdNameField,
    off_id_us: usize,
    name: &str,
    ob_type: i16,
    data_ptr: u64,
    parent_ptr: u64,
    tr: &Transform,
    mod_head: u64,
    mod_tail: u64,
) -> Result<Vec<u8>, AetherError> {
    let mut o = blank_ob.to_vec();
    id_name.write(&mut o, b"OB", name)?;
    write_i32_at(&mut o, off_id_us, 1);
    write_u64_at(&mut o, off_ob("data"), data_ptr);
    write_i16_at(&mut o, off_ob("type"), ob_type);
    write_i16_at(&mut o, off_ob("rotmode"), 1);
    if parent_ptr != 0 {
        write_u64_at(&mut o, off_ob("parent"), parent_ptr);
    }
    if mod_head != 0 {
        write_u64_at(&mut o, off_ob("modifiers"), mod_head);
        write_u64_at(&mut o, off_ob("modifiers") + 8, mod_tail);
    }
    o[off_ob("duplicator_visibility_flag")] = 3;
    o[off_ob("dt")] = 5;
    for (k, v) in [
        ("loc", tr.location),
        ("rot", tr.rotation_euler),
        ("size", tr.scale),
        ("dscale", [1.0; 3]),
    ] {
        write_f32x3_at(&mut o, off_ob(k), v);
    }
    for k in ["quat", "dquat"] {
        write_f32_at(&mut o, off_ob(k), 1.0);
    }
    for i in 0..4 {
        write_f32_at(&mut o, off_ob("col") + 4 * i, 1.0);
        for k in ["parentinv", "constinv"] {
            write_f32_at(&mut o, off_ob(k) + 20 * i, 1.0);
        }
    }
    Ok(o)
}

fn build_modifier_blocks(
    schema: &SdnaSchema,
    mods: &[BlendModItem<'_>],
    alloc: &mut impl FnMut() -> u64,
    uid_base: i32,
) -> Result<(u64, u64, Vec<(i32, u64, Vec<u8>)>), AetherError> {
    if mods.is_empty() {
        return Ok((0, 0, Vec::new()));
    }
    let idx = |n: &str| schema.struct_by_name[n] as i32;
    let md_s = schema.get_struct("ModifierData").unwrap();
    let off_next = md_s.field_offset("next").unwrap_or(0);
    let off_prev = md_s.field_offset("prev").unwrap_or(8);
    let off_type = md_s.field_offset("type").unwrap_or(16);
    let off_mode = md_s.field_offset("mode").unwrap_or(20);
    let off_flag = md_s.field_offset("flag").unwrap_or(28);
    let off_exp = md_s.field_offset("ui_expand_flag").unwrap_or(30);
    let off_uid = md_s.field_offset("persistent_uid").unwrap_or(36);
    let off_name = md_s.field_offset("name").unwrap_or(40);
    let put_name = |buf: &mut [u8], s: &str| {
        let sl = &mut buf[off_name..off_name + 64];
        sl.fill(0);
        let n = s.len().min(63);
        sl[..n].copy_from_slice(&s.as_bytes()[..n]);
    };

    let mut blocks = Vec::with_capacity(mods.len());
    for (i, item) in mods.iter().enumerate() {
        let ptr = alloc();
        let (st_name, ty_code, mut buf) = match *item {
            BlendModItem::Subsurf { name, levels, render_levels } => {
                let s = schema.get_struct("SubsurfModifierData").unwrap();
                let mut b = vec![0u8; s.size];
                put_name(&mut b, name);
                if let Some(o) = s.field_offset("levels") { write_i16_at(&mut b, o, levels); }
                if let Some(o) = s.field_offset("renderLevels") { write_i16_at(&mut b, o, render_levels); }
                if let Some(o) = s.field_offset("flags") { write_i16_at(&mut b, o, 20); }
                if let Some(o) = s.field_offset("uv_smooth") { write_i16_at(&mut b, o, 4); }
                if let Some(o) = s.field_offset("quality") { write_i16_at(&mut b, o, 3); }
                if let Some(o) = s.field_offset("adaptive_pixel_size") { write_f32_at(&mut b, o, 1.0); }
                if let Some(o) = s.field_offset("adaptive_object_edge_length") { write_f32_at(&mut b, o, 0.01); }
                ("SubsurfModifierData", 1, b)
            }
            BlendModItem::Bevel { name, width, segments } => {
                let s = schema.get_struct("BevelModifierData").unwrap();
                let mut b = vec![0u8; s.size];
                put_name(&mut b, name);
                if let Some(o) = s.field_offset("value") { write_f32_at(&mut b, o, width); }
                if let Some(o) = s.field_offset("res") { write_i32_at(&mut b, o, segments); }
                if let Some(o) = s.field_offset("lim_flags") { write_i16_at(&mut b, o, 8); }
                if let Some(o) = s.field_offset("mat") { write_i16_at(&mut b, o, -1); }
                if let Some(o) = s.field_offset("profile") { write_f32_at(&mut b, o, 0.5); }
                if let Some(o) = s.field_offset("bevel_angle") { write_f32_at(&mut b, o, 30.0_f32.to_radians()); }
                if let Some(o) = s.field_offset("spread") { write_f32_at(&mut b, o, 0.1); }
                ("BevelModifierData", 24, b)
            }
            BlendModItem::Mirror { name, use_x, use_y, use_z, merge_threshold } => {
                let s = schema.get_struct("MirrorModifierData").unwrap();
                let mut b = vec![0u8; s.size];
                put_name(&mut b, name);
                let mut mf = 64i16;
                if use_x { mf |= 8; }
                if use_y { mf |= 16; }
                if use_z { mf |= 32; }
                if let Some(o) = s.field_offset("flag") { write_i16_at(&mut b, o, mf); }
                if let Some(o) = s.field_offset("tolerance") { write_f32_at(&mut b, o, merge_threshold); }
                if let Some(o) = s.field_offset("bisect_threshold") { write_f32_at(&mut b, o, 0.001); }
                if let Some(o) = s.field_offset("use_correct_order_on_merge") { b[o] = 1; }
                ("MirrorModifierData", 5, b)
            }
            BlendModItem::Solidify { name, thickness, offset_fac } => {
                let s = schema.get_struct("SolidifyModifierData").unwrap();
                let mut b = vec![0u8; s.size];
                put_name(&mut b, name);
                if let Some(o) = s.field_offset("offset") { write_f32_at(&mut b, o, thickness); }
                if let Some(o) = s.field_offset("offset_fac") { write_f32_at(&mut b, o, offset_fac); }
                if let Some(o) = s.field_offset("nonmanifold_offset_mode") { b[o] = 2; }
                if let Some(o) = s.field_offset("flag") { write_i32_at(&mut b, o, 1); }
                if let Some(o) = s.field_offset("merge_tolerance") { write_f32_at(&mut b, o, 0.0001); }
                ("SolidifyModifierData", 33, b)
            }
            BlendModItem::Array { name, count, relative_offset } => {
                let s = schema.get_struct("ArrayModifierData").unwrap();
                let mut b = vec![0u8; s.size];
                put_name(&mut b, name);
                if let Some(o) = s.field_offset("scale") {
                    write_f32_at(&mut b, o, relative_offset[0]);
                    write_f32_at(&mut b, o + 4, relative_offset[1]);
                    write_f32_at(&mut b, o + 8, relative_offset[2]);
                }
                if let Some(o) = s.field_offset("merge_dist") { write_f32_at(&mut b, o, 0.01); }
                if let Some(o) = s.field_offset("offset_type") { write_i32_at(&mut b, o, 2); }
                if let Some(o) = s.field_offset("count") { write_i32_at(&mut b, o, count); }
                ("ArrayModifierData", 12, b)
            }
        };
        write_i32_at(&mut buf, off_type, ty_code);
        write_i32_at(&mut buf, off_mode, 7);
        write_i16_at(&mut buf, off_flag, 1);
        write_i16_at(&mut buf, off_exp, 1);
        write_i32_at(&mut buf, off_uid, uid_base + i as i32);
        blocks.push((idx(st_name), ptr, buf));
    }
    let n = blocks.len();
    for i in 0..n {
        let prev = if i == 0 { 0 } else { blocks[i - 1].1 };
        let next = if i + 1 == n { 0 } else { blocks[i + 1].1 };
        write_u64_at(&mut blocks[i].2, off_next, next);
        write_u64_at(&mut blocks[i].2, off_prev, prev);
    }
    Ok((blocks[0].1, blocks[n - 1].1, blocks))
}

/// Write a complete Blender 5.2.2 LTS `.blend` file with zero template `.blend` dependency.
pub fn export_full_blend_scene(spec: &BlendFullScene<'_>) -> Result<Vec<u8>, AetherError> {
    export_full_blend_scene_with_world(spec, None)
}

/// Include a World datablock in the same scene as rigs and meshes.
pub fn export_full_blend_scene_with_world(spec: &BlendFullScene<'_>, world: Option<&BlendWorldSpec<'_>>) -> Result<Vec<u8>, AetherError> {
    if spec.fps < 1 {
        return Err(AetherError::InvalidInput("FPS must be >= 1".into()));
    }
    let schema = crate::parse_sdna(DNA, 8, true)?;
    let id_name = IdNameField::from_schema(&schema);
    for m in spec.materials { id_name.validate(m.name)?; }
    let mut ob_names = std::collections::BTreeSet::new();
    for m in spec.meshes {
        id_name.validate(m.name)?;
        if !ob_names.insert(m.name) || m.mesh.faces.is_empty() {
            return Err(AetherError::InvalidInput(format!("Duplicate or empty mesh object '{}'", m.name)));
        }
    }
    for c in spec.cameras {
        id_name.validate(c.name)?;
        if !ob_names.insert(c.name) { return Err(AetherError::InvalidInput(format!("Duplicate object '{}'", c.name))); }
    }
    for l in spec.lights {
        id_name.validate(l.name)?;
        if !ob_names.insert(l.name) { return Err(AetherError::InvalidInput(format!("Duplicate object '{}'", l.name))); }
    }
    for a in spec.armatures {
        id_name.validate(a.name)?;
        if !ob_names.insert(a.name) { return Err(AetherError::InvalidInput(format!("Duplicate object '{}'", a.name))); }
    }
    for gp in spec.grease_pencils {
        id_name.validate(gp.name)?;
        if !ob_names.insert(gp.name) { return Err(AetherError::InvalidInput(format!("Duplicate object '{}'", gp.name))); }
    }
    for ac in spec.actions { id_name.validate(ac.name)?; }
    // A missing or cyclic parent cannot safely be recovered by assigning a null pointer.
    let parents: BTreeMap<_,_> = spec.meshes.iter().map(|m| (m.name,m.parent))
        .chain(spec.cameras.iter().map(|m| (m.name,m.parent)))
        .chain(spec.lights.iter().map(|m| (m.name,m.parent)))
        .chain(spec.armatures.iter().map(|m| (m.name,m.parent)))
        .chain(spec.grease_pencils.iter().map(|m| (m.name,m.parent))).collect();
    let mut done = std::collections::BTreeSet::new();
    for &name in parents.keys() {
        let mut path = std::collections::BTreeSet::new();
        let mut next = Some(name);
        while let Some(node) = next {
            if done.contains(node) { break; }
            if !path.insert(node) {
                return Err(AetherError::InvalidInput(format!("Cyclic Blender parent at '{node}'")));
            }
            next = *parents.get(node).ok_or_else(|| AetherError::InvalidInput(format!("Unknown Blender parent '{node}'")))?;
        }
        done.extend(path);
    }

    let idx = |n: &str| schema.struct_by_name[n] as i32;
    let blank = |n: &str| vec![0u8; schema.structs[idx(n) as usize].size];
    let off = |ty: &str, n: &str| {
        schema.field_path_offset(ty, n).unwrap_or_else(|| panic!("Missing SDNA {ty}.{n}"))
    };
    let off_id_us = off("ID", "us");
    let id = |buf: &mut [u8], p: &[u8; 2], n: &str| -> Result<(), AetherError> {
        id_name.write(buf, p, n)?;
        write_i32_at(buf, off_id_us, 1);
        Ok(())
    };

    let mut addr = 0x10000u64;
    let mut alloc = || {
        addr += 0x10000;
        addr
    };

    let scene = alloc();
    let layer = alloc();
    let master = alloc();
    let tools = alloc();

    // Allocate pointers for materials and all objects first so parents/collections resolve cleanly.
    let mat_ptrs: Vec<u64> = spec.materials.iter().map(|_| alloc()).collect();
    let mut ob_ptr_by_name: BTreeMap<&str, u64> = BTreeMap::new();
    let mut col_names: Vec<&str> = Vec::new();

    let mesh_ptrs: Vec<(u64, u64)> = spec.meshes.iter().map(|m| {
        let ob = alloc();
        let me = alloc();
        ob_ptr_by_name.insert(m.name, ob);
        if let Some(c) = m.collection { if c != "Scene Collection" && !col_names.contains(&c) { col_names.push(c); } }
        (ob, me)
    }).collect();
    let cam_ptrs: Vec<(u64, u64)> = spec.cameras.iter().map(|c| {
        let ob = alloc();
        let ca = alloc();
        ob_ptr_by_name.insert(c.name, ob);
        if let Some(col) = c.collection { if col != "Scene Collection" && !col_names.contains(&col) { col_names.push(col); } }
        (ob, ca)
    }).collect();
    let light_ptrs: Vec<(u64, u64)> = spec.lights.iter().map(|l| {
        let ob = alloc();
        let la = alloc();
        ob_ptr_by_name.insert(l.name, ob);
        if let Some(col) = l.collection { if col != "Scene Collection" && !col_names.contains(&col) { col_names.push(col); } }
        (ob, la)
    }).collect();
    let arm_ptrs: Vec<(u64, u64)> = spec.armatures.iter().map(|a| {
        let ob = alloc();
        let ar = alloc();
        ob_ptr_by_name.insert(a.name, ob);
        if let Some(col) = a.collection { if col != "Scene Collection" && !col_names.contains(&col) { col_names.push(col); } }
        (ob, ar)
    }).collect();
    let gp_ptrs: Vec<(u64, u64)> = spec.grease_pencils.iter().map(|gp| {
        let ob = alloc();
        let gd = alloc();
        ob_ptr_by_name.insert(gp.name, ob);
        if let Some(col) = gp.collection { if col != "Scene Collection" && !col_names.contains(&col) { col_names.push(col); } }
        (ob, gd)
    }).collect();
    let mut act_by_target: BTreeMap<&str, (usize, u64, i32, String)> = BTreeMap::new();
    let act_ptrs: Vec<(u64, i32, String)> = spec.actions.iter().enumerate().map(|(i, ac)| {
        let ptr = alloc();
        let sh = rig_anim::slot_handle_for(i);
        let ident = format!("OB{}", ac.target_object);
        act_by_target.insert(ac.target_object, (i, ptr, sh, ident.clone()));
        (ptr, sh, ident)
    }).collect();

    let mut out = b"BLENDER17-01v0502".to_vec();

    // GLOB
    let mut g = blank("FileGlobal");
    g[..4].copy_from_slice(b"  45");
    for (f, v) in [("subversion", 45), ("minversion", 405), ("minsubversion", 85)] {
        write_i16_at(&mut g, off("FileGlobal", f), v);
    }
    write_u64_at(&mut g, off("FileGlobal", "curscene"), scene);
    write_u64_at(&mut g, off("FileGlobal", "cur_view_layer"), layer);
    write_large_bhead8(&mut out, "GLOB", idx("FileGlobal"), alloc(), &g, 1);

    // Scene
    let mut sc = blank("Scene");
    id(&mut sc, b"SC", "Scene")?;
    write_u64_at(&mut sc, off("Scene", "master_collection"), master);
    write_u64_at(&mut sc, off("Scene", "toolsettings"), tools);
    let world_ptr = world.map(|_| alloc());
    if let Some(ptr) = world_ptr { write_u64_at(&mut sc, off("Scene", "world"), ptr); }
    if let Some(&(cam_ob, _)) = cam_ptrs.first() {
        write_u64_at(&mut sc, off("Scene", "camera"), cam_ob);
    }
    for o in [0, 8] { write_u64_at(&mut sc, off("Scene", "view_layers") + o, layer); }
    for (k, v) in [("r.cfra", 1), ("r.sfra", 1), ("r.efra", 250), ("r.xsch", 1920), ("r.ysch", 1080), ("r.frame_step", 1)] {
        if let Some(o) = schema.field_path_offset("Scene", k) { write_i32_at(&mut sc, o, v); }
    }
    for (k, v) in [("r.frs_sec", spec.fps), ("r.size", 100), ("r.framapto", 100), ("r.images", 100)] {
        write_i16_at(&mut sc, off("Scene", k), v);
    }
    for k in ["r.xasp", "r.yasp", "r.frs_sec_base", "r.framelen", "unit.scale_length"] {
        write_f32_at(&mut sc, off("Scene", k), 1.0);
    }
    let eng = b"BLENDER_EEVEE";
    let at = off("Scene", "r.engine");
    sc[at..at + eng.len()].copy_from_slice(eng);
    write_large_bhead8(&mut out, "SC", idx("Scene"), scene, &sc, 1);
    write_large_bhead8(&mut out, "DATA", idx("ToolSettings"), tools, &blank("ToolSettings"), 1);

    // ViewLayer
    let mut vl = blank("ViewLayer");
    let vn = off("ViewLayer", "name");
    vl[vn..vn + 9].copy_from_slice(b"ViewLayer");
    vl[off("ViewLayer", "flag")] = 1;
    write_large_bhead8(&mut out, "DATA", idx("ViewLayer"), layer, &vl, 1);

    // Bucket objects into master vs child collections
    let mut master_obs: Vec<u64> = Vec::new();
    let mut child_obs: BTreeMap<&str, Vec<u64>> = col_names.iter().map(|&c| (c, Vec::new())).collect();
    for (m, &(ob, _)) in spec.meshes.iter().zip(&mesh_ptrs) {
        if let Some(c) = m.collection.filter(|&c| c != "Scene Collection") { child_obs.entry(c).or_default().push(ob); } else { master_obs.push(ob); }
    }
    for (c, &(ob, _)) in spec.cameras.iter().zip(&cam_ptrs) {
        if let Some(col) = c.collection.filter(|&c| c != "Scene Collection") { child_obs.entry(col).or_default().push(ob); } else { master_obs.push(ob); }
    }
    for (l, &(ob, _)) in spec.lights.iter().zip(&light_ptrs) {
        if let Some(col) = l.collection.filter(|&c| c != "Scene Collection") { child_obs.entry(col).or_default().push(ob); } else { master_obs.push(ob); }
    }
    for (a, &(ob, _)) in spec.armatures.iter().zip(&arm_ptrs) {
        if let Some(col) = a.collection.filter(|&c| c != "Scene Collection") { child_obs.entry(col).or_default().push(ob); } else { master_obs.push(ob); }
    }
    for (gp, &(ob, _)) in spec.grease_pencils.iter().zip(&gp_ptrs) {
        if let Some(col) = gp.collection.filter(|&c| c != "Scene Collection") { child_obs.entry(col).or_default().push(ob); } else { master_obs.push(ob); }
    }

    let child_col_ptrs: Vec<(&str, u64, u64)> = col_names.iter().map(|&c| (c, alloc(), alloc())).collect();

    // Master Collection
    let master_co_ptrs: Vec<u64> = master_obs.iter().map(|_| alloc()).collect();
    let mut col = blank("Collection");
    id(&mut col, b"GR", "Scene Collection")?;
    write_i16_at(&mut col, off("ID", "flag"), 1 << 10);
    col[off("Collection", "flag")] = 1 << 5;
    write_u64_at(&mut col, off("Collection", "owner_id"), scene);
    if !master_co_ptrs.is_empty() {
        write_u64_at(&mut col, off("Collection", "gobject"), master_co_ptrs[0]);
        write_u64_at(&mut col, off("Collection", "gobject") + 8, *master_co_ptrs.last().unwrap());
    }
    if !child_col_ptrs.is_empty() {
        write_u64_at(&mut col, off("Collection", "children"), child_col_ptrs[0].1);
        write_u64_at(&mut col, off("Collection", "children") + 8, child_col_ptrs.last().unwrap().1);
    }
    write_large_bhead8(&mut out, "DATA", idx("Collection"), master, &col, 1);

    let emit_col_objects = |out: &mut Vec<u8>, links: &[u64], obs: &[u64]| {
        for (i, (&link, &ob)) in links.iter().zip(obs).enumerate() {
            let mut co = blank("CollectionObject");
            if i > 0 { write_u64_at(&mut co, off("CollectionObject", "prev"), links[i - 1]); }
            if let Some(&nx) = links.get(i + 1) { write_u64_at(&mut co, off("CollectionObject", "next"), nx); }
            write_u64_at(&mut co, off("CollectionObject", "ob"), ob);
            write_large_bhead8(out, "DATA", idx("CollectionObject"), link, &co, 1);
        }
    };
    emit_col_objects(&mut out, &master_co_ptrs, &master_obs);

    // Emit ALL CollectionChild DATA blocks immediately under the master collection (before any GR ID block!).
    for (i, &(_cname, link_ptr, col_ptr)) in child_col_ptrs.iter().enumerate() {
        let mut cc = blank("CollectionChild");
        if i > 0 { write_u64_at(&mut cc, off("CollectionChild", "prev"), child_col_ptrs[i - 1].1); }
        if let Some(nx) = child_col_ptrs.get(i + 1) { write_u64_at(&mut cc, off("CollectionChild", "next"), nx.1); }
        write_u64_at(&mut cc, off("CollectionChild", "collection"), col_ptr);
        write_large_bhead8(&mut out, "DATA", idx("CollectionChild"), link_ptr, &cc, 1);
    }

    // Child Collections (GR ID blocks) + their own CollectionObject DATA blocks
    for &(cname, _link_ptr, col_ptr) in &child_col_ptrs {
        let obs = &child_obs[cname];
        let links: Vec<u64> = obs.iter().map(|_| alloc()).collect();
        let mut cb = blank("Collection");
        id(&mut cb, b"GR", cname)?;
        if !links.is_empty() {
            write_u64_at(&mut cb, off("Collection", "gobject"), links[0]);
            write_u64_at(&mut cb, off("Collection", "gobject") + 8, *links.last().unwrap());
        }
        write_large_bhead8(&mut out, "GR", idx("Collection"), col_ptr, &cb, 1);
        emit_col_objects(&mut out, &links, obs);
    }

    if let (Some(w), Some(ptr)) = (world, world_ptr) {
        id_name.validate(w.name)?;
        if !w.horizon_rgb.iter().all(|v| v.is_finite()) {return Err(AetherError::InvalidInput("Non-finite world color".into()));}
        let mut wb = blank("World");
        id(&mut wb, b"WO", w.name)?;
        for (k,v) in ["horr","horg","horb"].into_iter().zip(w.horizon_rgb) {
            write_f32_at(&mut wb,off("World",k),v);
        }
        write_large_bhead8(&mut out,"WO",idx("World"),ptr,&wb,1);
    }
    // Materials (with standalone embedded `ShaderNodeTree`: Principled BSDF -> Output Material)
    for (mat, &ptr) in spec.materials.iter().zip(&mat_ptrs) {
        let nt_ptr = alloc();
        let mut mb = blank("Material");
        id(&mut mb, b"MA", mat.name)?;
        mb[off("Material", "use_nodes")] = 1;
        write_u64_at(&mut mb, off("Material", "nodetree"), nt_ptr);
        write_f32_at(&mut mb, off("Material", "r"), mat.base_color[0]);
        write_f32_at(&mut mb, off("Material", "g"), mat.base_color[1]);
        write_f32_at(&mut mb, off("Material", "b"), mat.base_color[2]);
        write_f32_at(&mut mb, off("Material", "a"), mat.base_color[3]);
        write_f32_at(&mut mb, off("Material", "metallic"), mat.metallic);
        write_f32_at(&mut mb, off("Material", "roughness"), mat.roughness);
        write_f32_at(&mut mb, off("Material", "alpha"), mat.base_color[3]);
        write_large_bhead8(&mut out, "MA", idx("Material"), ptr, &mb, 1);
        ext101::emit_material_shader_tree(&mut out, &schema, nt_ptr, ptr, mat, &mut alloc);
    }

    let blank_ob = blank("Object");
    let off_ob = |k: &str| off("Object", k);

    // Meshes + Objects + Editable ModifierData
    for (m_idx, (ms, &(ob, me))) in spec.meshes.iter().zip(&mesh_ptrs).enumerate() {
        let parent_ptr = ms.parent.and_then(|p| ob_ptr_by_name.get(p).copied()).unwrap_or(0);
        let (mut mod_head, mut mod_tail, mut mod_blocks) = build_modifier_blocks(&schema, ms.modifiers, &mut alloc, (m_idx as i32 + 1) * 1000)?;
        let ob_gns: Vec<&BlendGeoNodeTreeSpec<'_>> = spec.geo_node_trees.iter().filter(|g| g.target_object == ms.name).collect();
        let mut gn_emit: Vec<(&BlendGeoNodeTreeSpec<'_>, u64)> = Vec::new();
        for (gi, g) in ob_gns.iter().enumerate() {
            let nt_p = alloc();
            let (nr, ptr, bytes) = ext110::build_nodes_modifier_block(&schema, g.modifier_name, nt_p, mod_tail, (m_idx as i32 + 1) * 1000 + 500 + gi as i32, &mut alloc);
            if let Some((_, _prev_p, ref mut prev_b)) = mod_blocks.last_mut() {
                write_u64_at(prev_b, off("ModifierData", "next"), ptr);
            } else {
                mod_head = ptr;
            }
            mod_tail = ptr;
            mod_blocks.push((nr, ptr, bytes));
            gn_emit.push((g, nt_p));
        }
        let ob_csts: Vec<&BlendLimitLocSpec<'_>> = spec.constraints.iter().filter(|c| c.target_object == ms.name).collect();
        let (cst_head, cst_tail, cst_blocks) = ext101::build_constraint_blocks(&schema, &ob_csts, &mut alloc);
        let mut ob_buf = init_object_buf(&blank_ob, &off_ob, id_name, off_id_us, ms.name, 1, me, parent_ptr, &ms.transform, mod_head, mod_tail)?;
        if cst_head != 0 {
            write_u64_at(&mut ob_buf, off_ob("constraints"), cst_head);
            write_u64_at(&mut ob_buf, off_ob("constraints") + 8, cst_tail);
        }
        let ob_nla: Vec<(&BlendNlaStripSpec<'_>, u64, i32, String)> = spec.nla_strips.iter().filter(|n| n.target_object == ms.name).filter_map(|n| {
            let (ai, _) = spec.actions.iter().enumerate().find(|(_, a)| a.name == n.action_name)?;
            Some((n, act_ptrs[ai].0, act_ptrs[ai].1, act_ptrs[ai].2.clone()))
        }).collect();
        let ob_drvs: Vec<(&BlendDriverSpec<'_>, u64)> = spec.drivers.iter().filter(|d| d.target_object == ms.name).filter_map(|d| {
            let src_p = ob_ptr_by_name.get(d.source_object).copied()?;
            Some((d, src_p))
        }).collect();
        let nla_track_ptrs: Vec<u64> = ob_nla.iter().map(|_| alloc()).collect();
        let adt_info = act_by_target.get(ms.name).map(|&(_, ac_p, sh, ref id_s)| (alloc(), ac_p, sh, id_s.clone()));
        let adt_ptr_opt = adt_info.as_ref().map(|x| x.0).or_else(|| (!ob_nla.is_empty() || !ob_drvs.is_empty()).then(&mut alloc));
        if let Some(adt_p) = adt_ptr_opt {
            write_u64_at(&mut ob_buf, off_ob("adt"), adt_p);
        }
        write_large_bhead8(&mut out, "OB", idx("Object"), ob, &ob_buf, 1);
        if let Some(adt_p) = adt_ptr_opt {
            let mut adt = vec![0u8; schema.structs[idx("AnimData") as usize].size];
            write_f32_at(&mut adt, off("AnimData", "act_influence"), 1.0);
            if let Some((_, ac_p, sh, ref id_s)) = adt_info {
                write_u64_at(&mut adt, off("AnimData", "action"), ac_p);
                write_i32_at(&mut adt, off("AnimData", "slot_handle"), sh);
                let sf = schema.get_struct("AnimData").and_then(|s| s.field("slot_name").or_else(|| s.field("last_slot_identifier"))).expect("AnimData.slot_name");
                let cap = sf.size.min(adt.len() - sf.offset);
                let sl = &mut adt[sf.offset..sf.offset + cap];
                let n = id_s.len().min(cap.saturating_sub(1));
                sl[..n].copy_from_slice(&id_s.as_bytes()[..n]);
            }
            if !nla_track_ptrs.is_empty() {
                write_u64_at(&mut adt, off("AnimData", "nla_tracks"), nla_track_ptrs[0]);
                write_u64_at(&mut adt, off("AnimData", "nla_tracks") + 8, *nla_track_ptrs.last().unwrap());
            }
            let mut drv_buf = Vec::new();
            let (dh, dt) = ext110::emit_driver_blocks(&mut drv_buf, &schema, &ob_drvs, &mut alloc);
            if dh != 0 {
                write_u64_at(&mut adt, off("AnimData", "drivers"), dh);
                write_u64_at(&mut adt, off("AnimData", "drivers") + 8, dt);
            }
            write_large_bhead8(&mut out, "DATA", idx("AnimData"), adt_p, &adt, 1);
            ext101::emit_nla_blocks(&mut out, &schema, &ob_nla, &nla_track_ptrs, &mut alloc);
            out.extend_from_slice(&drv_buf);
        }
        for (nr, ptr, bytes) in mod_blocks {
            write_large_bhead8(&mut out, "DATA", nr, ptr, &bytes, 1);
        }
        for (nr, ptr, bytes) in cst_blocks {
            write_large_bhead8(&mut out, "DATA", nr, ptr, &bytes, 1);
        }
        for (g, nt_p) in gn_emit {
            ext110::emit_geometry_node_tree(&mut out, &schema, g, nt_p, &mut alloc)?;
        }

        let (nv, ne, np, nl, po, attrs, nattrs, blocks) = build_mesh_attr_blocks(&schema, ms.mesh, idx("Attribute"), idx("AttributeArray"), &mut alloc)?;
        let mut mb = blank("Mesh");
        id(&mut mb, b"ME", ms.name)?;
        for (k, v) in [("totvert", nv), ("totedge", ne), ("totpoly", np), ("totloop", nl), ("attribute_storage.dna_attributes_num", nattrs), ("act_face", -1)] {
            write_i32_at(&mut mb, off("Mesh", k), v);
        }
        write_u64_at(&mut mb, off("Mesh", "poly_offset_indices"), po);
        write_u64_at(&mut mb, off("Mesh", "attribute_storage.dna_attributes"), attrs);
        write_f32x3_at(&mut mb, off("Mesh", "size"), [1.0; 3]);
        let key_ptr = if !ms.mesh.shape_keys.is_empty() {
            let kp = alloc();
            write_u64_at(&mut mb, off("Mesh", "key"), kp);
            kp
        } else { 0 };

        // Material slot pointer array on Mesh
        let valid_mats: Vec<u64> = ms.material_indices.iter().filter_map(|&i| mat_ptrs.get(i).copied()).collect();
        let mat_arr_ptr = if !valid_mats.is_empty() {
            let p = alloc();
            write_u64_at(&mut mb, off("Mesh", "mat"), p);
            write_i16_at(&mut mb, off("Mesh", "totcol"), valid_mats.len() as i16);
            p
        } else { 0 };

        let mut groups = Vec::new();
        codex_deform::write_groups(&schema, ms.mesh, &mut mb, &mut groups, &mut alloc)?;
        write_large_bhead8(&mut out, "ME", idx("Mesh"), me, &mb, 1);
        out.extend(groups);
        if mat_arr_ptr != 0 {
            let mut raw_ptrs = Vec::with_capacity(valid_mats.len() * 8);
            for mp in valid_mats { raw_ptrs.extend_from_slice(&mp.to_le_bytes()); }
            write_large_bhead8(&mut out, "DATA", 0, mat_arr_ptr, &raw_ptrs, 1);
        }
        for (nr, ptr, count, bytes) in blocks {
            write_large_bhead8(&mut out, "DATA", nr, ptr, &bytes, count);
        }
        if key_ptr != 0 {
            rig_anim::emit_mesh_shapekeys(&mut out, &schema, ms.mesh, me, key_ptr, &mut alloc)?;
        }
    }

    // Cameras
    for (cs, &(ob, ca)) in spec.cameras.iter().zip(&cam_ptrs) {
        let parent_ptr = cs.parent.and_then(|p| ob_ptr_by_name.get(p).copied()).unwrap_or(0);
        let ob_buf = init_object_buf(&blank_ob, &off_ob, id_name, off_id_us, cs.name, 11, ca, parent_ptr, &cs.transform, 0, 0)?;
        write_large_bhead8(&mut out, "OB", idx("Object"), ob, &ob_buf, 1);
        let mut cb = blank("Camera");
        id(&mut cb, b"CA", cs.name)?;
        cb[off("Camera", "type")] = if cs.orthographic { 1 } else { 0 };
        write_f32_at(&mut cb, off("Camera", "lens"), cs.lens_mm);
        write_f32_at(&mut cb, off("Camera", "sensor_x"), cs.sensor_width_mm);
        write_f32_at(&mut cb, off("Camera", "ortho_scale"), cs.ortho_scale);
        write_f32_at(&mut cb, off("Camera", "clipsta"), cs.clip_start);
        write_f32_at(&mut cb, off("Camera", "clipend"), cs.clip_end);
        write_f32_at(&mut cb, off("Camera", "drawsize"), 1.0);
        write_large_bhead8(&mut out, "CA", idx("Camera"), ca, &cb, 1);
    }

    // Lights (`Lamp` struct in Blender 5.2.2 SDNA)
    for (ls, &(ob, la)) in spec.lights.iter().zip(&light_ptrs) {
        let parent_ptr = ls.parent.and_then(|p| ob_ptr_by_name.get(p).copied()).unwrap_or(0);
        let ob_buf = init_object_buf(&blank_ob, &off_ob, id_name, off_id_us, ls.name, 10, la, parent_ptr, &ls.transform, 0, 0)?;
        write_large_bhead8(&mut out, "OB", idx("Object"), ob, &ob_buf, 1);
        let mut lb = blank("Lamp");
        id(&mut lb, b"LA", ls.name)?;
        write_i16_at(&mut lb, off("Lamp", "type"), ls.kind as i16);
        write_f32_at(&mut lb, off("Lamp", "r"), ls.color[0]);
        write_f32_at(&mut lb, off("Lamp", "g"), ls.color[1]);
        write_f32_at(&mut lb, off("Lamp", "b"), ls.color[2]);
        write_f32_at(&mut lb, off("Lamp", "energy_new"), ls.energy);
        write_f32_at(&mut lb, off("Lamp", "radius"), ls.radius);
        write_f32_at(&mut lb, off("Lamp", "temperature"), 6500.0);
        write_f32_at(&mut lb, off("Lamp", "spotsize"), 45.0_f32.to_radians());
        write_f32_at(&mut lb, off("Lamp", "spotblend"), 0.15);
        write_f32_at(&mut lb, off("Lamp", "area_size"), 1.0);
        write_large_bhead8(&mut out, "LA", idx("Lamp"), la, &lb, 1);
    }

    // Armatures (`OB_ARMATURE = 25`) + optional `bPose` / `bPoseChannel`
    for (ars, &(ob, ar)) in spec.armatures.iter().zip(&arm_ptrs) {
        let parent_ptr = ars.parent.and_then(|p| ob_ptr_by_name.get(p).copied()).unwrap_or(0);
        let mut ob_buf = init_object_buf(&blank_ob, &off_ob, id_name, off_id_us, ars.name, 25, ar, parent_ptr, &ars.transform, 0, 0)?;
        let pose_ptr = if !ars.pose.is_empty() {
            let pp = alloc();
            write_u64_at(&mut ob_buf, off_ob("pose"), pp);
            pp
        } else { 0 };
        let adt_info = act_by_target.get(ars.name).map(|&(_, ac_p, sh, ref id_s)| (alloc(), ac_p, sh, id_s.clone()));
        if let Some((adt_ptr, _, _, _)) = &adt_info {
            write_u64_at(&mut ob_buf, off_ob("adt"), *adt_ptr);
        }
        write_large_bhead8(&mut out, "OB", idx("Object"), ob, &ob_buf, 1);
        if pose_ptr != 0 {
            ext101::emit_pose_blocks(&mut out, &schema, pose_ptr, ars.pose, &mut alloc);
        }
        if let Some((adt_ptr, ac_p, sh, ref id_s)) = adt_info {
            rig_anim::emit_object_animdata(&mut out, &schema, adt_ptr, ac_p, sh, id_s);
        }
        rig_anim::emit_armature_data(&mut out, &schema, ars, ar, &mut alloc)?;
    }

    // Standalone GreasePencil v3 (`OB_GREASE_PENCIL = 30`)
    for (gps, &(ob, gp)) in spec.grease_pencils.iter().zip(&gp_ptrs) {
        let parent_ptr = gps.parent.and_then(|p| ob_ptr_by_name.get(p).copied()).unwrap_or(0);
        let ob_buf = init_object_buf(&blank_ob, &off_ob, id_name, off_id_us, gps.name, 30, gp, parent_ptr, &gps.transform, 0, 0)?;
        write_large_bhead8(&mut out, "OB", idx("Object"), ob, &ob_buf, 1);
        ext110::emit_grease_pencil(&mut out, &schema, gps, gp, &mut alloc)?;
    }

    // Layered Blender 5.2.2 Actions (`bAction` + `ActionSlot` + `ActionLayer` + `ActionChannelbag`)
    for (ac_spec, &(ac_ptr, sh, ref ident)) in spec.actions.iter().zip(&act_ptrs) {
        rig_anim::emit_layered_action(&mut out, &schema, ac_spec, ac_ptr, sh, ident, &mut alloc)?;
    }

    write_large_bhead8(&mut out, "DNA1", 0, alloc(), DNA, 1);
    write_large_bhead8(&mut out, "ENDB", 0, 0, &[], 0);
    Ok(if spec.compress_zstd { wrap_zstd_raw_frame(&out) } else { out })
}
