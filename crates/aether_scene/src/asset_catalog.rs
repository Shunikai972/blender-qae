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
            if !valid_uuid(&id)||path.is_empty()||cat.entries.contains_key(&id){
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

/// Stateful catalog service preserving Blender's first-loaded preference for
/// duplicate paths. Kept additive to the legacy AssetCatalog schema and API.
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct AssetCatalogService {
    pub catalog:AssetCatalog,
    first_loaded:std::collections::BTreeSet<String>,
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
        Ok((Self{catalog,first_loaded},diagnostics))
    }
    pub fn find_by_path(&self,path:&str)->Option<&AssetCatalogEntry>{
        self.catalog.entries.values().filter(|e|e.path==path)
            .min_by(|a,b| self.order(a,b))
    }
    fn order(&self,a:&AssetCatalogEntry,b:&AssetCatalogEntry)->std::cmp::Ordering{
        a.path.cmp(&b.path).then_with(||self.first_loaded.contains(&b.uuid).cmp(&self.first_loaded.contains(&a.uuid)))
            .then(a.uuid.cmp(&b.uuid))
    }
    pub fn create(&mut self,uuid:&str,path:&str)->Result<(),AetherError>{
        let id=uuid.to_ascii_lowercase();
        let path=normalize_path(path);
        if !valid_uuid(&id)||path.is_empty()||self.catalog.entries.contains_key(&id){
            return Err(AetherError::InvalidInput("Invalid/duplicate catalog identity".into()))
        }
        let name=path.replace('/',"-");
        self.catalog.entries.insert(id.clone(),AssetCatalogEntry{uuid:id,path,simple_name:name});
        Ok(())
    }
    pub fn move_subtree(&mut self,old:&str,new:&str,allow_collision:bool)->Result<usize,AetherError>{
        self.catalog.move_subtree(old,new,allow_collision)
    }
    pub fn remove_subtree(&mut self,path:&str)->Result<usize,AetherError>{
        let count=self.catalog.remove_subtree(path)?;
        self.first_loaded.retain(|id|self.catalog.entries.contains_key(id));
        Ok(count)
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
}
