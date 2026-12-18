//! The JSON subset evidence manifests use (ADR-0042): objects with keys in a fixed order, arrays, strings, integers,
//! booleans, and null. There are no floating-point numbers, so every value prints one way. The writer prints a value
//! compactly (the form a digest covers) or indented for people. The reader refuses anything else: duplicate keys,
//! fractions, trailing text, nesting deeper than [`MAX_DEPTH`], or more than [`MAX_BYTES`] of input.

use crate::error::{argument, Result};

pub const MAX_DEPTH: usize = 32;
pub const MAX_BYTES: usize = 32 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Json {
    Null,
    Bool(bool),
    Int(i128),
    Str(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    pub fn str(text: impl Into<String>) -> Json {
        Json::Str(text.into())
    }

    pub fn int(value: impl Into<i128>) -> Json {
        Json::Int(value.into())
    }

    /// An object from `(key, value)` pairs, in the order given.
    pub fn object<const N: usize>(fields: [(&str, Json); N]) -> Json {
        Json::Object(
            fields
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
        )
    }

    /// The field `key` of an object.
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(fields) => fields.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(text) => Some(text),
            _ => None,
        }
    }

    pub fn as_int(&self) -> Option<i128> {
        match self {
            Json::Int(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Json]> {
        match self {
            Json::Array(items) => Some(items),
            _ => None,
        }
    }

    /// The compact form, without spaces: what a digest of a value covers.
    pub fn compact(&self) -> String {
        let mut out = String::new();
        self.write(&mut out, None, 0);
        out
    }

    /// Two-space indentation, one field or item per line, ending with a line break.
    pub fn pretty(&self) -> String {
        let mut out = String::new();
        self.write(&mut out, Some(2), 0);
        out.push('\n');
        out
    }

    fn write(&self, out: &mut String, indent: Option<usize>, depth: usize) {
        let newline = |out: &mut String, depth: usize| {
            if let Some(step) = indent {
                out.push('\n');
                out.push_str(&" ".repeat(step * depth));
            }
        };
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
            Json::Int(value) => out.push_str(&value.to_string()),
            Json::Str(text) => quote(out, text),
            Json::Array(items) if items.is_empty() => out.push_str("[]"),
            Json::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    newline(out, depth + 1);
                    item.write(out, indent, depth + 1);
                }
                newline(out, depth);
                out.push(']');
            }
            Json::Object(fields) if fields.is_empty() => out.push_str("{}"),
            Json::Object(fields) => {
                out.push('{');
                for (i, (key, value)) in fields.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    newline(out, depth + 1);
                    quote(out, key);
                    out.push(':');
                    if indent.is_some() {
                        out.push(' ');
                    }
                    value.write(out, indent, depth + 1);
                }
                newline(out, depth);
                out.push('}');
            }
        }
    }

    /// Reads a document of exactly one value.
    pub fn parse(text: &str) -> Result<Json> {
        if text.len() > MAX_BYTES {
            return argument(format!(
                "A JSON document may hold at most {MAX_BYTES} bytes"
            ));
        }
        let mut reader = Reader {
            bytes: text.as_bytes(),
            at: 0,
        };
        let value = reader.value(0)?;
        reader.space();
        if reader.at != reader.bytes.len() {
            return reader.fail("text after the value");
        }
        Ok(value)
    }
}

