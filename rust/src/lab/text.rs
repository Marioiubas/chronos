//! Java's string splitting, line breaking, and whitespace, which a lab script's grammar is written in (ADR-0010). Rust's
//! own `split`, `lines`, and `trim` differ at the edges: trailing empty fields, a lone `\r`, and which characters are
//! whitespace. These helpers follow Java exactly so that the port accepts and refuses the same scripts.

/// Java's `text.split(" ")` (limit 0) for a one-character separator: every field, then trailing empty fields removed;
/// a text without the separator is one field, itself, even when empty.
pub fn split_trimmed(text: &str, separator: char) -> Vec<&str> {
    let mut fields: Vec<&str> = text.split(separator).collect();
    if fields.len() == 1 {
        return fields;
    }
    while fields.last() == Some(&"") {
        fields.pop();
    }
    fields
}

/// Java's `text.split(" ", n)` with `n > 0`: at most `n` fields, the last holding the rest, trailing empties kept.
pub fn split_at_most(text: &str, separator: char, fields: usize) -> Vec<&str> {
    text.splitn(fields, separator).collect()
}

/// Java's `text.split(" ", -1)`: every field, trailing empties kept.
pub fn split_all(text: &str, separator: char) -> Vec<&str> {
    text.split(separator).collect()
}

/// Java's `String.lines()`: lines ended by `\n`, `\r`, or `\r\n`, without a last empty line after a final terminator.
pub fn lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let bytes = text.as_bytes();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\n' => {
                lines.push(&text[start..i]);
                i += 1;
                start = i;
            }
            b'\r' => {
                lines.push(&text[start..i]);
                i += if bytes.get(i + 1) == Some(&b'\n') {
                    2
                } else {
                    1
                };
                start = i;
            }
            _ => i += 1,
        }
    }
    if start < bytes.len() {
        lines.push(&text[start..]);
    }
    lines
}

/// Java's `Character.isWhitespace`: the Unicode space, line, and paragraph separators but the non-breaking ones, and
/// the ASCII controls tab to carriage return and the four separators U+001C to U+001F.
pub fn is_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t'..='\r'
            | '\u{1C}'..='\u{1F}'
            | ' '
            | '\u{1680}'
            | '\u{2000}'..='\u{2006}'
            | '\u{2008}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{205F}'
            | '\u{3000}'
    )
}

/// Java's `String.isBlank()`.
pub fn is_blank(text: &str) -> bool {
    text.chars().all(is_whitespace)
}

/// Java's `String.strip()`.
pub fn strip(text: &str) -> &str {
    text.trim_matches(is_whitespace)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_as_java_does() {
        assert_eq!(vec![""], split_trimmed("", ' '));
        assert_eq!(Vec::<&str>::new(), split_trimmed(" ", ' '));
        assert_eq!(vec!["", "a"], split_trimmed(" a", ' '));
        assert_eq!(vec!["a", "", "b"], split_trimmed("a  b  ", ' '));
        assert_eq!(vec!["a", "b c"], split_at_most("a b c", ' ', 2));
        assert_eq!(vec!["a", ""], split_at_most("a ", ' ', 2));
        assert_eq!(vec!["a", "", ""], split_all("a,,", ','));
    }

    #[test]
    fn breaks_lines_and_finds_whitespace_as_java_does() {
        assert_eq!(Vec::<&str>::new(), lines(""));
        assert_eq!(vec![""], lines("\n"));
        assert_eq!(
            vec!["a", "b", "c", ""],
            lines("a\r\nb\rc\n\nd")[..4].to_vec()
        );
        assert_eq!(vec!["a", "b"], lines("a\rb\r"));
        assert!(is_blank(" \t\u{2003}"));
        assert!(!is_blank("\u{A0}"));
        assert!(!is_blank("\u{85}"));
        assert_eq!("x\u{A0}", strip(" x\u{A0}\u{3000}"));
    }
}
