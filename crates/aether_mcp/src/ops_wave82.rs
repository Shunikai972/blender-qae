//! Session-local text blocks. No system clipboard, filesystem, evaluation or editor context.
use aether_core::AetherError;
use serde_json::{json, Value};

pub const WAVE82_OPERATORS: &[&str] = &[
    "text.new",
    "text.move",
    "text.move_select",
    "text.copy",
    "text.cut",
    "text.paste",
    "text.overwrite_toggle",
    "text.find",
    "text.find_set_selected",
    "text.replace_set_selected",
    "text.replace",
    "text.select_word",
    "text.line_break",
    "text.move_lines",
    "text.indent",
    "text.convert_whitespace",
    "text.unindent",
    "text.comment_toggle",
    "text.insert",
    "text.jump",
    "text.select_all",
    "text.select_line",
    "text.duplicate_line",
    "text.delete",
];

pub fn supports_operator(id: &str) -> bool {
    WAVE82_OPERATORS.contains(&id)
}

#[derive(Default)]
struct Buffer {
    text: String,
    // Both endpoints are byte offsets on UTF-8 boundaries. The selection is half-open.
    start: usize,
    end: usize,
    reverse: bool,
    overwrite: bool,
    find: String,
    replace: String,
}

#[derive(Default)]
pub(crate) struct TextBuffers {
    blocks: Vec<Buffer>,
    clipboard: Option<String>,
}

impl TextBuffers {
    pub(crate) fn active_content(&self) -> Option<String> {
        self.blocks.last().map(|b| b.text.clone())
    }

    pub(crate) fn load_text(&mut self, text: String) -> Result<usize, AetherError> {
        if self.blocks.len() >= 32 {
            return Err(AetherError::InvalidInput("Text buffer limit reached".into()));
        }
        if text.len() > 1024 * 1024 {
            return Err(AetherError::InvalidInput("Text exceeds 1 MiB buffer limit".into()));
        }
        let len = text.len();
        self.blocks.push(Buffer { text, ..Buffer::default() });
        Ok(len)
    }

    pub(crate) fn replace_active(&mut self, text: String) -> Result<usize, AetherError> {
        if text.len() > 1024 * 1024 {
            return Err(AetherError::InvalidInput("Text exceeds 1 MiB buffer limit".into()));
        }
        let len = text.len();
        if let Some(b) = self.blocks.last_mut() {
            b.text = text;
            b.start = b.start.min(len);
            b.end = b.end.min(len);
        } else {
            self.blocks.push(Buffer { text, ..Buffer::default() });
        }
        Ok(len)
    }

    pub(crate) fn set_active_find(&mut self, needle: String) {
        if let Some(b) = self.blocks.last_mut() {
            b.find = needle;
        }
    }

    pub(crate) fn insert_active(&mut self, s: &str) -> Result<usize, AetherError> {
        let b = self.blocks.last_mut()
            .ok_or_else(|| AetherError::InvalidInput("No active text buffer".into()))?;
        if b.text.len() + s.len() > 1024 * 1024 {
            return Err(AetherError::InvalidInput("Text exceeds 1 MiB buffer limit".into()));
        }
        let pos = b.end.min(b.text.len());
        b.text.insert_str(pos, s);
        b.start = pos + s.len();
        b.end = b.start;
        Ok(b.text.len())
    }

