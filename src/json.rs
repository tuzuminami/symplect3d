//! Writes JSON, for the library and the command line. There is no parser here.

use std::fmt;

/// A JSON value as text.
#[derive(Debug, Clone, PartialEq)]
pub struct Json(String);

impl fmt::Display for Json {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for Json {
    fn from(text: &str) -> Self {
        let mut json = String::from('"');
        for c in text.chars() {
            match c {
                '"' | '\\' => json.extend(['\\', c]),
                '\n' => json.push_str("\\n"),
                '\0'..='\x1f' => json.push_str(&format!("\\u{:04x}", u32::from(c))),
                _ => json.push(c),
            }
        }
        json.push('"');
        Self(json)
    }
}

macro_rules! json_from_display {
    ($($kind:ty),*) => {$(
        impl From<$kind> for Json {
            fn from(value: $kind) -> Self {
                Self(value.to_string())
            }
        }
    )*};
}
json_from_display!(bool, u32, u64, usize);

impl From<f32> for Json {
    /// The shortest number that reads back as this one, or `null` if it is not finite.
    fn from(value: f32) -> Self {
        value.is_finite().then(|| Self(value.to_string())).into()
    }
}

impl<T: Into<Json>> From<Option<T>> for Json {
    fn from(value: Option<T>) -> Self {
        value.map_or_else(|| Self("null".into()), Into::into)
    }
}

impl Json {
    /// A number with this many decimals, or `null` if it is not finite.
    pub fn number(value: f64, decimals: usize) -> Self {
        let finite = value.is_finite();
        finite.then(|| Self(format!("{value:.decimals$}"))).into()
    }

    pub fn list(items: impl IntoIterator<Item = Self>) -> Self {
        Self::block(['[', ']'], items.into_iter().map(|item| item.0))
    }

    pub fn object(fields: impl IntoIterator<Item = (&'static str, Self)>) -> Self {
        let fields = fields.into_iter();
        Self::block(
            ['{', '}'],
            fields.map(|(name, value)| format!("\"{name}\": {value}")),
        )
    }

    fn block([open, close]: [char; 2], items: impl Iterator<Item = String>) -> Self {
        let items: Vec<_> = items.map(|item| item.replace('\n', "\n  ")).collect();
        if items.is_empty() {
            return Self(format!("{open}{close}"));
        }
        Self(format!("{open}\n  {}\n{close}", items.join(",\n  ")))
    }
}
