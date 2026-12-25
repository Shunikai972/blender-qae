//! Wave 151 local extension registry & preferences/keymap/studiolight operators (`47` real ops).
//! Zero remote network access, zero OS registry/file-association mutations.

use crate::AetherEngine;
use aether_core::AetherError;
use serde_json::{json, Value};
use std::fs;

fn opt_str<'a>(p: &'a Value, k: &str) -> Option<&'a str> {
    p.get(k).and_then(|v| v.as_str())
}

pub fn execute_prefs_ext(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    match idname {
        // extensions.* (23)
        "extensions.package_disable" => {
            let pkg = opt_str(params, "pkg_id").ok_or_else(|| AetherError::InvalidInput("requires 'pkg_id'".into()))?;
            engine.w148.enabled_addons.remove(pkg);
            engine.w151.ext_disabled.insert(pkg.into());
            Ok(json!({ "op": idname, "pkg_id": pkg, "enabled": false, "backend": "rust_native" }))
        }
        "extensions.package_mark_set" => {
            let pkg = opt_str(params, "pkg_id").ok_or_else(|| AetherError::InvalidInput("requires 'pkg_id'".into()))?;
            engine.w151.ext_marked.insert(pkg.into());
            Ok(json!({ "op": idname, "marked": engine.w151.ext_marked.len(), "backend": "rust_native" }))
        }
        "extensions.package_mark_clear" => {
            let pkg = opt_str(params, "pkg_id").ok_or_else(|| AetherError::InvalidInput("requires 'pkg_id'".into()))?;
            engine.w151.ext_marked.remove(pkg);
            Ok(json!({ "op": idname, "marked": engine.w151.ext_marked.len(), "backend": "rust_native" }))
        }
        "extensions.package_mark_set_all" => {
            let all: Vec<String> = engine.w148.enabled_addons.iter().chain(engine.w151.ext_disabled.iter()).cloned().collect();
            for p in all {
                engine.w151.ext_marked.insert(p);
            }
            Ok(json!({ "op": idname, "marked": engine.w151.ext_marked.len(), "backend": "rust_native" }))
        }
        "extensions.package_mark_clear_all" => {
            engine.w151.ext_marked.clear();
            Ok(json!({ "op": idname, "marked": 0, "backend": "rust_native" }))
        }
        "extensions.package_obsolete_marked" => {
            let mut count = 0usize;
            for p in engine.w151.ext_marked.iter().cloned().collect::<Vec<_>>() {
                if engine.w151.ext_obsolete.insert(p) {
                    count += 1;
                }
            }
            Ok(json!({ "op": idname, "obsoleted": count, "total": engine.w151.ext_obsolete.len(), "backend": "rust_native" }))
        }
        "extensions.package_show_set" => {
            let pkg = opt_str(params, "pkg_id").ok_or_else(|| AetherError::InvalidInput("requires 'pkg_id'".into()))?;
            engine.w151.ext_shown.insert(pkg.into());
            Ok(json!({ "op": idname, "shown": engine.w151.ext_shown.len(), "backend": "rust_native" }))
        }
        "extensions.package_show_clear" => {
            let pkg = opt_str(params, "pkg_id").ok_or_else(|| AetherError::InvalidInput("requires 'pkg_id'".into()))?;
            engine.w151.ext_shown.remove(pkg);
            Ok(json!({ "op": idname, "shown": engine.w151.ext_shown.len(), "backend": "rust_native" }))
        }
        "extensions.package_show_settings" => {
            let pkg = opt_str(params, "pkg_id").unwrap_or("");
            if !pkg.is_empty() {
                engine.w151.ext_active_pkg = Some(pkg.into());
            }
            engine.w150.userpref_visible = true;
            Ok(json!({ "op": idname, "pkg_id": engine.w151.ext_active_pkg, "backend": "rust_native" }))
        }
        "extensions.package_theme_enable" => {
            let pkg = opt_str(params, "pkg_id").ok_or_else(|| AetherError::InvalidInput("requires 'pkg_id'".into()))?;
            engine.w151.ext_active_theme = Some(pkg.into());
            Ok(json!({ "op": idname, "theme": engine.w151.ext_active_theme, "backend": "rust_native" }))
        }
        "extensions.package_theme_disable" => {
            let prev = engine.w151.ext_active_theme.take();
            Ok(json!({ "op": idname, "disabled_theme": prev, "backend": "rust_native" }))
        }
        "extensions.package_uninstall" => {
            let pkg = opt_str(params, "pkg_id").ok_or_else(|| AetherError::InvalidInput("requires 'pkg_id'".into()))?;
            let removed = engine.w148.enabled_addons.remove(pkg) | engine.w151.ext_disabled.remove(pkg);
            engine.w151.ext_marked.remove(pkg);
            engine.w151.ext_shown.remove(pkg);
            engine.w151.ext_obsolete.remove(pkg);
            Ok(json!({ "op": idname, "pkg_id": pkg, "removed": removed, "backend": "rust_native" }))
        }
        "extensions.package_uninstall_marked" => {
            let marked: Vec<String> = std::mem::take(&mut engine.w151.ext_marked).into_iter().collect();
            let count = marked.len();
            for pkg in &marked {
                engine.w148.enabled_addons.remove(pkg);
                engine.w151.ext_disabled.remove(pkg);
                engine.w151.ext_shown.remove(pkg);
                engine.w151.ext_obsolete.remove(pkg);
            }
            Ok(json!({ "op": idname, "removed_count": count, "removed": marked, "backend": "rust_native" }))
        }
        "extensions.repo_lock_all" => {
            for r in engine.w151.ext_repos.values_mut() {
                r.locked = true;
            }
            Ok(json!({ "op": idname, "repos": engine.w151.ext_repos.len(), "locked": true, "backend": "rust_native" }))
        }
        "extensions.repo_unlock_all" => {
            for r in engine.w151.ext_repos.values_mut() {
                r.locked = false;
            }
            Ok(json!({ "op": idname, "repos": engine.w151.ext_repos.len(), "locked": false, "backend": "rust_native" }))
        }
        "extensions.repo_unlock" => {
            let name = opt_str(params, "name").or(engine.w151.ext_active_repo.as_deref())
                .ok_or_else(|| AetherError::InvalidInput("requires 'name' or active repo".into()))?
                .to_owned();
            let repo = engine.w151.ext_repos.get_mut(&name)
                .ok_or_else(|| AetherError::NotFound(format!("Extension repo '{name}'")))?;
            repo.locked = false;
            Ok(json!({ "op": idname, "repo": name, "locked": false, "backend": "rust_native" }))
        }
        "extensions.repo_refresh_all" => {
            let mut local_count = 0usize;
            for r in engine.w151.ext_repos.values_mut() {
                r.refreshed += 1;
                local_count += 1;
            }
            Ok(json!({ "op": idname, "refreshed_repos": local_count, "backend": "rust_native" }))
        }
        "extensions.status_clear" => {
            let n = engine.w151.ext_status.len();
            engine.w151.ext_status.clear();
            Ok(json!({ "op": idname, "cleared": n, "backend": "rust_native" }))
        }
        "extensions.status_clear_errors" => {
            let before = engine.w151.ext_status.len();
            engine.w151.ext_status.retain(|s| !s.starts_with("ERROR:"));
            Ok(json!({ "op": idname, "cleared": before - engine.w151.ext_status.len(), "backend": "rust_native" }))
        }
        "extensions.userpref_allow_online" => {
            let allow = params.get("enable").and_then(|v| v.as_bool()).unwrap_or(!engine.w151.allow_online);
            // Policy guard: MCP server still never initiates outbound network requests itself.
            engine.w151.allow_online = allow;
            Ok(json!({ "op": idname, "allow_online_flag": allow, "network_active": false, "backend": "rust_native" }))
        }
        "extensions.userpref_show_for_update" | "extensions.userpref_show_online" => {
            engine.w150.userpref_visible = true;
            engine.w151.pref_section = if idname.ends_with("online") { "SYSTEM".into() } else { "EXTENSIONS".into() };
            Ok(json!({ "op": idname, "section": engine.w151.pref_section, "backend": "rust_native" }))
        }
        "extensions.userpref_tags_set" => {
            if let Some(arr) = params.get("tags").and_then(|v| v.as_array()) {
                engine.w151.ext_tags = arr.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect();
            } else if let Some(tag) = opt_str(params, "tag") {
                engine.w151.ext_tags = vec![tag.into()];
            }
            Ok(json!({ "op": idname, "tags": engine.w151.ext_tags, "backend": "rust_native" }))
        }
        // preferences.* (24)
        "preferences.addon_expand" | "preferences.addon_show" => {
            let m = opt_str(params, "module").ok_or_else(|| AetherError::InvalidInput("requires 'module'".into()))?;
            if idname.ends_with("expand") {
                if !engine.w151.expanded_addons.remove(m) {
                    engine.w151.expanded_addons.insert(m.into());
                }
            } else {
                engine.w151.expanded_addons.insert(m.into());
                engine.w150.userpref_visible = true;
                engine.w151.pref_section = "ADDONS".into();
            }
            Ok(json!({ "op": idname, "module": m, "expanded": engine.w151.expanded_addons.contains(m), "backend": "rust_native" }))
        }
        "preferences.addon_refresh" => {
            engine.w151.addon_refreshes += 1;
            Ok(json!({ "op": idname, "refreshes": engine.w151.addon_refreshes, "enabled_count": engine.w148.enabled_addons.len(), "backend": "rust_native" }))
        }
        "preferences.addon_remove" => {
            let m = opt_str(params, "module").ok_or_else(|| AetherError::InvalidInput("requires 'module'".into()))?;
            let removed = engine.w148.enabled_addons.remove(m) | engine.w151.expanded_addons.remove(m);
            Ok(json!({ "op": idname, "module": m, "removed": removed, "backend": "rust_native" }))
        }
        "preferences.autoexec_path_add" => {
            let d = opt_str(params, "directory").ok_or_else(|| AetherError::InvalidInput("requires 'directory'".into()))?;
            engine.w151.autoexec_paths.push(d.into());
            Ok(json!({ "op": idname, "count": engine.w151.autoexec_paths.len(), "backend": "rust_native" }))
        }
        "preferences.autoexec_path_remove" => {
            let r = if let Some(idx) = params.get("index").and_then(|v| v.as_u64()) {
                let i = idx as usize;
                if i < engine.w151.autoexec_paths.len() { Some(engine.w151.autoexec_paths.remove(i)) } else { None }
            } else {
                engine.w151.autoexec_paths.pop()
            };
            Ok(json!({ "op": idname, "removed": r, "count": engine.w151.autoexec_paths.len(), "backend": "rust_native" }))
        }
        "preferences.start_filter" => {
            engine.w151.pref_filter = opt_str(params, "filter").unwrap_or("").into();
            Ok(json!({ "op": idname, "filter": engine.w151.pref_filter, "backend": "rust_native" }))
        }
        "preferences.clear_filter" => {
            engine.w151.pref_filter.clear();
            Ok(json!({ "op": idname, "filter": "", "backend": "rust_native" }))
        }
        "preferences.copy_prev" => {
            engine.w151.copied_prev_count += 1;
            Ok(json!({ "op": idname, "copied_count": engine.w151.copied_prev_count, "theme": engine.w151.ext_active_theme, "backend": "rust_native" }))
        }
        "preferences.extension_repo_add" => {
            let name = opt_str(params, "name").ok_or_else(|| AetherError::InvalidInput("requires 'name'".into()))?;
            let remote = opt_str(params, "remote_url").unwrap_or("").to_owned();
            engine.w151.ext_repos.insert(name.into(), crate::ops_wave151::ExtRepoEntry {
                name: name.into(), remote_url: remote, locked: false, refreshed: 0,
            });
            engine.w151.ext_active_repo = Some(name.into());
            Ok(json!({ "op": idname, "repo": name, "count": engine.w151.ext_repos.len(), "backend": "rust_native" }))
        }
        "preferences.extension_repo_remove" => {
            let name = opt_str(params, "name").or(engine.w151.ext_active_repo.as_deref())
                .ok_or_else(|| AetherError::InvalidInput("requires 'name'".into()))?
                .to_owned();
            let removed = engine.w151.ext_repos.remove(&name).is_some();
            if engine.w151.ext_active_repo.as_deref() == Some(name.as_str()) {
                engine.w151.ext_active_repo = engine.w151.ext_repos.keys().next().cloned();
            }
            Ok(json!({ "op": idname, "repo": name, "removed": removed, "backend": "rust_native" }))
        }
        "preferences.keyconfig_activate" => {
            let name = opt_str(params, "name").ok_or_else(|| AetherError::InvalidInput("requires 'name'".into()))?;
            engine.w151.active_keyconfig = name.into();
            engine.w151.keyconfigs.entry(name.into()).or_default();
            Ok(json!({ "op": idname, "active_keyconfig": engine.w151.active_keyconfig, "backend": "rust_native" }))
        }
        "preferences.keyconfig_remove" => {
            let name = opt_str(params, "name").ok_or_else(|| AetherError::InvalidInput("requires 'name'".into()))?;
            if name == "Blender" {
                return Err(AetherError::InvalidInput("Cannot remove default keyconfig 'Blender'".into()));
            }
            let removed = engine.w151.keyconfigs.remove(name).is_some();
            if engine.w151.active_keyconfig == name {
                engine.w151.active_keyconfig = "Blender".into();
            }
            Ok(json!({ "op": idname, "removed": removed, "active_keyconfig": engine.w151.active_keyconfig, "backend": "rust_native" }))
        }
        "preferences.keyconfig_export" => {
            let rel = opt_str(params, "filepath").ok_or_else(|| AetherError::InvalidInput("requires 'filepath'".into()))?;
            let path = crate::ops_wave151::resolve_workspace_path(&engine.repo_root, rel)?;
            let kc = engine.w151.active_keyconfig.clone();
            let items = engine.w151.keyconfigs.get(&kc).cloned().unwrap_or_default();
            let data = serde_json::to_string_pretty(&json!({ "keyconfig": kc, "items": items }))
                .map_err(|e| AetherError::InvalidInput(e.to_string()))?;
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|e| AetherError::IoError(e.to_string()))?;
            }
            fs::write(&path, data).map_err(|e| AetherError::IoError(e.to_string()))?;
            Ok(json!({ "op": idname, "filepath": rel, "items": items.len(), "backend": "rust_native" }))
        }
        "preferences.keyconfig_import" => {
            let rel = opt_str(params, "filepath").ok_or_else(|| AetherError::InvalidInput("requires 'filepath'".into()))?;
            let path = crate::ops_wave151::resolve_workspace_path(&engine.repo_root, rel)?;
            let raw = fs::read_to_string(&path).map_err(|e| AetherError::IoError(e.to_string()))?;
            let v: Value = serde_json::from_str(&raw).map_err(|e| AetherError::ParseError(e.to_string()))?;
            let kc = v.get("keyconfig").and_then(|x| x.as_str()).unwrap_or("Imported").to_owned();
            let items: Vec<String> = v.get("items").and_then(|x| x.as_array())
                .map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_owned)).collect())
                .unwrap_or_default();
            let count = items.len();
            engine.w151.keyconfigs.insert(kc.clone(), items);
            engine.w151.active_keyconfig = kc.clone();
            Ok(json!({ "op": idname, "keyconfig": kc, "items": count, "backend": "rust_native" }))
        }
        "preferences.keyconfig_test" => {
            let items = engine.w151.keyconfigs.get(&engine.w151.active_keyconfig).cloned().unwrap_or_default();
            let mut seen = std::collections::BTreeSet::new();
            let mut conflicts = Vec::new();
            for item in &items {
                if !seen.insert(item.clone()) {
                    conflicts.push(item.clone());
                }
            }
            Ok(json!({ "op": idname, "conflicts": conflicts, "count": items.len(), "backend": "rust_native" }))
        }
        "preferences.keyitem_add" => {
            let id = opt_str(params, "idname").ok_or_else(|| AetherError::InvalidInput("requires 'idname'".into()))?;
            let kc = engine.w151.active_keyconfig.clone();
            let list = engine.w151.keyconfigs.entry(kc).or_default();
            list.push(id.into());
            Ok(json!({ "op": idname, "items": list.len(), "backend": "rust_native" }))
        }
        "preferences.keyitem_remove" => {
            let kc = engine.w151.active_keyconfig.clone();
            let removed = if let Some(id) = opt_str(params, "idname") {
                if let Some(list) = engine.w151.keyconfigs.get_mut(&kc) {
                    let before = list.len();
                    list.retain(|x| x != id);
                    before - list.len()
                } else { 0 }
            } else {
                usize::from(engine.w151.keyconfigs.get_mut(&kc).and_then(|l| l.pop()).is_some())
            };
            Ok(json!({ "op": idname, "removed": removed, "backend": "rust_native" }))
        }
        "preferences.keyitem_restore" | "preferences.keymap_restore" => {
            let kc = engine.w151.active_keyconfig.clone();
            engine.w151.keyconfigs.insert(kc.clone(), Vec::new());
            Ok(json!({ "op": idname, "keyconfig": kc, "restored": true, "backend": "rust_native" }))
        }
        "preferences.reset_default_theme" => {
            engine.w151.ext_active_theme = Some("Blender Dark".into());
            Ok(json!({ "op": idname, "theme": "Blender Dark", "backend": "rust_native" }))
        }
        "preferences.studiolight_new" => {
            let name = opt_str(params, "name").ok_or_else(|| AetherError::InvalidInput("requires 'name'".into()))?;
            engine.w151.studio_lights.insert(name.into());
            Ok(json!({ "op": idname, "name": name, "count": engine.w151.studio_lights.len(), "backend": "rust_native" }))
        }
        "preferences.studiolight_copy_settings" => {
            let name = opt_str(params, "name").unwrap_or("Default");
            engine.w151.studio_lights.insert(name.into());
            engine.w151.ui_clipboard = Some(format!("studiolight:{name}"));
            Ok(json!({ "op": idname, "copied": name, "backend": "rust_native" }))
        }
        "preferences.studiolight_uninstall" => {
            let name = opt_str(params, "name").ok_or_else(|| AetherError::InvalidInput("requires 'name'".into()))?;
            let removed = engine.w151.studio_lights.remove(name);
            Ok(json!({ "op": idname, "name": name, "removed": removed, "backend": "rust_native" }))
        }
        _ => Err(AetherError::InvalidInput(format!("No headless implementation: {idname}"))),
    }
}
