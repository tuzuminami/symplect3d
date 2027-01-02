//! The canonical line of every object, which [`super::format`] writes and
//! [`super::diff`] compares.

use super::lex;
use super::parse::{self, Record};
use super::SceneError;

/// An object of a checked file.
pub(super) struct Object<'a> {
    pub name: &'a str,
    /// The line that defines it.
    pub line: u32,
    /// `name op key=value ...`, without a line break.
    pub text: String,
}

/// The objects of a valid file, sorted by name.
pub(super) fn objects(source: &[u8]) -> Result<Vec<Object<'_>>, SceneError> {
    let records = parse::records(source)?;
    parse::build(&records, lex::end_of(source))?;
    let mut objects: Vec<_> = records.iter().map(object).collect();
    objects.sort_unstable_by_key(|object| object.name);
    Ok(objects)
}

/// The value that a key has when it is left out, as canonical text.
fn default_of(op: &str, key: &str) -> Option<&'static str> {
    Some(match key {
        "pos" | "rot" => "0,0,0",
        "scale" | "end_scale" => "1",
        "show" | "twist" | "metal" => "0",
        "spec" => "0.04",
        "up" => "0,0,1",
        // `normal` of a path and `rgb` of a material are required.
        "normal" if op == "line" => "0,0,1",
        "rgb" if op == "light" => "1,1,1",
        _ => return None,
    })
}

/// The shortest decimal that reads back as the same f32, with an exponent for the
/// magnitudes that would need many zeros. `-0` is `0`.
fn number(value: f32) -> String {
    if value == 0.0 {
        "0".to_owned()
    } else if (1e-6..1e9).contains(&value.abs()) {
        value.to_string()
    } else {
        format!("{value:e}")
    }
}

fn object<'a>(record: &Record<'a>) -> Object<'a> {
    let op = record.op.text;
    let mut fields: Vec<_> = record.fields.iter().collect();
    fields.sort_unstable_by_key(|field| field.key.text);
    let mut text = format!("{} {op}", record.name.text);
    for field in fields {
        let key = field.key.text;
        let values: Vec<String> = field
            .value
            .iter()
            .map(|token| match token.text.parse() {
                // A count is an integer, and names such as `nan` are not numbers.
                Ok(value) if key != "count" && lex::is_number(token.text) => number(value),
                _ => token.text.to_owned(),
            })
            .collect();
        let value = values.join(",");
        if default_of(op, key) != Some(value.as_str()) {
            text.extend([" ", key, "=", &value]);
        }
    }
    Object {
        name: record.name.text,
        line: record.name.pos.line,
        text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_reads_back_with_the_same_bits() {
        assert_eq!(
            [1000.0, -12.5, 0.1, 1e-6, 1e9, 1.5e-7, -0.0].map(number),
            ["1000", "-12.5", "0.1", "0.000001", "1e9", "1.5e-7", "0"]
        );
        // Every exponent with many mantissas, of both signs.
        for bits in (0..u32::MAX).step_by(65_521) {
            let value = f32::from_bits(bits);
            if value.is_finite() {
                let text = number(value);
                assert!(lex::is_number(&text), "{text}");
                let back: f32 = text.parse().unwrap();
                assert_eq!(back.to_bits(), bits, "{text}");
            }
        }
    }
}
