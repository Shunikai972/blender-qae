//! Wave 151 pure-Rust stateful headless operators (`102` real ops across previously unrouted modules):
//! `extensions.*` (23), `preferences.*` (24), `file.*` (19), `text.*` (10),
//! `asset.*` (1), `info.*` (1), `screen.*` (3), `ui.*` (21).
//! Zero remote network calls, zero OS shell/file-association mutations, workspace-confined file I/O.

use crate::AetherEngine;
use aether_core::AetherError;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

pub const WAVE151_OPERATORS: &[&str] = &[
    // extensions.* (23)
    "extensions.package_disable", "extensions.package_mark_clear",
    "extensions.package_mark_clear_all", "extensions.package_mark_set",
    "extensions.package_mark_set_all", "extensions.package_obsolete_marked",
    "extensions.package_show_clear", "extensions.package_show_set",
    "extensions.package_show_settings", "extensions.package_theme_disable",
    "extensions.package_theme_enable", "extensions.package_uninstall",
    "extensions.package_uninstall_marked", "extensions.repo_lock_all",
    "extensions.repo_refresh_all", "extensions.repo_unlock", "extensions.repo_unlock_all",
    "extensions.status_clear", "extensions.status_clear_errors",
    "extensions.userpref_allow_online", "extensions.userpref_show_for_update",
    "extensions.userpref_show_online", "extensions.userpref_tags_set",
    // preferences.* (24)
    "preferences.addon_expand", "preferences.addon_refresh", "preferences.addon_remove",
    "preferences.addon_show", "preferences.autoexec_path_add", "preferences.autoexec_path_remove",
    "preferences.clear_filter", "preferences.copy_prev", "preferences.extension_repo_add",
    "preferences.extension_repo_remove", "preferences.keyconfig_activate",
    "preferences.keyconfig_export", "preferences.keyconfig_import", "preferences.keyconfig_remove",
    "preferences.keyconfig_test", "preferences.keyitem_add", "preferences.keyitem_remove",
    "preferences.keyitem_restore", "preferences.keymap_restore", "preferences.reset_default_theme",
    "preferences.start_filter", "preferences.studiolight_copy_settings",
    "preferences.studiolight_new", "preferences.studiolight_uninstall",
    // file.* (19)
    "file.cancel", "file.directory_new", "file.edit_directory_path", "file.execute",
    "file.filenum", "file.hidedot", "file.highlight", "file.next", "file.parent",
    "file.previous", "file.refresh", "file.select", "file.select_all", "file.select_bookmark",
    "file.select_walk", "file.smoothscroll", "file.sort_column_ui_context", "file.start_filter",
    "file.view_selected",
    // text.* (10)
    "text.autocomplete", "text.indent_or_autocomplete", "text.open", "text.reload",
    "text.resolve_conflict", "text.save", "text.save_as", "text.scroll", "text.start_find",
    "text.update_shader",
    // asset.* (1), info.* (1), screen.* (3)
    "asset.catalogs_save", "info.select_pick", "screen.area_options",
    "screen.drivers_editor_show", "screen.region_scale",
    // ui.* (21)
    "ui.assign_default_button", "ui.button_string_clear", "ui.copy_as_driver_button",
    "ui.copy_data_path_button", "ui.copy_python_command_button", "ui.list_start_filter",
    "ui.override_add_button", "ui.override_idtemplate_clear", "ui.override_idtemplate_make",
    "ui.override_idtemplate_reset", "ui.override_remove_button", "ui.reloadtranslation",
    "ui.reset_default_button", "ui.unset_property_button", "ui.view_item_delete",
    "ui.view_item_focus", "ui.view_item_navigate", "ui.view_item_rename", "ui.view_item_select",
    "ui.view_scroll", "ui.view_start_filter",
];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExtRepoEntry {
    pub name: String,
    pub remote_url: String,
    pub locked: bool,
    pub refreshed: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Wave151State {
    pub ext_disabled: BTreeSet<String>,
    pub ext_marked: BTreeSet<String>,
    pub ext_obsolete: BTreeSet<String>,
    pub ext_shown: BTreeSet<String>,
    pub ext_active_pkg: Option<String>,
    pub ext_active_theme: Option<String>,
    pub ext_repos: BTreeMap<String, ExtRepoEntry>,
    pub ext_active_repo: Option<String>,
    pub ext_status: Vec<String>,
    pub ext_tags: Vec<String>,
    pub allow_online: bool,
    pub pref_section: String,
    pub pref_filter: String,
    pub expanded_addons: BTreeSet<String>,
    pub addon_refreshes: usize,
    pub autoexec_paths: Vec<String>,
    pub copied_prev_count: usize,
    pub active_keyconfig: String,
    pub keyconfigs: BTreeMap<String, Vec<String>>,
    pub studio_lights: BTreeSet<String>,
    pub file_dir: String,
    pub file_entries: Vec<String>,
    pub file_selected: BTreeSet<String>,
    pub file_active: Option<String>,
    pub file_history_back: Vec<String>,
    pub file_history_fwd: Vec<String>,
    pub file_hide_dot: bool,
    pub file_filter: String,
    pub file_sort: String,
    pub file_scroll: i64,
    pub file_num: i64,
    pub file_dialog_open: bool,
    pub text_filepath: Option<String>,
    pub text_scroll_line: usize,
    pub shader_reloads: usize,
    pub area_options_open: bool,
    pub region_scale: f32,
    pub ui_defaults: BTreeMap<String, Value>,
    pub ui_props: BTreeMap<String, Value>,
    pub ui_button_text: String,
    pub ui_clipboard: Option<String>,
    pub ui_list_filter: String,
    pub ui_view_filter: String,
    pub ui_overrides: BTreeSet<String>,
    pub ui_view_items: Vec<String>,
    pub ui_active_item: Option<String>,
    pub ui_view_scroll: i64,
    pub translation_reloads: usize,
    #[serde(skip)]
    pub w2_drop_history: crate::ops_codex_w2_drop::DropHistory,
}

impl Default for Wave151State {
    fn default() -> Self {
        let mut keyconfigs = BTreeMap::new();
        keyconfigs.insert("Blender".into(), Vec::new());
        Self {
            ext_disabled: BTreeSet::new(),
            ext_marked: BTreeSet::new(),
            ext_obsolete: BTreeSet::new(),
            ext_shown: BTreeSet::new(),
            ext_active_pkg: None,
            ext_active_theme: None,
            ext_repos: BTreeMap::new(),
            ext_active_repo: None,
            ext_status: Vec::new(),
            ext_tags: Vec::new(),
            allow_online: false,
            pref_section: "INTERFACE".into(),
            pref_filter: String::new(),
            expanded_addons: BTreeSet::new(),
            addon_refreshes: 0,
            autoexec_paths: Vec::new(),
            copied_prev_count: 0,
            active_keyconfig: "Blender".into(),
            keyconfigs,
            studio_lights: BTreeSet::new(),
            file_dir: ".".into(),
            file_entries: Vec::new(),
            file_selected: BTreeSet::new(),
            file_active: None,
            file_history_back: Vec::new(),
            file_history_fwd: Vec::new(),
            file_hide_dot: true,
            file_filter: String::new(),
            file_sort: "NAME".into(),
            file_scroll: 0,
            file_num: 1,
            file_dialog_open: false,
            text_filepath: None,
            text_scroll_line: 0,
            shader_reloads: 0,
            area_options_open: false,
            region_scale: 1.0,
            ui_defaults: BTreeMap::new(),
            ui_props: BTreeMap::new(),
            ui_button_text: String::new(),
            ui_clipboard: None,
            ui_list_filter: String::new(),
            ui_view_filter: String::new(),
            ui_overrides: BTreeSet::new(),
            ui_view_items: Vec::new(),
            ui_active_item: None,
            ui_view_scroll: 0,
            translation_reloads: 0,
            w2_drop_history: Default::default(),
        }
    }
}

pub fn supports_operator(idname: &str) -> bool {
    WAVE151_OPERATORS.contains(&idname)
}

/// Strictly confine relative file paths to `repo_root`, blocking absolute escapes and `..`.
pub fn resolve_workspace_path(repo_root: &Path, rel: &str) -> Result<PathBuf, AetherError> {
    let p = Path::new(rel);
    if p.is_absolute() {
        return Err(AetherError::InvalidInput(format!("Absolute path blocked outside workspace: {rel}")));
    }
    for c in p.components() {
        if matches!(c, Component::ParentDir | Component::Prefix(_) | Component::RootDir) {
            return Err(AetherError::InvalidInput(format!("Path traversal blocked outside workspace: {rel}")));
        }
    }
    Ok(repo_root.join(p))
}

pub fn execute(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    if idname.starts_with("extensions.") || idname.starts_with("preferences.") {
        crate::ops_wave151_prefs_ext::execute_prefs_ext(engine, idname, params)
    } else {
        crate::ops_wave151_file_ui::execute_file_ui(engine, idname, params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn wave151_prefs_ext_file_text_ui_work_and_block_traversal() {
        let mut eng = AetherEngine::new(".");
        execute(&mut eng, "preferences.extension_repo_add", &json!({ "name": "local_repo" })).unwrap();
        execute(&mut eng, "extensions.repo_lock_all", &json!({})).unwrap();
        assert!(eng.w151.ext_repos["local_repo"].locked);
        execute(&mut eng, "extensions.repo_unlock", &json!({ "name": "local_repo" })).unwrap();
        assert!(!eng.w151.ext_repos["local_repo"].locked);
        execute(&mut eng, "extensions.package_mark_set", &json!({ "pkg_id": "demo_ext" })).unwrap();
        execute(&mut eng, "extensions.package_uninstall_marked", &json!({})).unwrap();
        assert!(eng.w151.ext_marked.is_empty());

        execute(&mut eng, "preferences.keyitem_add", &json!({ "idname": "mesh.bevel" })).unwrap();
        execute(&mut eng, "preferences.keyitem_add", &json!({ "idname": "mesh.bevel" })).unwrap();
        let test = execute(&mut eng, "preferences.keyconfig_test", &json!({})).unwrap();
        assert_eq!(test["conflicts"], json!(["mesh.bevel"]));
        assert!(execute(&mut eng, "preferences.keyconfig_export", &json!({ "filepath": "../escape.json" })).is_err());

        execute(&mut eng, "file.edit_directory_path", &json!({ "directory": "src" })).unwrap();
        assert!(!eng.w151.file_entries.is_empty());
        assert!(execute(&mut eng, "file.edit_directory_path", &json!({ "directory": "../../windows" })).is_err());

        execute(&mut eng, "ui.assign_default_button", &json!({ "data_path": "scene.fps", "value": 24 })).unwrap();
        let r = execute(&mut eng, "ui.reset_default_button", &json!({ "data_path": "scene.fps" })).unwrap();
        assert_eq!(r["value"], 24);
        execute(&mut eng, "ui.view_item_select", &json!({ "name": "AssetA" })).unwrap();
        execute(&mut eng, "ui.view_item_rename", &json!({ "name": "AssetB" })).unwrap();
        assert_eq!(eng.w151.ui_view_items, vec!["AssetB"]);
        assert!(execute(&mut eng, "text.open", &json!({ "filepath": "../secret.txt" })).is_err());
        let ac = execute(&mut eng, "text.autocomplete", &json!({ "prefix": "mesh.bev" })).unwrap();
        assert!(ac["matches"].is_array());
    }
}
