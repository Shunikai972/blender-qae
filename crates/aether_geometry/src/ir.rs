//! Aether Geometry IR and safe declarative query language parser/typechecker.
//!
//! Strictly declarative — NEVER executes arbitrary code on the host machine.

use aether_core::AetherError;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IrConstraint {
    pub constraint_type: String,
    pub target: Option<String>,
    pub value_mm: Option<f64>,
    pub tolerance: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IrSymmetry {
    pub reference: String,
    pub axis: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IrNode {
    pub schema_version: String,
    pub id: String,
    pub node_type: String,
    pub parent: Option<String>,
    pub semantic_role: Option<String>,
    pub geometry_ref: String,
    pub constraints: Vec<IrConstraint>,
    pub symmetry: Option<IrSymmetry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SelectDomain {
    Faces,
    Vertices,
    Edges,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CompareOp {
    Gt,
    Gte,
    Lt,
    Lte,
    Eq,
    Neq,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Literal {
    Number(f64),
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Predicate {
    pub field: String,
    pub op: CompareOp,
    pub value: Literal,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum QueryCommand {
    Select {
        domain: SelectDomain,
        object: Option<String>,
        predicates: Vec<Predicate>,
    },
    Measure {
        metric: String,
        target_a: String,
        target_b: Option<String>,
    },
    Find {
        kind: String,
        target_a: String,
        target_b: Option<String>,
        frame_start: Option<f64>,
        frame_end: Option<f64>,
    },
    Validate {
        check: String,
        target: Option<String>,
        axis: Option<String>,
        tolerance: Option<f64>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IrQuery {
    pub raw: String,
    pub command: QueryCommand,
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Word(String),
    Str(String),
    Num(f64),
    Op(CompareOp),
}

const MAX_QUERY_BYTES: usize = 1024 * 1024;
const MAX_TOKENS: usize = 4096;

fn is_number_start(chars: &[char], i: usize) -> bool {
    let c = chars[i];
    if c.is_ascii_digit() {
        return true;
    }
    if c == '.' {
        return i + 1 < chars.len() && chars[i + 1].is_ascii_digit();
    }
    if c == '+' || c == '-' {
        if i + 1 < chars.len() && chars[i + 1].is_ascii_digit() {
            return true;
        }
        return i + 2 < chars.len()
            && chars[i + 1] == '.'
            && chars[i + 2].is_ascii_digit();
    }
    false
}

fn scan_number(chars: &[char], start: usize) -> Result<(f64, usize), AetherError> {
    let mut i = start;
    if chars[i] == '+' || chars[i] == '-' {
        i += 1;
    }

    let mut integer_digits = 0;
    while i < chars.len() && chars[i].is_ascii_digit() {
        integer_digits += 1;
        i += 1;
    }

    if i < chars.len()
        && chars[i] == '.'
        && (integer_digits > 0
            || (i + 1 < chars.len() && chars[i + 1].is_ascii_digit()))
    {
        i += 1;
        while i < chars.len() && chars[i].is_ascii_digit() {
            i += 1;
        }
    } else if integer_digits == 0 {
        return Err(AetherError::ParseError(format!(
            "Invalid number starting at character {start}"
        )));
    }

    if i < chars.len() && (chars[i] == 'e' || chars[i] == 'E') {
        i += 1;
        if i < chars.len() && (chars[i] == '+' || chars[i] == '-') {
            i += 1;
        }
        let exponent_start = i;
        while i < chars.len() && chars[i].is_ascii_digit() {
            i += 1;
        }
        if i == exponent_start {
            let num_s: String = chars[start..i].iter().collect();
            return Err(AetherError::ParseError(format!(
                "Invalid number: missing exponent digits in {num_s}"
            )));
        }
    }

    if i < chars.len()
        && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '.')
    {
        return Err(AetherError::ParseError(format!(
            "Invalid number: identifier-like suffix starting with '{}'",
            chars[i]
        )));
    }

    let num_s: String = chars[start..i].iter().collect();
    let val = num_s
        .parse::<f64>()
        .map_err(|_| AetherError::ParseError(format!("Invalid number: {num_s}")))?;
    if !val.is_finite() {
        return Err(AetherError::ParseError(format!(
            "Non-finite or overflowing number: {num_s}"
        )));
    }
    Ok((val, i))
}

fn tokenize(input: &str) -> Result<Vec<Token>, AetherError> {
    if input.len() > MAX_QUERY_BYTES {
        return Err(AetherError::ParseError(format!(
            "Query exceeds {MAX_QUERY_BYTES}-byte length budget"
        )));
    }
    let mut tokens = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if tokens.len() >= MAX_TOKENS {
            return Err(AetherError::ParseError(format!(
                "Token budget exceeded ({MAX_TOKENS} tokens)"
            )));
        }
        if c == '"' {
            i += 1;
            let mut s = String::new();
            loop {
                if i >= chars.len() {
                    return Err(AetherError::ParseError(
                        "Unterminated string literal".into(),
                    ));
                }
                let c = chars[i];
                if c == '"' {
                    i += 1;
                    break;
                }
                if c == '\\' {
                    i += 1;
                    if i >= chars.len() {
                        return Err(AetherError::ParseError(
                            "Dangling escape in string literal".into(),
                        ));
                    }
                    match chars[i] {
                        '"' => s.push('"'),
                        '\\' => s.push('\\'),
                        other => {
                            return Err(AetherError::ParseError(format!(
                                "Unsupported escape '\\{other}' in string literal"
                            )))
                        }
                    }
                    i += 1;
                    continue;
                }
                if c.is_control() {
                    return Err(AetherError::ParseError(
                        "Control character in string literal".into(),
                    ));
                }
                s.push(c);
                i += 1;
            }
            tokens.push(Token::Str(s));
            continue;
        }
        if c == '>' {
            if i + 1 < chars.len() && chars[i + 1] == '=' {
                tokens.push(Token::Op(CompareOp::Gte));
                i += 2;
            } else {
                tokens.push(Token::Op(CompareOp::Gt));
                i += 1;
            }
            continue;
        }
        if c == '<' {
            if i + 1 < chars.len() && chars[i + 1] == '=' {
                tokens.push(Token::Op(CompareOp::Lte));
                i += 2;
            } else {
                tokens.push(Token::Op(CompareOp::Lt));
                i += 1;
            }
            continue;
        }
        if c == '=' {
            tokens.push(Token::Op(CompareOp::Eq));
            if i + 1 < chars.len() && chars[i + 1] == '=' {
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if c == '!' && i + 1 < chars.len() && chars[i + 1] == '=' {
            tokens.push(Token::Op(CompareOp::Neq));
            i += 2;
            continue;
        }
        if is_number_start(&chars, i) {
            let (val, next_i) = scan_number(&chars, i)?;
            i = next_i;
            tokens.push(Token::Num(val));
            continue;
        }
        if c.is_ascii_alphanumeric() || c == '_' || c == '.' {
            let start = i;
            while i < chars.len()
                && (chars[i].is_ascii_alphanumeric() || chars[i] == '_' || chars[i] == '.')
            {
                i += 1;
            }
            let w: String = chars[start..i].iter().collect();
            tokens.push(Token::Word(w));
            continue;
        }
        return Err(AetherError::ParseError(format!(
            "Unexpected character '{c}'"
        )));
    }
    Ok(tokens)
}

fn expect_word(tokens: &[Token], pos: &mut usize) -> Result<String, AetherError> {
    match tokens.get(*pos) {
        Some(Token::Word(w)) => {
            *pos += 1;
            Ok(w.clone())
        }
        other => Err(AetherError::ParseError(format!(
            "Expected identifier, got {other:?}"
        ))),
    }
}

fn expect_text_or_word(tokens: &[Token], pos: &mut usize) -> Result<String, AetherError> {
    match tokens.get(*pos) {
        Some(Token::Str(s)) | Some(Token::Word(s)) => {
            *pos += 1;
            Ok(s.clone())
        }
        other => Err(AetherError::ParseError(format!(
            "Expected target name, got {other:?}"
        ))),
    }
}

fn expect_num(tokens: &[Token], pos: &mut usize) -> Result<f64, AetherError> {
    match tokens.get(*pos) {
        Some(Token::Num(n)) => {
            *pos += 1;
            Ok(*n)
        }
        other => Err(AetherError::ParseError(format!(
            "Expected number, got {other:?}"
        ))),
    }
}

/// Parse and typecheck a compact Aether Geometry IR query.
pub fn parse_query(input: &str) -> Result<IrQuery, AetherError> {
    let tokens = tokenize(input)?;
    if tokens.is_empty() {
        return Err(AetherError::ParseError("Empty query".into()));
    }
    let mut pos = 0;
    let kw = expect_word(&tokens, &mut pos)?.to_ascii_uppercase();
    let command = match kw.as_str() {
        "SELECT" => {
            let dom_w = expect_word(&tokens, &mut pos)?.to_ascii_lowercase();
            let domain = match dom_w.as_str() {
                "faces" | "face" => SelectDomain::Faces,
                "vertices" | "vertex" => SelectDomain::Vertices,
                "edges" | "edge" => SelectDomain::Edges,
                _ => {
                    return Err(AetherError::ParseError(format!(
                        "Unknown SELECT domain: {dom_w}"
                    )))
                }
            };
            let mut object = None;
            if let Some(Token::Word(w)) = tokens.get(pos) {
                if w.eq_ignore_ascii_case("FROM") {
                    pos += 1;
                    object = Some(expect_text_or_word(&tokens, &mut pos)?);
                }
            }
            let mut predicates = Vec::new();
            if let Some(Token::Word(w)) = tokens.get(pos) {
                if w.eq_ignore_ascii_case("WHERE") {
                    pos += 1;
                    loop {
                        let field = expect_word(&tokens, &mut pos)?.to_ascii_lowercase();
                        let op = match tokens.get(pos) {
                            Some(Token::Op(o)) => {
                                pos += 1;
                                o.clone()
                            }
                            other => {
                                return Err(AetherError::ParseError(format!(
                                    "Expected operator, got {other:?}"
                                )))
                            }
                        };
                        let value = match tokens.get(pos) {
                            Some(Token::Num(n)) => {
                                pos += 1;
                                Literal::Number(*n)
                            }
                            Some(Token::Str(s)) | Some(Token::Word(s)) => {
                                pos += 1;
                                Literal::Text(s.clone())
                            }
                            other => {
                                return Err(AetherError::ParseError(format!(
                                    "Expected literal, got {other:?}"
                                )))
                            }
                        };
                        predicates.push(Predicate { field, op, value });
                        match tokens.get(pos) {
                            Some(Token::Word(w)) if w.eq_ignore_ascii_case("AND") => {
                                pos += 1;
                            }
                            _ => break,
                        }
                    }
                }
            }
            QueryCommand::Select {
                domain,
                object,
                predicates,
            }
        }
        "MEASURE" => {
            let metric = expect_word(&tokens, &mut pos)?.to_ascii_lowercase();
            let next_kw = expect_word(&tokens, &mut pos)?.to_ascii_uppercase();
            if next_kw == "BETWEEN" {
                let a = expect_text_or_word(&tokens, &mut pos)?;
                let and_kw = expect_word(&tokens, &mut pos)?.to_ascii_uppercase();
                if and_kw != "AND" {
                    return Err(AetherError::ParseError(
                        "Expected AND after first BETWEEN target".into(),
                    ));
                }
                let b = expect_text_or_word(&tokens, &mut pos)?;
                QueryCommand::Measure {
                    metric,
                    target_a: a,
                    target_b: Some(b),
                }
            } else if next_kw == "OF" {
                let a = expect_text_or_word(&tokens, &mut pos)?;
                QueryCommand::Measure {
                    metric,
                    target_a: a,
                    target_b: None,
                }
            } else {
                return Err(AetherError::ParseError(format!(
                    "Expected BETWEEN or OF, got {next_kw}"
                )));
            }
        }
        "FIND" => {
            let kind = expect_word(&tokens, &mut pos)?.to_ascii_lowercase();
            let kw2 = expect_word(&tokens, &mut pos)?.to_ascii_uppercase();
            let (target_a, target_b) = if kw2 == "BETWEEN" {
                let a = expect_text_or_word(&tokens, &mut pos)?;
                let and_kw = expect_word(&tokens, &mut pos)?.to_ascii_uppercase();
                if and_kw != "AND" {
                    return Err(AetherError::ParseError(
                        "Expected AND in FIND BETWEEN".into(),
                    ));
                }
                let b = expect_text_or_word(&tokens, &mut pos)?;
                (a, Some(b))
            } else if kw2 == "IN" || kw2 == "OF" {
                (expect_text_or_word(&tokens, &mut pos)?, None)
            } else {
                return Err(AetherError::ParseError(format!(
                    "Expected BETWEEN/IN/OF, got {kw2}"
                )));
            };
            let mut frame_start = None;
            let mut frame_end = None;
            if let Some(Token::Word(w)) = tokens.get(pos) {
                if w.eq_ignore_ascii_case("FROM") {
                    pos += 1;
                    if let Some(Token::Word(fw)) = tokens.get(pos) {
                        if fw.eq_ignore_ascii_case("FRAME") {
                            pos += 1;
                        }
                    }
                    frame_start = Some(expect_num(&tokens, &mut pos)?);
                    if let Some(Token::Word(tw)) = tokens.get(pos) {
                        if tw.eq_ignore_ascii_case("TO") {
                            pos += 1;
                            frame_end = Some(expect_num(&tokens, &mut pos)?);
                        }
                    }
                }
            }
            QueryCommand::Find {
                kind,
                target_a,
                target_b,
                frame_start,
                frame_end,
            }
        }
        "VALIDATE" => {
            let check = expect_word(&tokens, &mut pos)?.to_ascii_lowercase();
            let mut target = None;
            let mut axis = None;
            let mut tolerance = None;
            while pos < tokens.len() {
                let k = expect_word(&tokens, &mut pos)?.to_ascii_uppercase();
                match k.as_str() {
                    "TARGET" | "OF" | "OBJECT" if target.is_none() => {
                        target = Some(expect_text_or_word(&tokens, &mut pos)?)
                    }
                    "AXIS" if axis.is_none() => {
                        axis = Some(expect_text_or_word(&tokens, &mut pos)?.to_ascii_uppercase())
                    }
                    "TOLERANCE" if tolerance.is_none() => {
                        tolerance = Some(expect_num(&tokens, &mut pos)?)
                    }
                    other => {
                        return Err(AetherError::ParseError(format!(
                            "Unknown VALIDATE clause: {other}"
                        )))
                    }
                }
            }
            QueryCommand::Validate {
                check,
                target,
                axis,
                tolerance,
            }
        }
        other => return Err(AetherError::ParseError(format!("Unknown command: {other}"))),
    };

    if pos != tokens.len() {
        return Err(AetherError::ParseError(format!(
            "Unexpected trailing tokens starting at index {pos}"
        )));
    }
    typecheck(&command)?;
    Ok(IrQuery {
        raw: input.to_string(),
        command,
    })
}

fn typecheck(command: &QueryCommand) -> Result<(), AetherError> {
    let bad = |msg: &str| AetherError::ParseError(msg.to_owned());
    let named = |s: &str| !s.trim().is_empty();
    match command {
        QueryCommand::Select {
            domain,
            object,
            predicates,
        } => {
            if object.as_deref().is_some_and(|s| !named(s)) {
                return Err(bad("Empty object name"));
            }
            for p in predicates {
                let field = p.field.as_str();
                let valid = match (domain, field, &p.value) {
                    (_, "index" | "x" | "y" | "z", Literal::Number(_)) => true,
                    (SelectDomain::Edges, "length", Literal::Number(_)) => true,
                    (
                        SelectDomain::Vertices | SelectDomain::Faces,
                        "curvature",
                        Literal::Number(_),
                    ) => true,
                    (
                        SelectDomain::Faces,
                        "area" | "sides" | "material_index" | "normal_x" | "normal_y" | "normal_z",
                        Literal::Number(_),
                    ) => true,
                    (SelectDomain::Faces, "region", Literal::Text(t)) => {
                        matches!(p.op, CompareOp::Eq | CompareOp::Neq)
                            && matches!(
                                t.as_str(),
                                "top" | "bottom" | "left" | "right" | "front" | "back"
                            )
                    }
                    _ => false,
                };
                if !valid {
                    return Err(bad(&format!("Invalid predicate on {domain:?}: {field}")));
                }
            }
        }
        QueryCommand::Measure {
            metric,
            target_a,
            target_b,
        } => {
            if !named(target_a)
                || target_b.as_deref().is_some_and(|s| !named(s))
                || !matches!(
                    (metric.as_str(), target_b.is_some()),
                    ("distance" | "minimum_distance" | "clearance", true)
                        | ("area" | "volume" | "bounds", false)
                )
            {
                return Err(bad("Unknown measure or wrong target count"));
            }
        }
        QueryCommand::Find {
            kind,
            target_a,
            target_b,
            frame_start,
            frame_end,
        } => {
            if !named(target_a)
                || target_b.as_deref().is_some_and(|s| !named(s))
                || !matches!(
                    (kind.as_str(), target_b.is_some()),
                    ("intersections", true) | ("non_manifold" | "boundaries", false)
                )
                || frame_start.zip(*frame_end).is_some_and(|(a, b)| a > b)
            {
                return Err(bad("Invalid FIND query"));
            }
        }
        QueryCommand::Validate {
            check,
            target,
            axis,
            tolerance,
        } => {
            if !matches!(check.as_str(), "symmetry" | "manifold" | "topology")
                || target.as_deref().is_some_and(|s| !named(s))
                || (check != "symmetry" && (axis.is_some() || tolerance.is_some()))
                || axis
                    .as_deref()
                    .is_some_and(|s| !matches!(s, "X" | "Y" | "Z"))
                || tolerance.is_some_and(|v| v < 0.)
            {
                return Err(bad("Invalid VALIDATE query"));
            }
        }
    }
    Ok(())
}

#[test]
fn rejects_bad_domains_types_and_arity() {
    for s in [
        "SELECT edges WHERE area > 0",
        "SELECT faces WHERE region > top",
        "SELECT vertices WHERE x > 1e999",
        "SELECT vertices WHERE z = hello",
        "MEASURE distance OF a",
        "MEASURE volume BETWEEN a AND b",
        "VALIDATE symmetry AXIS X AXIS Z",
        "VALIDATE symmetry TOLERANCE -1",
        "FIND boundaries IN a FROM 5 TO 1",
    ] {
        assert!(parse_query(s).is_err(), "{s}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_query_forms() {
        let q1 =
            parse_query(r#"SELECT faces FROM "Cube" WHERE curvature > 0.5 AND region = "top""#)
                .unwrap();
        assert!(matches!(
            q1.command,
            QueryCommand::Select {
                domain: SelectDomain::Faces,
                ..
            }
        ));

        let q2 = parse_query(r#"MEASURE minimum_distance BETWEEN "armor" AND "skin""#).unwrap();
        assert!(matches!(q2.command, QueryCommand::Measure { .. }));

        let q3 = parse_query(r#"FIND intersections BETWEEN "cape" AND "body" FROM frame 1 TO 240"#)
            .unwrap();
        assert!(matches!(
            q3.command,
            QueryCommand::Find {
                frame_start: Some(1.0),
                frame_end: Some(240.0),
                ..
            }
        ));

        let q4 = parse_query(r#"VALIDATE symmetry OF "Cube" AXIS X TOLERANCE 0.001"#).unwrap();
        assert!(matches!(
            q4.command,
            QueryCommand::Validate {
                tolerance: Some(0.001),
                ..
            }
        ));
    }

    #[test]
    fn rejects_invalid_or_unterminated_input() {
        assert!(parse_query(r#"DROP TABLE users;"#).is_err());
        assert!(parse_query(r#"SELECT faces WHERE name = "unterminated"#).is_err());
    }

    #[test]
    fn parses_signed_decimal_and_exponent_numbers() {
        for (literal, expected) in [
            ("+1", 1.0),
            (".5", 0.5),
            ("-.5", -0.5),
            ("1e+3", 1000.0),
            ("1.", 1.0),
            ("1.e3", 1000.0),
            ("-2.25E-2", -0.0225),
        ] {
            let query = format!("SELECT vertices WHERE x = {literal}");
            let parsed = parse_query(&query).unwrap();
            match parsed.command {
                QueryCommand::Select { predicates, .. } => {
                    assert_eq!(predicates[0].value, Literal::Number(expected));
                }
                other => panic!("unexpected command: {other:?}"),
            }
        }
    }

    #[test]
    fn unescapes_supported_quoted_name_escapes_and_preserves_unicode() {
        let parsed = parse_query(r#"MEASURE volume OF "Cube \"Quoted\" \\ Ω;""#).unwrap();
        match parsed.command {
            QueryCommand::Measure { target_a, .. } => {
                assert_eq!(target_a, "Cube \"Quoted\" \\ Ω;");
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let parsed = parse_query("MEASURE volume OF \"\u{6771}\u{4eac}\"").unwrap();
        match parsed.command {
            QueryCommand::Measure { target_a, .. } => {
                assert_eq!(target_a, "\u{6771}\u{4eac}");
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let dotted = parse_query("MEASURE volume OF Cube.001").unwrap();
        match dotted.command {
            QueryCommand::Measure { target_a, .. } => assert_eq!(target_a, "Cube.001"),
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn preserves_nan_as_an_object_name() {
        let parsed = parse_query("MEASURE volume OF NaN").unwrap();
        match parsed.command {
            QueryCommand::Measure { target_a, .. } => assert_eq!(target_a, "NaN"),
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn rejects_malformed_numbers_and_string_escapes() {
        for query in [
            "SELECT vertices WHERE x = 1e+",
            "SELECT vertices WHERE x = --1",
            "SELECT vertices WHERE x = 1..2",
            "SELECT vertices WHERE x = NaN",
            "SELECT vertices WHERE x = 1e999",
            "SELECT vertices WHERE x = 1foo",
            "SELECT vertices WHERE x = 1.2.3",
        ] {
            assert!(parse_query(query).is_err(), "{query}");
        }

        assert!(parse_query(r#"MEASURE volume OF "bad\n""#).is_err());
        assert!(parse_query(r#"MEASURE volume OF "bad\"#).is_err());
        assert!(parse_query("MEASURE volume OF \"bad\nname\"").is_err());
        assert!(parse_query("MEASURE volume OF \"bad\0name\"").is_err());
    }

    #[test]
    fn enforces_query_budgets_and_rejects_injection() {
        let too_long = " ".repeat(MAX_QUERY_BYTES + 1);
        assert!(parse_query(&too_long).is_err());

        assert_eq!(
            tokenize(&"1 ".repeat(MAX_TOKENS)).unwrap().len(),
            MAX_TOKENS
        );
        assert!(tokenize(&"1 ".repeat(MAX_TOKENS + 1)).is_err());

        assert!(parse_query("DROP TABLE users;").is_err());
        assert!(parse_query("MEASURE volume OF Cube; DROP TABLE users").is_err());
    }
}
