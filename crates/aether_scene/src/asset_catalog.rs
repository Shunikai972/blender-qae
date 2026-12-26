//! Blender `blender_assets.cats.txt` catalog index parser and writer (`source/blender/asset_system`).
use aether_core::AetherError;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetCatalogEntry {
    pub uuid: String,
    pub path: String,
    pub simple_name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AssetCatalog {
    pub version: u32,
    pub entries: BTreeMap<String, AssetCatalogEntry>,
}

impl AssetCatalog {
    pub fn new() -> Self {
        Self { version: 1, entries: BTreeMap::new() }
    }

    /// Strict validation mode for imported catalogs.
    pub fn parse(text: &str) -> Result<Self, AetherError> {
        let (cat,errors)=Self::parse_with_diagnostics(text)?;
        if let Some(first)=errors.first(){return Err(AetherError::ParseError(first.clone()))}
        Ok(cat)
    }
    /// Blender-compatible valid-record recovery after a mandatory VERSION 1 line.
    /// Bad rows are reported, never silently promoted to assets.
    pub fn parse_with_diagnostics(text:&str)->Result<(Self,Vec<String>),AetherError>{
        let mut cat=Self::new();
        let mut errors=Vec::new();
        let mut has_version=false;
        for (i,line) in text.lines().enumerate(){
            let t=line.trim();
            if t.is_empty()||t.starts_with('#'){continue}
            if !has_version{
                if t!="VERSION 1"{return Err(AetherError::ParseError("CDF first record must be VERSION 1".into()))}
                has_version=true;continue;
            }
            let mut parts=t.splitn(3,':');
            let id=parts.next().unwrap().trim().to_ascii_lowercase();
            let path=normalize_path(parts.next().unwrap_or_default());
            let name=parts.next().unwrap_or_default().trim().to_string();
            if !valid_uuid(&id)||path.is_empty()||path.contains('\0')||name.contains('\0')||cat.entries.contains_key(&id){
                errors.push(format!("Invalid or duplicate catalog row {}",i+1));continue;
            }
            cat.entries.insert(id.clone(),AssetCatalogEntry{uuid:id,path,simple_name:name});
        }
        if !has_version{return Err(AetherError::ParseError("Missing CDF VERSION 1".into()))}
        Ok((cat,errors))
    }
    /// Rename/move a complete catalog subtree, preserving every UUID. Prevent moves
    /// into itself; explicit collision allowance lets separate catalogs share a path.
    pub fn move_subtree(&mut self,old:&str,new:&str,allow_collision:bool)->Result<usize,AetherError>{
        let (old,new)=(normalize_path(old),normalize_path(new));
        if old.is_empty()||new.is_empty()||new==old||new.starts_with(&format!("{old}/")){
            return Err(AetherError::InvalidInput("Invalid catalog subtree move".into()))
        }
        let targets:BTreeMap<_,_>=self.entries.iter().filter_map(|(id,e)|{
            if e.path==old||e.path.starts_with(&format!("{old}/")){
                Some((id.clone(),format!("{new}{}",&e.path[old.len()..])))
            }else{None}
        }).collect();
        if targets.is_empty(){return Err(AetherError::NotFound(old))}
        if !allow_collision && self.entries.iter().any(|(id,e)|!targets.contains_key(id)&&targets.values().any(|p|p==&e.path)){
            return Err(AetherError::InvalidInput("Catalog move collision".into()))
        }
        for (id,new_path) in &targets{
            let e=self.entries.get_mut(id).unwrap();
            e.path=new_path.clone();
            e.simple_name=e.path.replace('/',"-");
        }
        Ok(targets.len())
    }
    pub fn remove_subtree(&mut self,path:&str)->Result<usize,AetherError>{
        let path=normalize_path(path);
        if path.is_empty(){return Err(AetherError::InvalidInput("Empty catalog removal".into()))}
        let before=self.entries.len();
        self.entries.retain(|_,e|e.path!=path&&!e.path.starts_with(&format!("{path}/")));
        Ok(before-self.entries.len())
    }
    pub fn serialize(&self) -> String {
        let mut out = format!("# This is an Asset Catalog Definition file for AETHER.\nVERSION {}\n\n", self.version);
        let mut ordered:Vec<_>=self.entries.values().collect();
        ordered.sort_by(|a,b| a.path.cmp(&b.path).then(a.uuid.cmp(&b.uuid)));
        for e in ordered {
            out.push_str(&format!("{}:{}:{}\n", e.uuid, e.path, e.simple_name));
        }
        out
    }

    pub fn find_by_prefix<'a>(&'a self, prefix: &str) -> Vec<&'a AssetCatalogEntry> {
        let prefix=normalize_path(prefix);
        self.entries.values().filter(|e| prefix.is_empty() || e.path == prefix || e.path.starts_with(&format!("{prefix}/"))).collect()
    }
}

