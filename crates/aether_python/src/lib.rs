#![forbid(unsafe_code)]
//! Safe, sandboxed `bpy.ops` compatibility parser/planner (zero host Python/OS/shell execution!).
//! Parses restricted Blender Python lines like `bpy.ops.mesh.primitive_cube_add(size=2.0, location=(0, 1, 2))`
//! into typed `BpyCommand` structures that AETHER executes through its safe Rust backend.

pub mod runtime;

use aether_core::AetherError;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BpyCommand {
    pub operator_id: String,
    pub kwargs: Map<String, Value>,
}

/// Split complete invocation statements while respecting literal strings and
/// comments. No code expressions/statements/semicolon chains are introduced.
fn statements(script:&str)->Result<Vec<String>,AetherError>{
    let mut out=Vec::new();
    let mut cur=String::new();
    let mut stack=Vec::new();
    let mut quote=None;
    let mut escaped=false;
    let mut comment=false;
    for c in script.chars(){
        if comment {
            if c!='\n'{continue}
            comment=false;
        }
        if let Some(q)=quote{
            if c=='\n'||c=='\r'{return Err(invalid())}
            cur.push(c);
            if escaped{escaped=false;continue}
            if c=='\\'{escaped=true;continue}
            if c==q{quote=None;}
            continue;
        }
        match c{
            '#' =>comment=true,
            '\''|'"'=>{quote=Some(c);cur.push(c);}
            '('|'['|'{'=>{stack.push(if c=='(' {')'}else if c=='[' {']'}else{'}'});if stack.len()>34{return Err(invalid())}cur.push(c);}
            ')'|']'|'}'=>{if stack.pop()!=Some(c){return Err(invalid())}cur.push(c);}
            ';'|'\\'=>return Err(invalid()),
            '\n'=>{
                if stack.is_empty(){
                    if !cur.trim().is_empty(){out.push(std::mem::take(&mut cur));}
                    else{cur.clear();}
                    if out.len()>4096{return Err(invalid())}
                }else{cur.push(' ');}
            }
            _=>cur.push(c),
        }
    }
    if quote.is_some()||!stack.is_empty(){return Err(invalid())}
    if !cur.trim().is_empty(){out.push(cur);}
    Ok(out)
}

/// Parse a safe subset of `bpy.ops.<module>.<op>(...)` statements strictly into declarative commands.
/// Refuses any unsafe/arbitrary Python constructs.
pub fn parse_safe_bpy_script(script: &str) -> Result<Vec<BpyCommand>, AetherError> {
    if script.len()>1_048_576 {return Err(AetherError::InvalidInput("Script exceeds 1 MiB parser budget".into()))}
    let mut cmds=Vec::new();
    for (idx,raw_line) in statements(script)?.iter().enumerate(){
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line == "import bpy" {
            continue;
        }
        let Some(rest) = line.strip_prefix("bpy.ops.") else {
            return Err(AetherError::ParseError(format!(
                "Line {}: only safe 'bpy.ops.<mod>.<op>(...)' calls are allowed (got '{line}')",
                idx + 1
            )));
        };
        let Some(lp) = rest.find('(') else {
            return Err(AetherError::ParseError(format!(
                "Line {}: missing '('",
                idx + 1
            )));
        };
        if !rest.ends_with(')') {
            return Err(AetherError::ParseError(format!(
                "Line {}: missing closing ')'",
                idx + 1
            )));
        }
        let op_id = rest[..lp].trim().to_string();
        let Some((module, operator)) = op_id.split_once('.') else {
            return Err(invalid());
        };
        if !identifier(module)
            || !identifier(operator)
            || matches!(module, "script" | "console")
            || op_id == "text.run_script"
        {
            return Err(AetherError::ParseError(format!(
                "Line {}: invalid operator id '{op_id}'",
                idx + 1
            )));
        }
        let arg_str = rest[lp + 1..rest.len() - 1].trim();
        let kwargs = parse_kwargs(arg_str)?;
        if cmds.len()>=4096 {return Err(AetherError::InvalidInput("Script operation budget exceeded".into()))}
        cmds.push(BpyCommand {
            operator_id: op_id,
            kwargs,
        });
    }
    Ok(cmds)
}

fn invalid() -> AetherError {
    AetherError::ParseError("Expected distinct named arguments and bounded Python literals".into())
}

fn identifier(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphabetic())
        && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        && !matches!(
            s,
            "True" | "False" | "None" | "class" | "import" | "lambda" | "for" | "def"
        )
}

