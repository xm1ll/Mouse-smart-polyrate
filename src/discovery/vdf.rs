//! Minimal parser for Valve KeyValues text (.vdf and .acf files).
//!
//! Handles quoted strings, nested `{ }` blocks, `//` comments, and the
//! `\\` / `\"` escapes. Enough for libraryfolders.vdf and appmanifest_*.acf.

use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Str(String),
    Map(Vec<(String, Value)>),
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum VdfError {
    #[error("unexpected end of input")]
    Eof,
    #[error("unexpected token at byte {0}")]
    Unexpected(usize),
}

#[derive(Debug, PartialEq, Eq)]
enum Token {
    Str(String),
    Open,
    Close,
}

fn tokenize(text: &str) -> Result<Vec<Token>, VdfError> {
    let bytes = text.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b' ' | b'\t' | b'\r' | b'\n' => i += 1,
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'{' => {
                tokens.push(Token::Open);
                i += 1;
            }
            b'}' => {
                tokens.push(Token::Close);
                i += 1;
            }
            b'"' => {
                let start = i;
                i += 1;
                let mut value = String::new();
                loop {
                    match bytes.get(i) {
                        None => return Err(VdfError::Eof),
                        Some(b'"') => {
                            i += 1;
                            break;
                        }
                        Some(b'\\') => {
                            match bytes.get(i + 1) {
                                Some(b'\\') => value.push('\\'),
                                Some(b'"') => value.push('"'),
                                Some(b'n') => value.push('\n'),
                                Some(b't') => value.push('\t'),
                                // Unknown escape: keep the backslash, as Valve tools do for paths.
                                _ => {
                                    value.push('\\');
                                    if let Some(&next) = bytes.get(i + 1) {
                                        value.push(next as char);
                                    }
                                }
                            }
                            i += 2;
                        }
                        Some(&b) => {
                            // Collect UTF-8 bytes as they come; text is valid UTF-8.
                            let ch_start = i;
                            let len = utf8_len(b);
                            let end = (ch_start + len).min(bytes.len());
                            value.push_str(std::str::from_utf8(&bytes[ch_start..end]).map_err(|_| VdfError::Unexpected(start))?);
                            i = end;
                        }
                    }
                }
                tokens.push(Token::Str(value));
            }
            _ => return Err(VdfError::Unexpected(i)),
        }
    }
    Ok(tokens)
}

fn utf8_len(first: u8) -> usize {
    match first {
        0x00..=0x7F => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        _ => 4,
    }
}

/// Parses a whole VDF document into its top-level key/value pairs.
pub fn parse(text: &str) -> Result<Vec<(String, Value)>, VdfError> {
    let tokens = tokenize(text)?;
    let mut pos = 0;
    let pairs = parse_pairs(&tokens, &mut pos, false)?;
    Ok(pairs)
}

fn parse_pairs(tokens: &[Token], pos: &mut usize, nested: bool) -> Result<Vec<(String, Value)>, VdfError> {
    let mut pairs = Vec::new();
    loop {
        match tokens.get(*pos) {
            None => {
                return if nested { Err(VdfError::Eof) } else { Ok(pairs) };
            }
            Some(Token::Close) => {
                if nested {
                    *pos += 1;
                    return Ok(pairs);
                }
                return Err(VdfError::Unexpected(*pos));
            }
            Some(Token::Str(key)) => {
                let key = key.clone();
                *pos += 1;
                match tokens.get(*pos) {
                    Some(Token::Str(value)) => {
                        pairs.push((key, Value::Str(value.clone())));
                        *pos += 1;
                    }
                    Some(Token::Open) => {
                        *pos += 1;
                        let inner = parse_pairs(tokens, pos, true)?;
                        pairs.push((key, Value::Map(inner)));
                    }
                    _ => return Err(VdfError::Unexpected(*pos)),
                }
            }
            Some(Token::Open) => return Err(VdfError::Unexpected(*pos)),
        }
    }
}

/// Case-insensitive lookup in a parsed block.
pub fn get<'a>(pairs: &'a [(String, Value)], key: &str) -> Option<&'a Value> {
    pairs.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v)
}

/// String value of a key, if the key holds a string.
pub fn get_str<'a>(pairs: &'a [(String, Value)], key: &str) -> Option<&'a str> {
    match get(pairs, key)? {
        Value::Str(s) => Some(s.as_str()),
        Value::Map(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nested_blocks_and_escapes() {
        let text = r#"
"libraryfolders"
{
    "0"
    {
        "path"		"C:\\Program Files (x86)\\Steam"
        "apps"
        {
            "228980"		"263949710"
        }
    }
}
"#;
        let top = parse(text).unwrap();
        let lf = match get(&top, "libraryfolders").unwrap() {
            Value::Map(m) => m,
            _ => panic!("expected map"),
        };
        let first = match get(lf, "0").unwrap() {
            Value::Map(m) => m,
            _ => panic!("expected map"),
        };
        assert_eq!(get_str(first, "path"), Some(r"C:\Program Files (x86)\Steam"));
    }

    #[test]
    fn ignores_line_comments() {
        let top = parse("// header\n\"a\" \"b\" // trailing\n").unwrap();
        assert_eq!(get_str(&top, "a"), Some("b"));
    }

    #[test]
    fn unclosed_block_is_error() {
        assert_eq!(parse("\"a\"\n{\n\"b\" \"c\"\n"), Err(VdfError::Eof));
    }

    #[test]
    fn keys_are_case_insensitive() {
        let top = parse("\"AppID\" \"10\"").unwrap();
        assert_eq!(get_str(&top, "appid"), Some("10"));
    }
}
