//! Lines and tokens, each with its position.

use super::{SceneError, MAX_FILE_BYTES, MAX_LINE_BYTES};

/// A place in the file, both counted from 1. The column counts bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Pos {
    pub line: u32,
    pub column: u32,
}

impl Pos {
    pub fn error(self, reason: impl Into<String>) -> SceneError {
        SceneError {
            line: self.line,
            column: self.column,
            reason: reason.into(),
        }
    }

    /// The place `bytes` further along the line. A line holds at most 16 KiB.
    fn after(self, bytes: usize) -> Self {
        Self {
            column: self.column + bytes as u32,
            ..self
        }
    }
}

/// A piece of a line. It holds only printable ASCII.
#[derive(Debug, Clone, Copy)]
pub(super) struct Token<'a> {
    pub text: &'a str,
    pub pos: Pos,
}

/// Quotes a token in a message, shortened so that a message stays one short line.
pub(super) fn quote(text: &str) -> String {
    match text.get(..64) {
        Some(start) if text.len() > 64 => format!("'{start}...'"),
        _ => format!("'{text}'"),
    }
}

/// The place of the byte at `at`.
fn position_of(source: &[u8], at: usize) -> Pos {
    let before = &source[..at];
    let start = before
        .iter()
        .rposition(|&b| b == b'\n')
        .map_or(0, |i| i + 1);
    Pos {
        line: before.iter().filter(|&&b| b == b'\n').count() as u32 + 1,
        column: (at - start) as u32 + 1,
    }
}

/// The place after the last line, where something that is missing belongs.
pub(super) fn end_of(source: &[u8]) -> Pos {
    let breaks = source.iter().filter(|&&b| b == b'\n').count() as u32;
    let open_line = u32::from(source.last().is_some_and(|&b| b != b'\n'));
    Pos {
        line: breaks + open_line + 1,
        column: 1,
    }
}

/// The lines of a file that is small enough, each with its number.
pub(super) fn lines(source: &[u8]) -> Result<impl Iterator<Item = (u32, &[u8])>, SceneError> {
    if source.len() > MAX_FILE_BYTES {
        let pos = position_of(source, MAX_FILE_BYTES);
        return Err(pos.error(format!("file is longer than {MAX_FILE_BYTES} bytes")));
    }
    let lines = source.split_inclusive(|&b| b == b'\n').map(|line| {
        // A carriage return belongs to the line break only right before a line feed.
        line.strip_suffix(b"\r\n")
            .or_else(|| line.strip_suffix(b"\n"))
            .unwrap_or(line)
    });
    Ok((1..).zip(lines))
}

/// The tokens of a line, which spaces and tabs separate.
pub(super) fn words(
    line: u32,
    bytes: &[u8],
) -> Result<impl Iterator<Item = Token<'_>>, SceneError> {
    let at = move |index: usize| Pos {
        line,
        column: index as u32 + 1,
    };
    if bytes.len() > MAX_LINE_BYTES {
        let reason = format!("line is longer than {MAX_LINE_BYTES} bytes");
        return Err(at(MAX_LINE_BYTES).error(reason));
    }
    let allowed = |b: &u8| matches!(b, b' '..=b'~' | b'\t');
    if let Some(index) = bytes.iter().position(|b| !allowed(b)) {
        let reason = match bytes[index] {
            b'\r' => "carriage return without a line feed".into(),
            0xef if line == 1 && bytes.starts_with(b"\xef\xbb\xbf") => {
                "byte order mark is not allowed".into()
            }
            byte @ 0x80.. => format!("non-ASCII byte 0x{byte:02x}"),
            byte => format!("control byte 0x{byte:02x}"),
        };
        return Err(at(index).error(reason));
    }
    // Every byte is ASCII here, so the text is valid and any index is a boundary.
    let text = std::str::from_utf8(bytes).unwrap_or_default();
    let mut start = 0;
    Ok(text.split([' ', '\t']).filter_map(move |word| {
        let pos = at(start);
        start += word.len() + 1;
        (!word.is_empty()).then_some(Token { text: word, pos })
    }))
}

/// `[a-z][a-z0-9_]*`, the name of an object. Its length is checked apart.
pub(super) fn is_name(text: &str) -> bool {
    text.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// `[A-Za-z_][A-Za-z0-9_]*`, a key or a word in a value.
pub(super) fn is_identifier(text: &str) -> bool {
    text.bytes()
        .next()
        .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// `-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?`
pub(super) fn is_number(text: &str) -> bool {
    let plain = text.strip_prefix('-').unwrap_or(text);
    let (plain, exponent) = match plain.split_once(['e', 'E']) {
        Some((plain, exponent)) => (plain, exponent.strip_prefix(['+', '-']).or(Some(exponent))),
        None => (plain, None),
    };
    let (whole, fraction) = match plain.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (plain, None),
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    digits(whole)
        && (whole == "0" || !whole.starts_with('0'))
        && fraction.is_none_or(digits)
        && exponent.is_none_or(digits)
}

/// Words that other formats read as a number that is not finite.
pub(super) fn is_non_finite(text: &str) -> bool {
    let word = text.strip_prefix(['+', '-']).unwrap_or(text);
    ["inf", "infinity", "nan"]
        .iter()
        .any(|name| word.eq_ignore_ascii_case(name))
}

/// Splits `key=a,b,c` into the key and its elements.
pub(super) fn key_value(word: Token<'_>) -> Result<(Token<'_>, Vec<Token<'_>>), SceneError> {
    let Some((key, value)) = word.text.split_once('=') else {
        let reason = format!("expected key=value, got {}", quote(word.text));
        return Err(word.pos.error(reason));
    };
    if !is_identifier(key) {
        let reason = format!("expected a key before '=', got {}", quote(key));
        return Err(word.pos.error(reason));
    }
    let mut elements = Vec::new();
    let mut offset = key.len() + 1;
    for text in value.split(',') {
        let pos = word.pos.after(offset);
        offset += text.len() + 1;
        if text.is_empty() {
            let reason = "missing value; a value cannot contain spaces";
            return Err(pos.error(reason));
        }
        if !(is_identifier(text) || is_number(text) || is_non_finite(text)) {
            let reason = format!("{} is not a number or a name", quote(text));
            return Err(pos.error(reason));
        }
        elements.push(Token { text, pos });
    }
    let key = Token {
        text: key,
        pos: word.pos,
    };
    Ok((key, elements))
}