    pub(crate) fn execute(&mut self, id: &str, p: &Value) -> Result<Value, AetherError> {
        let invalid = || AetherError::InvalidInput(format!("Invalid parameters or buffer limit for {id}"));
        const LIMIT: usize = 1024 * 1024;
        if id == "text.new" {
            if self.blocks.len() >= 32 {
                return Err(invalid());
            }
            self.blocks.push(Buffer::default());
        }
        let index = match p.get("buffer") {
            Some(v) if id != "text.new" => v.as_u64().ok_or_else(invalid)? as usize,
            _ => self.blocks.len().checked_sub(1).ok_or_else(invalid)?,
        };
        let b = self.blocks.get_mut(index).ok_or_else(invalid)?;
        let lo = b.text[..b.start].rfind('\n').map_or(0, |i| i + 1);
        let hi = b.text[b.start..].find('\n').map_or(b.text.len(), |i| b.start + i);
        let cursor = if b.reverse { b.start } else { b.end };
        let anchor = if b.reverse { b.end } else { b.start };
        match id {
            "text.move" | "text.move_select" => {
                let start = b.text[..cursor].rfind('\n').map_or(0, |i| i + 1);
                let end = b.text[cursor..].find('\n').map_or(b.text.len(), |i| cursor + i);
                let col = b.text[start..cursor].chars().count();
                let column =
                    |a: usize, z: usize| b.text[a..z].char_indices().nth(col).map_or(z, |(j, _)| a + j);
                let next = match p["type"].as_str().unwrap_or("LINE_BEGIN") {
                    "FILE_TOP" => 0,
                    "FILE_BOTTOM" => b.text.len(),
                    "LINE_BEGIN" => start,
                    "LINE_END" => end,
                    "PREVIOUS_CHARACTER" => b.text[..cursor].char_indices().next_back().map_or(0, |(i, _)| i),
                    "NEXT_CHARACTER" => cursor + b.text[cursor..].chars().next().map_or(0, char::len_utf8),
                    "PREVIOUS_LINE" if start > 0 => {
                        column(b.text[..start - 1].rfind('\n').map_or(0, |i| i + 1), start - 1)
                    }
                    "NEXT_LINE" if end < b.text.len() => column(
                        end + 1,
                        b.text[end + 1..].find('\n').map_or(b.text.len(), |i| end + 1 + i),
                    ),
                    "PREVIOUS_LINE" => 0,
                    "NEXT_LINE" => b.text.len(),
                    _ => return Err(invalid()),
                };
                let fixed = if id == "text.move" { next } else { anchor };
                b.start = next.min(fixed);
                b.end = next.max(fixed);
                b.reverse = next < fixed;
            }
            "text.copy" | "text.cut" => {
                if b.start == b.end {
                    return Err(invalid());
                }
                self.clipboard = Some(b.text[b.start..b.end].to_owned());
                if id == "text.cut" {
                    b.text.replace_range(b.start..b.end, "");
                    b.end = b.start;
                }
            }
            "text.overwrite_toggle" => b.overwrite = !b.overwrite,
            "text.find_set_selected" | "text.replace_set_selected" => {
                if b.start == b.end {
                    return Err(invalid());
                }
                let value = b.text[b.start..b.end].to_string();
                if id == "text.find_set_selected" {
                    b.find = value;
                } else {
                    b.replace = value;
                }
            }
            "text.find" | "text.replace" => {
                let query = p["find"].as_str().unwrap_or(&b.find);
                let replacement = p["replace"].as_str().unwrap_or(&b.replace);
                if query.is_empty()
                    || query.len() > LIMIT
                    || replacement.len() > LIMIT
                    || query.contains('\0')
                    || replacement.contains('\0')
                {
                    return Err(invalid());
                }
                if id == "text.replace" && &b.text[b.start..b.end] == query {
                    if b.text.len() - (b.end - b.start) + replacement.len() > LIMIT {
                        return Err(invalid());
                    }
                    b.text.replace_range(b.start..b.end, replacement);
                    b.start += replacement.len();
                    b.end = b.start;
                } else {
                    let pos = b.text[b.end..]
                        .find(query)
                        .map(|i| i + b.end)
                        .or_else(|| {
                            if p["wrap"].as_bool().unwrap_or(true) {
                                b.text[..b.end].find(query)
                            } else {
                                None
                            }
                        })
                        .ok_or_else(invalid)?;
                    b.start = pos;
                    b.end = pos + query.len();
                    b.reverse = false;
                }
            }
            "text.new" => {
                return Ok(json!({"buffer":index,"text":"","selection":[0,0],"backend":"rust_native"}))
            }
            "text.line_break" => {
                let indent = b.text[lo..b.start]
                    .chars()
                    .take_while(|c| matches!(c, ' ' | '\t'))
                    .collect::<String>();
                let mut addition = format!("\n{indent}");
                if b.text[lo..b.start].trim_end().ends_with(':') {
                    addition.push_str("    ");
                }
                if b.text.len() - (b.end - b.start) + addition.len() > LIMIT {
                    return Err(invalid());
                }
                b.text.replace_range(b.start..b.end, &addition);
                b.start += addition.len();
                b.end = b.start;
            }
            "text.select_word" => {
                let word = |c: char| c == '_' || c.is_alphanumeric();
                b.end = b.start;
                for ch in b.text[lo..b.start].chars().rev().take_while(|&c| word(c)) {
                    b.start -= ch.len_utf8();
                }
                for ch in b.text[b.end..hi].chars().take_while(|&c| word(c)) {
                    b.end += ch.len_utf8();
                }
            }
            "text.indent" if b.start == b.end => {
                let spaces = 4 - b.text[lo..b.start].chars().count() % 4;
                if b.text.len() + spaces > LIMIT {
                    return Err(invalid());
                }
                b.text.insert_str(b.start, &" ".repeat(spaces));
                b.start += spaces;
                b.end = b.start;
            }
            "text.move_lines"
            | "text.indent"
            | "text.unindent"
            | "text.comment_toggle"
            | "text.convert_whitespace" => {
                let last = b.text[b.end..].find('\n').map_or(b.text.len(), |i| b.end + i);
                let block = &b.text[lo..last];
                if id == "text.move_lines" {
                    match p["direction"].as_str().unwrap_or("UP") {
                        "UP" if lo > 0 => {
                            let prev = b.text[..lo - 1].rfind('\n').map_or(0, |i| i + 1);
                            let swap = format!("{block}\n{}", &b.text[prev..lo - 1]);
                            b.text.replace_range(prev..last, &swap);
                            b.start -= lo - prev;
                            b.end -= lo - prev;
                        }
                        "DOWN" if last < b.text.len() => {
                            let next = b.text[last + 1..]
                                .find('\n')
                                .map_or(b.text.len(), |i| last + 1 + i);
                            let swap = format!("{}\n{block}", &b.text[last + 1..next]);
                            b.text.replace_range(lo..next, &swap);
                            b.start += next - last;
                            b.end += next - last;
                        }
                        "UP" | "DOWN" => return Err(invalid()),
                        _ => return Err(invalid()),
                    }
                } else {
                    let mode = p["type"].as_str();
                    let uncomment = match (id, mode) {
                        ("text.comment_toggle", Some("COMMENT")) => false,
                        ("text.comment_toggle", Some("UNCOMMENT")) => true,
                        ("text.comment_toggle", None | Some("TOGGLE")) => block
                            .lines()
                            .filter(|l| !l.is_empty())
                            .all(|l| l.starts_with('#')),
                        ("text.comment_toggle", _) => return Err(invalid()),
                        _ => false,
                    };
                    let (a, z) = if id == "text.convert_whitespace" {
                        (0, b.text.len())
                    } else {
                        (lo, last)
                    };
                    let mut out = String::new();
                    let mut offset = a;
                    let mut endpoints = [b.start, b.end];
                    for (i, line) in b.text[a..z].split('\n').enumerate() {
                        if i > 0 {
                            out.push('\n');
                        }
                        let changed = match id {
                            "text.indent" if !line.is_empty() => format!("    {line}"),
                            "text.indent" => String::new(),
                            "text.unindent" => line
                                .strip_prefix('\t')
                                .unwrap_or_else(|| {
                                    &line[line.bytes().take(4).take_while(|&c| c == b' ').count()..]
                                })
                                .to_owned(),
                            "text.comment_toggle" if uncomment => {
                                line.strip_prefix('#').unwrap_or(line).to_owned()
                            }
                            "text.comment_toggle" => format!("#{line}"),
                            _ => match mode.unwrap_or("SPACES") {
                                "SPACES" => line.replace('\t', "    "),
                                "TABS" => line.replace("    ", "\t"),
                                _ => return Err(invalid()),
                            },
                        };
                        for (j, endpoint) in [b.start, b.end].into_iter().enumerate() {
                            if (offset..=offset + line.len()).contains(&endpoint) {
                                let mut pos = if endpoint == offset && j == 0 && b.start != b.end {
                                    0
                                } else {
                                    changed.len().saturating_sub(offset + line.len() - endpoint)
                                };
                                while !changed.is_char_boundary(pos) {
                                    pos -= 1;
                                }
                                endpoints[j] = a + out.len() + pos;
                            }
                        }
                        out.push_str(&changed);
                        if b.text.len() - (z - a) + out.len() > LIMIT {
                            return Err(invalid());
                        }
                        offset += line.len() + 1;
                    }
                    b.text.replace_range(a..z, &out);
                    [b.start, b.end] = endpoints;
                }
            }
            "text.insert" | "text.paste" => {
                let s = if id == "text.paste" {
                    self.clipboard.as_deref()
                } else {
                    p["text"].as_str()
                }
                .ok_or_else(invalid)?;
                let end = if b.overwrite && b.start == b.end && id == "text.insert" && !s.contains('\n') {
                    b.start
                        + b.text[b.start..hi]
                            .chars()
                            .take(s.chars().count())
                            .map(char::len_utf8)
                            .sum::<usize>()
                } else {
                    b.end
                };
                if s.contains('\0') || b.text.len() - (end - b.start) + s.len() > LIMIT {
                    return Err(invalid());
                }
                b.text.replace_range(b.start..end, s);
                b.start += s.len();
                b.end = b.start;
            }
            "text.select_all" => {
                b.start = 0;
                b.end = b.text.len();
            }
            "text.select_line" => {
                b.start = lo;
                b.end = hi;
            }
            "text.jump" => {
                let line = p["line"].as_u64().filter(|&v| v >= 1).ok_or_else(invalid)?;
                b.start = b
                    .text
                    .match_indices('\n')
                    .take((line - 1) as usize)
                    .last()
                    .map_or(0, |(i, _)| i + 1);
                b.end = b.start;
            }
            "text.duplicate_line" => {
                if b.end > hi || b.text.len() + 1 + hi - lo > LIMIT {
                    return Err(invalid());
                }
                let copy = format!("\n{}", &b.text[lo..hi]);
                b.text.insert_str(hi, &copy);
            }
            "text.delete" => {
                let backwards = match p["type"].as_str() {
                    Some("PREVIOUS_CHARACTER") => true,
                    Some("NEXT_CHARACTER") => false,
                    _ => return Err(invalid()),
                };
                if b.start == b.end {
                    if backwards {
                        b.start = b.text[..b.start].char_indices().next_back().map_or(0, |(i, _)| i);
                    } else if let Some(ch) = b.text[b.end..].chars().next() {
                        b.end += ch.len_utf8();
                    }
                }
                b.text.replace_range(b.start..b.end, "");
                b.end = b.start;
            }
            _ => return Err(invalid()),
        }
        if b.start == b.end || matches!(id, "text.select_line" | "text.select_word" | "text.select_all") {
            b.reverse = false;
        }
        let a = b.text[..b.start].chars().count();
        let z = a + b.text[b.start..b.end].chars().count();
        Ok(
            json!({"buffer":index,"text":b.text,"selection":[a,z],"cursor":if b.reverse{a}else{z},"overwrite":b.overwrite,"clipboard_scope":"session","backend":"rust_native"}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AetherEngine;

    #[test]
    fn unicode_edits_and_isolated_buffers() {
        let mut b = TextBuffers::default();
        assert!(b.execute("text.insert", &json!({"text":"x"})).is_err());
        b.execute("text.new", &json!({})).unwrap();
        b.execute("text.insert", &json!({"text":"λ🐦\nété"})).unwrap();
        let dup = b.execute("text.duplicate_line", &json!({})).unwrap();
        assert_eq!(dup["text"], "λ🐦\nété\nété");
        b.execute("text.jump", &json!({"line":1})).unwrap();
        assert_eq!(
            b.execute("text.select_line", &json!({})).unwrap()["selection"],
            json!([0, 2])
        );
        b.execute("text.insert", &json!({"text":"é"})).unwrap();
        assert_eq!(
            b.execute("text.delete", &json!({"type":"PREVIOUS_CHARACTER"}))
                .unwrap()["text"],
            "\nété\nété"
        );
        b.execute("text.new", &json!({})).unwrap();
        assert_eq!(
            b.execute("text.select_all", &json!({"buffer":0})).unwrap()["selection"],
            json!([0, 8])
        );
        assert_eq!(b.execute("text.select_all", &json!({})).unwrap()["text"], "");
    }

    #[test]
    fn discovery_and_execution_refusals() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut engine = AetherEngine::new(root);
        for id in WAVE82_OPERATORS {
            let desc = engine
                .call_tool("operator.describe", &json!({"idname":id}))
                .unwrap();
            assert_eq!(desc["rust_native_available"], true);
        }
        for id in [
            "script.python_file_run",
            "text.open",
            "text.save",
        ] {
            assert!(engine
                .call_tool("operator.execute", &json!({"idname":id}))
                .is_err());
        }
        assert!(engine
            .call_tool("operator.execute", &json!({"idname":"console.execute","params":{"text":"import os\nos.system('dir')"}}))
            .is_err());
        assert!(engine
            .call_tool("operator.execute", &json!({"idname":"text.run_script","params":{"text":"eval('1+1')"}}))
            .is_err());
        assert!(engine
            .call_tool("operator.execute", &json!({"idname":"console.insert","params":{"text":"bpy.ops."}}))
            .is_ok());
    }
}
