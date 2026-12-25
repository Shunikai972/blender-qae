//! Pure-Rust GNU Gettext `.mo` binary catalog loader (`source/blender/blentranslation`).
use crate::AetherError;
use std::collections::BTreeMap;
use crate::plural::PluralRule;

#[derive(Debug, Clone, Default)]
pub struct MoCatalog {
    pub messages: BTreeMap<String, String>,
}

impl MoCatalog {
    /// Parse a little-endian (`0x950412de`) or big-endian (`0xde120495`) GNU `.mo` file.
    pub fn parse(bytes: &[u8]) -> Result<Self, AetherError> {
        let bad = || AetherError::ParseError("Invalid GNU .mo catalog".into());
        if bytes.len() < 28 {
            return Err(bad());
        }
        let magic = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
        let le = match magic {
            0x9504_12de => true,
            0xde12_0495 => false,
            _ => return Err(bad()),
        };
        let ru32 = |off: usize| -> Result<usize, AetherError> {
            let s: [u8; 4] = bytes.get(off..off + 4).ok_or_else(bad)?.try_into().unwrap();
            Ok((if le { u32::from_le_bytes(s) } else { u32::from_be_bytes(s) }) as usize)
        };
        if ru32(4)? >> 16 != 0 {return Err(bad())}
        let n = ru32(8)?;
        let orig_tbl = ru32(12)?;
        let trans_tbl = ru32(16)?;
        if n > 200_000 {
            return Err(bad());
        }
        let mut messages = BTreeMap::new();
        for i in 0..n {
            let ol = ru32(orig_tbl + i * 8)?;
            let oo = ru32(orig_tbl + i * 8 + 4)?;
            let tl = ru32(trans_tbl + i * 8)?;
            let to = ru32(trans_tbl + i * 8 + 4)?;
            let os = bytes.get(oo..oo.checked_add(ol).ok_or_else(bad)?).ok_or_else(bad)?;
            let ts = bytes.get(to..to.checked_add(tl).ok_or_else(bad)?).ok_or_else(bad)?;
            let k = std::str::from_utf8(os).map_err(|_| bad())?;
            let v = std::str::from_utf8(ts).map_err(|_| bad())?;
            if bytes.get(oo+ol)!=Some(&0)||bytes.get(to+tl)!=Some(&0){return Err(bad())}
            if messages.insert(k.to_owned(), v.to_owned()).is_some(){return Err(bad())}
        }
        Ok(Self { messages })
    }

    pub fn translate<'a>(&'a self, msgid: &'a str) -> &'a str {
        self.messages.get(msgid).map(String::as_str).unwrap_or(msgid)
    }

    /// GNU plural selection using the catalog's own Plural-Forms header.
    /// No executable interpolation or host scripting is involved.
    pub fn translate_plural<'a>(&'a self, context:Option<&str>,singular:&'a str,plural:&'a str,n:u64)->Result<&'a str,AetherError>{
        let key = match context {
            Some(ctx)=>format!("{ctx}\x04{singular}\0{plural}"),
            None=>format!("{singular}\0{plural}"),
        };
        let Some(messages)=self.messages.get(&key) else {return Ok(if n==1{singular}else{plural})};
        let header=self.messages.get("").map(String::as_str).unwrap_or("");
        let rule=PluralRule::from_header(header)?;
        let index=rule.index(n)?;
        messages.split('\0').nth(index).ok_or_else(||AetherError::ParseError("Missing .mo plural translation".into()))
    }
    pub fn translate_ctx<'a>(&'a self, ctx: &str, msgid: &'a str) -> &'a str {
        let key = format!("{ctx}\x04{msgid}");
        self.messages
            .get(&key)
            .or_else(|| self.messages.get(msgid))
            .map(String::as_str)
            .unwrap_or(msgid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_mo(pairs: &[(&str, &str)]) -> Vec<u8> {
        let n = pairs.len() as u32;
        let orig_tbl = 28u32;
        let trans_tbl = orig_tbl + n * 8;
        let mut data_off = trans_tbl + n * 8;
        let mut buf = vec![0u8; data_off as usize];
        buf[0..4].copy_from_slice(&0x9504_12deu32.to_le_bytes());
        buf[8..12].copy_from_slice(&n.to_le_bytes());
        buf[12..16].copy_from_slice(&orig_tbl.to_le_bytes());
        buf[16..20].copy_from_slice(&trans_tbl.to_le_bytes());
        for (i, &(k, v)) in pairs.iter().enumerate() {
            let ko = data_off;
            buf.extend_from_slice(k.as_bytes());
            buf.push(0);
            data_off += k.len() as u32 + 1;
            let vo = data_off;
            buf.extend_from_slice(v.as_bytes());
            buf.push(0);
            data_off += v.len() as u32 + 1;
            let ot = (orig_tbl as usize) + i * 8;
            buf[ot..ot + 4].copy_from_slice(&(k.len() as u32).to_le_bytes());
            buf[ot + 4..ot + 8].copy_from_slice(&ko.to_le_bytes());
            let tt = (trans_tbl as usize) + i * 8;
            buf[tt..tt + 4].copy_from_slice(&(v.len() as u32).to_le_bytes());
            buf[tt + 4..tt + 8].copy_from_slice(&vo.to_le_bytes());
        }
        buf
    }

    #[test]
    fn mo_catalog_lookup_and_context() {
        let mo = build_mo(&[("Cube", "Cube_FR"), ("UI\x04Add", "Ajouter")]);
        let cat = MoCatalog::parse(&mo).unwrap();
        assert_eq!(cat.translate("Cube"), "Cube_FR");
        assert_eq!(cat.translate("Missing"), "Missing");
        assert_eq!(cat.translate_ctx("UI", "Add"), "Ajouter");
        assert!(MoCatalog::parse(b"bad").is_err());
    }
}