/// Outcome and explicit conflict/deletion diagnostics from `AssetCatalogService::reload_from_text`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogReloadReport {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub updated: Vec<String>,
    pub preserved_unsaved: Vec<String>,
    pub suppressed_deleted: Vec<String>,
    pub conflicts: Vec<String>,
    pub diagnostics: Vec<String>,
}

/// Stateful catalog service preserving Blender's first-loaded preference for
/// duplicate paths, unsaved in-memory edits, and deletion tombstones across reload.
/// Kept additive to the legacy AssetCatalog schema and API.
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct AssetCatalogService {
    pub catalog:AssetCatalog,
    first_loaded:std::collections::BTreeSet<String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    unsaved:std::collections::BTreeSet<String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    deleted:std::collections::BTreeSet<String>,
}
impl AssetCatalogService {
    pub fn parse(text:&str)->Result<(Self,Vec<String>),AetherError>{
        let (catalog,diagnostics)=AssetCatalog::parse_with_diagnostics(text)?;
        let mut paths=std::collections::BTreeSet::new();
        let mut first_loaded=std::collections::BTreeSet::new();
        for line in text.lines(){
            let Some((id,rest))=line.split_once(':') else{continue};
            let id=id.trim().to_ascii_lowercase();
            if let Some(e)=catalog.entries.get(&id){
                if normalize_path(rest.split(':').next().unwrap_or_default())==e.path && paths.insert(e.path.clone()){first_loaded.insert(id);}
            }
        }
        Ok((Self{catalog,first_loaded,unsaved:Default::default(),deleted:Default::default()},diagnostics))
    }
    pub fn find_by_path(&self,path:&str)->Option<&AssetCatalogEntry>{
        self.catalog.entries.values().filter(|e|e.path==path)
            .min_by(|a,b| self.order(a,b))
    }
    fn order(&self,a:&AssetCatalogEntry,b:&AssetCatalogEntry)->std::cmp::Ordering{
        a.path.cmp(&b.path).then_with(||self.first_loaded.contains(&b.uuid).cmp(&self.first_loaded.contains(&a.uuid)))
            .then(a.uuid.cmp(&b.uuid))
    }
    pub fn has_unsaved_changes(&self, uuid: &str) -> bool {
        self.unsaved.contains(&uuid.to_ascii_lowercase())
    }
    pub fn deleted_catalog_ids(&self) -> &std::collections::BTreeSet<String> {
        &self.deleted
    }
    pub fn tag_has_unsaved_changes(&mut self, uuid: &str) -> Result<(), AetherError> {
        let id = uuid.to_ascii_lowercase();
        if !self.catalog.entries.contains_key(&id) {
            return Err(AetherError::NotFound(id));
        }
        self.unsaved.insert(id);
        Ok(())
    }
    pub fn update_catalog_path(&mut self, uuid: &str, new_path: &str) -> Result<(), AetherError> {
        let id = uuid.to_ascii_lowercase();
        let path = normalize_path(new_path);
        if path.is_empty() || path.contains('\0') {
            return Err(AetherError::InvalidInput("Empty or invalid catalog path".into()));
        }
        let e = self.catalog.entries.get_mut(&id).ok_or_else(|| AetherError::NotFound(id.clone()))?;
        e.path = path;
        self.unsaved.insert(id);
        Ok(())
    }
    pub fn delete_catalog_by_id_soft(&mut self, uuid: &str) -> Result<(), AetherError> {
        let id = uuid.to_ascii_lowercase();
        let target = self.catalog.entries.get(&id).ok_or_else(|| AetherError::NotFound(id.clone()))?.path.clone();
        self.remove_subtree(&target)?;
        Ok(())
    }
    pub fn create(&mut self,uuid:&str,path:&str)->Result<(),AetherError>{
        let id=uuid.to_ascii_lowercase();
        let path=normalize_path(path);
        if !valid_uuid(&id)||path.is_empty()||path.contains('\0')||self.catalog.entries.contains_key(&id){
            return Err(AetherError::InvalidInput("Invalid/duplicate catalog identity".into()))
        }
        let name=path.replace('/',"-");
        self.catalog.entries.insert(id.clone(),AssetCatalogEntry{uuid:id.clone(),path,simple_name:name});
        self.deleted.remove(&id);
        self.unsaved.insert(id);
        Ok(())
    }
    pub fn move_subtree(&mut self,old:&str,new:&str,allow_collision:bool)->Result<usize,AetherError>{
        let norm_old=normalize_path(old);
        let moved_ids:Vec<String>=self.catalog.entries.iter()
            .filter(|(_,e)|e.path==norm_old||e.path.starts_with(&format!("{norm_old}/")))
            .map(|(id,_)|id.clone()).collect();
        let count=self.catalog.move_subtree(old,new,allow_collision)?;
        for id in moved_ids { self.unsaved.insert(id); }
        Ok(count)
    }
    pub fn remove_subtree(&mut self,path:&str)->Result<usize,AetherError>{
        let norm=normalize_path(path);
        let removed_ids:Vec<String>=self.catalog.entries.iter()
            .filter(|(_,e)|e.path==norm||e.path.starts_with(&format!("{norm}/")))
            .map(|(id,_)|id.clone()).collect();
        let count=self.catalog.remove_subtree(path)?;
        for id in removed_ids {
            self.unsaved.remove(&id);
            self.deleted.insert(id);
        }
        self.first_loaded.retain(|id|self.catalog.entries.contains_key(id));
        Ok(count)
    }
    /// Merge an updated on-disk CDF into memory following Blender's `asset_catalog_test.cc`
    /// reload contract: deleted tombstones stay suppressed, unsaved in-memory edits win
    /// with explicit conflict diagnostics, clean entries reflect disk, removed-on-disk clean
    /// entries are pruned, and first-loaded path winners are preserved.
    pub fn reload_from_text(&mut self, text: &str) -> Result<CatalogReloadReport, AetherError> {
        let (disk, diagnostics) = AssetCatalog::parse_with_diagnostics(text)?;
        let mut report = CatalogReloadReport { diagnostics, ..Default::default() };
        let existing_clean_removed: Vec<String> = self.catalog.entries.keys()
            .filter(|id| !disk.entries.contains_key(*id) && !self.unsaved.contains(*id))
            .cloned().collect();
        let unsaved_removed_on_disk: Vec<String> = self.catalog.entries.keys()
            .filter(|id| !disk.entries.contains_key(*id) && self.unsaved.contains(*id))
            .cloned().collect();
        for id in existing_clean_removed {
            self.catalog.entries.remove(&id);
            self.first_loaded.remove(&id);
            report.removed.push(id);
        }
        for id in unsaved_removed_on_disk {
            report.preserved_unsaved.push(id);
        }
        for (id, entry) in disk.entries {
            if self.deleted.contains(&id) {
                report.suppressed_deleted.push(id);
                continue;
            }
            if self.unsaved.contains(&id) {
                if let Some(local) = self.catalog.entries.get(&id) {
                    if local != &entry {
                        report.conflicts.push(format!(
                            "Unsaved edit preserved for {id}: local='{}' ({}) vs disk='{}' ({})",
                            local.path, local.simple_name, entry.path, entry.simple_name
                        ));
                    }
                }
                report.preserved_unsaved.push(id);
                continue;
            }
            match self.catalog.entries.get(&id) {
                Some(prev) if prev == &entry => {}
                Some(_) => {
                    self.catalog.entries.insert(id.clone(), entry);
                    report.updated.push(id);
                }
                None => {
                    self.catalog.entries.insert(id.clone(), entry);
                    report.added.push(id);
                }
            }
        }
        let mut claimed_paths = std::collections::BTreeSet::new();
        for id in &self.first_loaded {
            if let Some(e) = self.catalog.entries.get(id) {
                claimed_paths.insert(e.path.clone());
            }
        }
        for line in text.lines() {
            let Some((id, _)) = line.split_once(':') else { continue };
            let id = id.trim().to_ascii_lowercase();
            if let Some(e) = self.catalog.entries.get(&id) {
                if claimed_paths.insert(e.path.clone()) {
                    self.first_loaded.insert(id);
                }
            }
        }
        Ok(report)
    }
    /// Clear unsaved edit tags and deletion tombstones after committing to disk.
    pub fn mark_saved(&mut self) {
        self.unsaved.clear();
        self.deleted.clear();
    }
    pub fn serialize(&self)->String{
        let mut s=format!("# This is an Asset Catalog Definition file for AETHER.\nVERSION {}\n\n",self.catalog.version);
        let mut entries:Vec<_>=self.catalog.entries.values().collect();
        entries.sort_by(|a,b|self.order(a,b));
        for e in entries{s.push_str(&format!("{}:{}:{}\n",e.uuid,e.path,e.simple_name));}
        s
    }
}
/// CDF path normalization from Blender AS_asset_catalog_path.
pub fn normalize_path(path:&str)->String{
    path.split(['/', '\\']).map(|s|s.trim().replace(':',"-")).filter(|s|!s.is_empty()).collect::<Vec<_>>().join("/")
}
fn valid_uuid(id:&str)->bool{
    id.len()==36 && id.bytes().enumerate().all(|(i,b)| match i{8|13|18|23=>b==b'-',_=>b.is_ascii_hexdigit()})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asset_catalog_roundtrip_and_hierarchy() {
        let txt = "# header\nVERSION 1\n11111111-1111-1111-1111-111111111111:Props/Chairs:Chairs\n22222222-2222-2222-2222-222222222222:Materials/Stone:Stone\n";
        let cat = AssetCatalog::parse(txt).unwrap();
        assert_eq!(cat.version, 1);
        assert_eq!(cat.find_by_prefix("Props").len(), 1);
        let back = AssetCatalog::parse(&cat.serialize()).unwrap();
        assert_eq!(back.entries, cat.entries);
        assert!(AssetCatalog::parse("BAD_LINE").is_err());
    }

    #[test]
    fn asset_catalog_reload_overlays_preserve_unsaved_deleted_and_first_loaded() {
        let u_ellie = "11111111-1111-1111-1111-111111111111";
        let u_ruzena = "22222222-2222-2222-2222-222222222222";
        let u_ruzena_child = "33333333-3333-3333-3333-333333333333";
        let u_removed = "44444444-4444-4444-4444-444444444444";
        let u_ws = "55555555-5555-5555-5555-555555555555";
        let u_added = "66666666-6666-6666-6666-666666666666";
        let u_dup_second = "00000000-0000-0000-0000-000000000001";
        let initial = format!(
            "VERSION 1\n{u_ellie}:Poses/Ellie:Ellie\n{u_ruzena}:Poses/Ruzena:Ruzena\n{u_ruzena_child}:Poses/Ruzena/Hand:Hand\n{u_removed}:Poses/Old:Old\n{u_ws}:Poses/WS:WS\n"
        );
        let (mut svc, diag) = AssetCatalogService::parse(&initial).unwrap();
        assert!(diag.is_empty());
        assert_eq!(svc.remove_subtree("Poses/Ruzena").unwrap(), 2);
        svc.update_catalog_path(u_ellie, "character/Ellie/test-value").unwrap();
        assert!(svc.has_unsaved_changes(u_ellie));

        let modified = format!(
            "VERSION 1\n{u_ellie}:Poses/Ellie/disk-edit:DiskEdit\n{u_ruzena}:Poses/Ruzena:Ruzena\n{u_ruzena_child}:Poses/Ruzena/Hand:Hand\n{u_ws}:whitespace from file:NewWS\n{u_added}:Agent/47:Agent47\n{u_dup_second}:whitespace from file:DupSecond\n"
        );
        let report = svc.reload_from_text(&modified).unwrap();
        assert_eq!(report.removed, vec![u_removed.to_string()]);
        assert_eq!(report.added, vec![u_dup_second.to_string(), u_added.to_string()]);
        assert_eq!(report.updated, vec![u_ws.to_string()]);
        assert_eq!(report.preserved_unsaved, vec![u_ellie.to_string()]);
        assert_eq!(report.suppressed_deleted, vec![u_ruzena.to_string(), u_ruzena_child.to_string()]);
        assert_eq!(report.conflicts.len(), 1);
        assert_eq!(svc.catalog.entries[u_ellie].path, "character/Ellie/test-value");
        assert_eq!(svc.catalog.entries[u_ws].path, "whitespace from file");
        assert!(!svc.catalog.entries.contains_key(u_ruzena));
        assert!(!svc.catalog.entries.contains_key(u_removed));
        // Existing entry keeps first-loaded priority over newly added lower-UUID duplicate.
        assert_eq!(svc.find_by_path("whitespace from file").unwrap().uuid, u_ws);
        svc.mark_saved();
        assert!(!svc.has_unsaved_changes(u_ellie));
        assert!(svc.deleted_catalog_ids().is_empty());

        // Malformed CDF versions, NUL bytes, and unsaved entry deleted externally on disk.
        assert!(AssetCatalog::parse("VERSION 2\n").is_err());
        assert!(AssetCatalog::parse("VERSION 0\n").is_err());
        assert!(AssetCatalog::parse("VERSION 1 extra\n").is_err());
        let nul_row = format!("VERSION 1\n{u_ellie}:Props/Bad\0Name:Bad\n");
        let (nul_cat, nul_diags) = AssetCatalog::parse_with_diagnostics(&nul_row).unwrap();
        assert!(nul_cat.entries.is_empty());
        assert_eq!(nul_diags.len(), 1);
        svc.update_catalog_path(u_ellie, "Local/Only").unwrap();
        let empty_disk = "VERSION 1\n";
        let r2 = svc.reload_from_text(empty_disk).unwrap();
        assert!(r2.preserved_unsaved.contains(&u_ellie.to_string()));
        assert_eq!(svc.catalog.entries[u_ellie].path, "Local/Only");
    }
}