struct Literals<'a>(&'a str);
impl Literals<'_> {
    fn take(&mut self, c: char) -> bool {
        self.0 = self.0.trim_start();
        if let Some(rest) = self.0.strip_prefix(c) {
            self.0 = rest;
            true
        } else {
            false
        }
    }

    fn string(&mut self, quote: char) -> Result<String, AetherError> {
        self.take(quote);
        let mut out = String::new();
        let mut chars = self.0.chars();
        while let Some(c) = chars.next() {
            if c == quote {
                self.0 = chars.as_str();
                return Ok(out);
            }
            out.push(if c == '\\' {
                match chars.next().ok_or_else(invalid)? {
                    'n' => '\n',
                    't' => '\t',
                    'r' => '\r',
                    k @ ('\'' | '"' | '\\') => k,
                    _ => return Err(invalid()),
                }
            } else {
                c
            });
        }
        Err(invalid())
    }

    fn literal(&mut self, depth: usize) -> Result<Value, AetherError> {
        if depth > 32 {
            return Err(invalid());
        }
        self.0 = self.0.trim_start();
        let first = self.0.chars().next().ok_or_else(invalid)?;
        match first {
            '\'' | '"' => self.string(first).map(Value::String),
            '{' => {
                self.take('{');
                let mut map = Map::new();
                if self.take('}') {
                    return Ok(Value::Object(map));
                }
                loop {
                    self.0 = self.0.trim_start();
                    let quote = self.0.chars().next().ok_or_else(invalid)?;
                    if quote != '\'' && quote != '"' {
                        return Err(invalid());
                    }
                    let key = self.string(quote)?;
                    if map.contains_key(&key) || map.len() >= 256 {
                        return Err(invalid());
                    }
                    if !self.take(':') {
                        return Err(invalid());
                    }
                    let value = self.literal(depth + 1)?;
                    map.insert(key, value);
                    if self.take('}') {
                        break;
                    }
                    if !self.take(',') {
                        return Err(invalid());
                    }
                    if self.take('}') {
                        break;
                    }
                }
                Ok(Value::Object(map))
            }
            '(' | '[' => {
                self.take(first);
                let end = if first == '(' { ')' } else { ']' };
                let mut values = Vec::new();
                while !self.take(end) {
                    let val = self.literal(depth + 1)?;
                    if self.take(end) {
                        if first == '(' && values.is_empty() {
                            return Ok(val);
                        }
                        values.push(val);
                        break;
                    }
                    values.push(val);
                    if !self.take(',') {
                        return Err(invalid());
                    }
                }
                Ok(Value::Array(values))
            }
            _ => {
                let len = self
                    .0
                    .find(|c: char| c.is_whitespace() || matches!(c, ',' | ']' | ')' | '}'))
                    .unwrap_or(self.0.len());
                let (token, rest) = self.0.split_at(len);
                self.0 = rest;
                match token {
                    "True" => Ok(Value::Bool(true)),
                    "False" => Ok(Value::Bool(false)),
                    "None" => Ok(Value::Null),
                    _ => {
                        if !token.contains(['.', 'e', 'E']) {
                            let digits = token.trim_start_matches(['-', '+']);
                            if digits.starts_with('0') && digits.bytes().any(|c| c != b'0') {
                                return Err(invalid());
                            }
                            return token.parse::<i64>().map(Value::from).map_err(|_| invalid());
                        }
                        let v = token.parse::<f64>().map_err(|_| invalid())?;
                        if !v.is_finite() {
                            return Err(invalid());
                        }
                        Ok(Value::from(v))
                    }
                }
            }
        }
    }
}

fn parse_kwargs(s: &str) -> Result<Map<String, Value>, AetherError> {
    let mut args = Literals(s);
    let mut map = Map::new();
    while !args.0.trim().is_empty() {
        let (name, rest) = args.0.split_once('=').ok_or_else(invalid)?;
        let name = name.trim();
        if !identifier(name) || map.contains_key(name) {
            return Err(invalid());
        }
        args.0 = rest;
        if map.len()>=256 {return Err(invalid())}
        map.insert(name.into(), args.literal(0)?);
        if !args.0.trim().is_empty() && !args.take(',') {
            return Err(invalid());
        }
    }
    Ok(map)
}