fn quote(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn fail<T>(&self, why: &str) -> Result<T> {
        argument(format!("Malformed JSON at byte {}: {why}", self.at))
    }

    fn space(&mut self) {
        while self
            .bytes
            .get(self.at)
            .is_some_and(|b| matches!(b, b' ' | b'\n' | b'\r' | b'\t'))
        {
            self.at += 1;
        }
    }

    fn literal(&mut self, word: &str, value: Json) -> Result<Json> {
        if self.bytes[self.at..].starts_with(word.as_bytes()) {
            self.at += word.len();
            Ok(value)
        } else {
            self.fail("an unknown word")
        }
    }

    fn value(&mut self, depth: usize) -> Result<Json> {
        if depth > MAX_DEPTH {
            return self.fail("nested too deeply");
        }
        self.space();
        match self.bytes.get(self.at) {
            None => self.fail("the document ends early"),
            Some(b'n') => self.literal("null", Json::Null),
            Some(b't') => self.literal("true", Json::Bool(true)),
            Some(b'f') => self.literal("false", Json::Bool(false)),
            Some(b'"') => Ok(Json::Str(self.string()?)),
            Some(b'-' | b'0'..=b'9') => self.integer(),
            Some(b'[') => {
                self.at += 1;
                let mut items = Vec::new();
                self.space();
                if self.bytes.get(self.at) == Some(&b']') {
                    self.at += 1;
                    return Ok(Json::Array(items));
                }
                loop {
                    items.push(self.value(depth + 1)?);
                    self.space();
                    match self.bytes.get(self.at) {
                        Some(b',') => self.at += 1,
                        Some(b']') => {
                            self.at += 1;
                            return Ok(Json::Array(items));
                        }
                        _ => return self.fail("expected , or ]"),
                    }
                }
            }
            Some(b'{') => {
                self.at += 1;
                let mut fields: Vec<(String, Json)> = Vec::new();
                self.space();
                if self.bytes.get(self.at) == Some(&b'}') {
                    self.at += 1;
                    return Ok(Json::Object(fields));
                }
                loop {
                    self.space();
                    if self.bytes.get(self.at) != Some(&b'"') {
                        return self.fail("expected a key");
                    }
                    let key = self.string()?;
                    if fields.iter().any(|(k, _)| *k == key) {
                        return self.fail(&format!("the key {key:?} repeats"));
                    }
                    self.space();
                    if self.bytes.get(self.at) != Some(&b':') {
                        return self.fail("expected :");
                    }
                    self.at += 1;
                    let value = self.value(depth + 1)?;
                    fields.push((key, value));
                    self.space();
                    match self.bytes.get(self.at) {
                        Some(b',') => self.at += 1,
                        Some(b'}') => {
                            self.at += 1;
                            return Ok(Json::Object(fields));
                        }
                        _ => return self.fail("expected , or }"),
                    }
                }
            }
            Some(_) => self.fail("an unexpected character"),
        }
    }

    fn integer(&mut self) -> Result<Json> {
        let start = self.at;
        if self.bytes[self.at] == b'-' {
            self.at += 1;
        }
        let digits = self.at;
        while self.bytes.get(self.at).is_some_and(u8::is_ascii_digit) {
            self.at += 1;
        }
        let count = self.at - digits;
        if count == 0 || (count > 1 && self.bytes[digits] == b'0') || count > 30 {
            return self.fail("not an integer in JSON's form");
        }
        if matches!(self.bytes.get(self.at), Some(b'.' | b'e' | b'E')) {
            return self.fail("only integers are read");
        }
        let text = std::str::from_utf8(&self.bytes[start..self.at]).expect("ASCII digits");
        match text.parse() {
            Ok(value) => Ok(Json::Int(value)),
            Err(_) => self.fail("an integer out of range"),
        }
    }

    fn string(&mut self) -> Result<String> {
        self.at += 1; // the opening quote
        let mut text = String::new();
        loop {
            let Some(&byte) = self.bytes.get(self.at) else {
                return self.fail("a string is not closed");
            };
            match byte {
                b'"' => {
                    self.at += 1;
                    return Ok(text);
                }
                b'\\' => {
                    let escape = self.bytes.get(self.at + 1).copied();
                    self.at += 2;
                    match escape {
                        Some(b'"') => text.push('"'),
                        Some(b'\\') => text.push('\\'),
                        Some(b'/') => text.push('/'),
                        Some(b'n') => text.push('\n'),
                        Some(b'r') => text.push('\r'),
                        Some(b't') => text.push('\t'),
                        Some(b'b') => text.push('\u{8}'),
                        Some(b'f') => text.push('\u{c}'),
                        Some(b'u') => {
                            let hex = self
                                .bytes
                                .get(self.at..self.at + 4)
                                .and_then(|h| std::str::from_utf8(h).ok())
                                .and_then(|h| u32::from_str_radix(h, 16).ok());
                            // Surrogates never appear in what the writer prints, so they are refused.
                            match hex.and_then(char::from_u32) {
                                Some(c) => text.push(c),
                                None => return self.fail("a \\u escape that is not a character"),
                            }
                            self.at += 4;
                        }
                        _ => return self.fail("an unknown escape"),
                    }
                }
                0..=0x1f => return self.fail("a control character in a string"),
                _ => {
                    // Copy one UTF-8 character; the input is a `str`, so it is valid.
                    let rest = std::str::from_utf8(&self.bytes[self.at..])
                        .expect("valid UTF-8 from a str");
                    let c = rest.chars().next().expect("a character");
                    text.push(c);
                    self.at += c.len_utf8();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Json {
        Json::object([
            ("schema", Json::str("x/1")),
            ("count", Json::int(-12)),
            ("ok", Json::Bool(true)),
            ("none", Json::Null),
            (
                "items",
                Json::Array(vec![
                    Json::str("a\"b\\c\nd\u{1}‰"),
                    Json::Array(vec![]),
                    Json::Object(vec![]),
                ]),
            ),
        ])
    }

    #[test]
    fn values_print_and_read_back() {
        let value = sample();
        assert_eq!(
            value.compact(),
            r#"{"schema":"x/1","count":-12,"ok":true,"none":null,"items":["a\"b\\c\nd\u0001‰",[],{}]}"#
        );
        assert_eq!(Json::parse(&value.compact()).unwrap(), value);
        assert_eq!(Json::parse(&value.pretty()).unwrap(), value);
        assert!(value.pretty().contains("\n  \"count\": -12,\n"));
        assert_eq!(value.get("count").and_then(Json::as_int), Some(-12));
        assert_eq!(Json::parse(r#""\u00e9\/""#).unwrap(), Json::str("é/"));
    }

    #[test]
    fn anything_else_is_refused() {
        for bad in [
            "",
            "{",
            r#"{"a":1,"a":2}"#,
            "1.5",
            "1e3",
            "01",
            "-",
            "[1,]",
            "[1 2]",
            r#"{"a" 1}"#,
            "nul",
            "\"open",
            "\"tab\there\"",
            r#""\x""#,
            r#""\ud800""#,
            "1 2",
            "{} x",
            &"[".repeat(40),
            "1234567890123456789012345678901",
        ] {
            assert!(Json::parse(bad).is_err(), "{bad:?}");
        }
    }
}