#[test]
fn rejects_partial_literals_and_ambiguous_calls() {
    for s in [
        "a.b.c()",
        "script.run()",
        "console.execute()",
        "text.run_script()",
        "a.b(v=')",
        "a.b(v=1e999)",
        "a.b(v=1,v=2)",
        "a.b(v=(2,3])",
        "a.b(v=(1,,2))",
        "a.b(v=True and False)",
        "a.b(v='x'+'y')",
        "a.b(v=010)",
    ] {
        assert!(
            parse_safe_bpy_script(&format!("bpy.ops.{s}")).is_err(),
            "{s}"
        )
    }
    let multiline=parse_safe_bpy_script("bpy.ops.mesh.native_test( # comment\n x=(1, 2, 3),\n y='socket open( harmless literal # retained'\n) # comment").unwrap();
    assert_eq!(multiline[0].kwargs["x"],serde_json::json!([1,2,3]));
    assert_eq!(multiline[0].kwargs["y"],"socket open( harmless literal # retained");
    assert!(parse_safe_bpy_script("bpy.ops.a.b(); bpy.ops.a.c()").is_err());
    let deep = format!("bpy.ops.a.b(x={}1{})", "[".repeat(500), "]".repeat(500));
    assert!(parse_safe_bpy_script(&deep).is_err());
    let result =
        parse_safe_bpy_script(r#"bpy.ops.a.b(x=['été, l\'air',(1,2),True,None],y=(3))"#).unwrap();
    assert_eq!(
        result[0].kwargs["x"],
        serde_json::json!(["été, l'air", [1, 2], true, null])
    );
    assert_eq!(result[0].kwargs["y"], 3);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_safe_bpy_calls_and_blocks_unsafe_code() {
        let ok = parse_safe_bpy_script(
            r#"
import bpy
bpy.ops.mesh.primitive_cube_add(size=2.0, location=(1.0, 0.0, 3.0))
bpy.ops.object.modifier_add(object="Cube", type="BEVEL", width=0.2)
"#,
        )
        .unwrap();
        assert_eq!(ok.len(), 2);
        assert_eq!(ok[0].operator_id, "mesh.primitive_cube_add");
        assert!(parse_safe_bpy_script("import os\nos.system('dir')").is_err());
        assert!(parse_safe_bpy_script("eval('1+1')").is_err());
    }

    #[test]
    fn parses_nested_string_key_dictionaries_as_data() {
        let parsed = parse_safe_bpy_script(
            r#"bpy.ops.mesh.loopcut_slide(MESH_OT_loopcut={"number_cuts": 2, "object_index": 0}, TRANSFORM_OT_edge_slide={"value": 0.0})"#,
        )
        .unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].operator_id, "mesh.loopcut_slide");
        assert_eq!(
            serde_json::Value::Object(parsed[0].kwargs.clone()),
            serde_json::json!({
                "MESH_OT_loopcut": {"number_cuts": 2, "object_index": 0},
                "TRANSFORM_OT_edge_slide": {"value": 0.0}
            })
        );

        let parsed = parse_safe_bpy_script(
            r#"bpy.ops.a.b(payload={"clé": {"été": "l'air", "": {}}, "empty": {}})"#,
        )
        .unwrap();
        assert_eq!(
            serde_json::Value::Object(parsed[0].kwargs.clone()),
            serde_json::json!({
                "payload": {"clé": {"été": "l'air", "": {}}, "empty": {}}
            })
        );
    }

    #[test]
    fn rejects_unsafe_or_malformed_dictionaries_and_enforces_budgets() {
        for script in [
            r#"bpy.ops.a.b(x={"a": 1, "a": 2})"#,
            r#"bpy.ops.a.b(x={1: 2})"#,
            r#"bpy.ops.a.b(x={"a" 1})"#,
            r#"bpy.ops.a.b(x={"a": 1 "b": 2})"#,
            r#"bpy.ops.a.b(x={"a": 1 for a in [1]})"#,
            r#"bpy.ops.a.b(x={**{"a": 1}})"#,
            r#"bpy.ops.a.b(x={1, 2})"#,
            r#"bpy.ops.a.b(x={"a": "\u0041"})"#,
            r#"bpy.ops.a.b(x={"a": 1,,})"#,
            r#"bpy.ops.a.b(x={"a": 1}); __import__("os").system("id")"#,
        ] {
            assert!(parse_safe_bpy_script(script).is_err(), "{script}");
        }

        let entries = (0..256)
            .map(|i| format!("\"k{i}\":{i}"))
            .collect::<Vec<_>>()
            .join(",");
        let parsed = parse_safe_bpy_script(&format!("bpy.ops.a.b(x={{{}}})", entries)).unwrap();
        assert_eq!(parsed[0].kwargs["x"].as_object().unwrap().len(), 256);
        let entries = (0..257)
            .map(|i| format!("\"k{i}\":{i}"))
            .collect::<Vec<_>>()
            .join(",");
        assert!(parse_safe_bpy_script(&format!("bpy.ops.a.b(x={{{}}})", entries)).is_err());

        let deep = format!(
            "bpy.ops.a.b(x={}1{})",
            "{\"a\":".repeat(33),
            "}".repeat(33)
        );
        assert!(parse_safe_bpy_script(&deep).is_err());
        let oversized = format!("bpy.ops.a.b(x='{}')", "x".repeat(1_048_576));
        assert!(parse_safe_bpy_script(&oversized).is_err());
    }
}
